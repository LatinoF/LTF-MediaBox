use ltf_mediabox::{catalog, torrents, transfer};
use serde_json::json;

fn read_request_headers(stream: &mut std::net::TcpStream) -> String {
    use std::io::Read;
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    while !request.windows(4).any(|bytes| bytes == b"\r\n\r\n") {
        let count = stream.read(&mut buffer).unwrap();
        assert!(
            count > 0,
            "connection closed before complete request headers"
        );
        request.extend_from_slice(&buffer[..count]);
    }
    String::from_utf8(request).unwrap()
}

#[test]
fn anime_catalog_handles_missing_poster() {
    let input = json!({"data":{"Page":{"media":[{"id":12,"title":{"romaji":"Test"}}]}}});
    let results = catalog::parse_anime(&input).unwrap();
    assert_eq!(results[0].title, "Test");
    assert_eq!(results[0].poster, None);
}

#[test]
fn invalid_catalog_response_is_an_error() {
    assert!(catalog::parse_anime(&json!({"errors":[{}]})).is_err());
}

#[test]
fn magnet_validation_rejects_invalid_hashes() {
    assert!(torrents::valid_magnet(
        "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01"
    ));
    assert!(!torrents::valid_magnet("magnet:?xt=urn:btih:invalid"));
}

#[test]
fn file_names_do_not_escape_destination() {
    assert_eq!(transfer::safe_filename("../../example.mkv"), "example.mkv");
    assert_eq!(
        transfer::safe_filename("..\\..\\example.mkv"),
        "example.mkv"
    );
}

#[test]
fn windows_reserved_file_names_are_sanitized() {
    assert_eq!(transfer::safe_filename("CON.txt"), "_CON.txt");
    assert_eq!(transfer::safe_filename("lpt1"), "_lpt1");
    assert_eq!(transfer::safe_filename("console.txt"), "console.txt");
}

#[test]
fn pack_file_paths_remain_relative_and_keep_directories() {
    assert_eq!(
        transfer::safe_relative_path("../season 1/episode.mkv"),
        std::path::PathBuf::from("season 1").join("episode.mkv")
    );
    assert_eq!(
        transfer::safe_relative_path(r"C:\..\CON\episode.mkv"),
        std::path::PathBuf::from("C_")
            .join("_CON")
            .join("episode.mkv")
    );
}

#[test]
fn torbox_parses_files_and_preserves_type() {
    let value = json!({"success":true,"data":[{"id":10,"name":"Pack","files":[{"id":7,"name":"episode.mkv","size":88}]}]});
    let items = ltf_mediabox::torbox::parse_items(&value, "torrent", false).unwrap();
    assert_eq!(items[0].files[0].id, 7);
    assert_eq!(items[0].kind, "torrent");
}

#[test]
fn torbox_download_readiness_follows_cached_and_finished_flags() {
    let value = json!({"success":true,"data":[{"id":1,"name":"Ready","cached":true},{"id":2,"name":"Waiting","cached":false,"download_finished":false}]});
    let items = ltf_mediabox::torbox::parse_items(&value, "torrent", false).unwrap();
    assert!(items[0].ready);
    assert!(!items[1].ready);
}

#[test]
fn cloud_selection_uses_type_id_and_queue_state() {
    use ltf_mediabox::torbox::{CloudItem, CloudSelection};
    let item = CloudItem {
        id: 1,
        name: "A".into(),
        kind: "torrent".into(),
        state: "ready".into(),
        queued: false,
        ready: true,
        files: vec![],
    };
    let mut other = item.clone();
    other.queued = true;
    let mut selection = CloudSelection::default();
    selection.toggle(&item);
    assert!(selection.contains(&item));
    assert!(!selection.contains(&other));
    selection.toggle(&item);
    assert!(!selection.contains(&item));
    selection.select(&item);
    selection.select(&other);
    selection.retain_present(&[other.clone()]);
    assert_eq!(selection.len(), 1);
    assert!(selection.contains(&other));
}

#[test]
fn torbox_errors_do_not_expose_server_detail() {
    let value = json!({"success":false,"detail":"private-key"});
    assert!(
        !ltf_mediabox::torbox::parse_items(&value, "torrent", false)
            .unwrap_err()
            .contains("private-key")
    );
}

#[test]
fn library_contains_every_status() {
    let entries = ltf_mediabox::anilist::STATUSES
        .iter()
        .chain(&["UNKNOWN"])
        .enumerate()
        .map(|(id, status)| json!({"status": status, "media": {"id": id, "title": {"romaji": "Example"}}}))
        .collect::<Vec<_>>();
    let value = json!({"data":{"MediaListCollection":{"lists":[{"entries": entries}]}}});
    let titles = ltf_mediabox::anilist::parse_library(&value).unwrap();
    assert_eq!(titles.len(), 6);
}

#[test]
fn transfer_control_transitions_are_explicit() {
    use ltf_mediabox::transfer::{Control, State};
    let control = Control::default();
    assert_eq!(control.state(), State::Queued);
    control.set(State::Running);
    control.set(State::Paused);
    assert_eq!(control.state(), State::Paused);
    control.set(State::Cancelled);
    assert_eq!(control.state(), State::Cancelled);
}

#[test]
fn download_concurrency_is_configurable_and_rejects_zero() {
    assert!(transfer::set_max_concurrent(0).is_err());
    transfer::set_max_concurrent(3).unwrap();
    assert_eq!(transfer::max_concurrent(), 3);
}

#[test]
fn cancelled_queued_transfer_stays_cancelled() {
    use ltf_mediabox::transfer::{Control, State};
    let control = Control::default();
    control.set(State::Cancelled);
    control.set(State::Running);
    assert_eq!(control.state(), State::Cancelled);
}

#[test]
fn failed_link_lookup_does_not_undo_cancellation() {
    let control = transfer::Control::default();
    control.set(transfer::State::Cancelled);
    control.fail("lookup failed");
    assert_eq!(control.state(), transfer::State::Cancelled);
}

#[test]
fn queued_transfer_can_be_paused_before_network_starts() {
    let control = transfer::Control::default();
    control.set(transfer::State::Paused);
    assert_eq!(control.state(), transfer::State::Paused);
    assert!(!transfer::should_start(control.state()));
    control.set(transfer::State::Queued);
    assert!(transfer::should_start(control.state()));
}

#[test]
fn transfer_rejects_truncated_body() {
    assert!(ltf_mediabox::transfer::validate_length(5, Some(10)).is_err());
    assert!(ltf_mediabox::transfer::validate_length(10, Some(10)).is_ok());
    assert!(ltf_mediabox::transfer::validate_length(5, None).is_ok());
}

#[test]
fn content_range_requires_valid_bounds_and_total() {
    assert_eq!(
        transfer::parse_content_range("bytes 3-4/5"),
        Some((3, 4, Some(5)))
    );
    assert_eq!(
        transfer::parse_content_range("bytes 3-4/*"),
        Some((3, 4, None))
    );
    assert_eq!(transfer::parse_content_range("bytes 3-5/5"), None);
    assert_eq!(transfer::parse_content_range("bytes 4-3/5"), None);
    assert_eq!(transfer::parse_content_range("bytes 3-junk/5"), None);
    assert_eq!(transfer::parse_content_range("items 3-4/5"), None);
}

#[test]
fn invalid_resumed_range_is_rejected_without_changing_partial_file() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-9/5\r\nConnection: close\r\n\r\nlo").unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let partial = dir.path().join("file.txt.part");
    std::fs::write(&partial, b"hel").unwrap();
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        output.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Failed);
    assert!(!output.exists());
    assert_eq!(std::fs::read(partial).unwrap(), b"hel");
}

#[test]
fn speed_estimator_calculates_speed_and_remaining_time() {
    let mut meter = transfer::SpeedMeter::default();
    meter.add_sample(0.0, 0);
    meter.add_sample(0.5, 1024);
    meter.add_sample(1.0, 1024);
    let (speed, eta) = meter.estimate(4096, Some(8192));
    assert_eq!(speed, 2048.0);
    assert_eq!(eta, Some(2.0));
}

#[test]
fn anime_provider_parses_valid_torrent_results() {
    let items = json!([{"title":"Example","magnet_uri":"magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01","total_size":100}]);
    let results = torrents::parse_animetosho(&items).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].source, "AnimeTosho");
    assert_eq!(results[0].size, 100);
}

#[test]
fn download_worker_finalizes_complete_file() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
            .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        output.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Completed);
    assert_eq!(std::fs::read(output).unwrap(), b"hello");
}

#[test]
fn mismatched_torbox_size_rejects_response_without_truncating_partial_file() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let partial = dir.path().join("file.txt.part");
    std::fs::write(&partial, b"old").unwrap();
    let control = transfer::Control::default();
    transfer::download_with_resolver_and_size(
        || Ok(format!("http://{address}/file")),
        output.clone(),
        control.clone(),
        Some(5),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Failed);
    assert_eq!(
        control.progress().error.as_deref(),
        Some("Download size does not match Torbox metadata")
    );
    assert!(!output.exists());
    assert_eq!(std::fs::read(partial).unwrap(), b"old");
}

#[test]
fn existing_destination_is_never_replaced_at_finalization() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let created_by_other = output.clone();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        std::fs::write(created_by_other, b"existing").unwrap();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
            .unwrap();
    });
    let control = transfer::Control::default();
    transfer::download_with_resolver_and_size(
        || Ok(format!("http://{address}/file")),
        output.clone(),
        control.clone(),
        Some(5),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Failed);
    assert_eq!(std::fs::read(output).unwrap(), b"existing");
    assert_eq!(
        std::fs::read(dir.path().join("file.txt.part")).unwrap(),
        b"hello"
    );
}

#[test]
fn unexpected_partial_response_cannot_be_finalized_as_a_complete_file() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-4/5\r\nConnection: close\r\n\r\nlo").unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.txt");
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        path.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Failed);
    assert!(!path.exists());
}

#[test]
fn download_resumes_existing_partial_file_using_http_range() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 2048];
        let n = stream.read(&mut request).unwrap();
        let request = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
        assert!(request.contains("range: bytes=3-"), "{request}");
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-4/5\r\nConnection: close\r\n\r\nlo").unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    std::fs::write(dir.path().join("file.txt.part"), b"hel").unwrap();
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        output.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Completed);
    assert_eq!(std::fs::read(output).unwrap(), b"hello");
}

#[test]
fn resumed_download_rejects_incomplete_content_range() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-4/10\r\nConnection: close\r\n\r\nlo").unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    std::fs::write(dir.path().join("file.txt.part"), b"hel").unwrap();
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        output.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Failed);
    assert!(!output.exists());
}

#[test]
fn download_restarts_if_server_ignores_range() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
            .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    std::fs::write(dir.path().join("file.txt.part"), b"old").unwrap();
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        output.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Completed);
    assert_eq!(std::fs::read(output).unwrap(), b"hello");
}

#[test]
fn download_retries_transient_server_failure() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        for attempt in 0..2 {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10))
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            let _request = read_request_headers(&mut stream);
            let response = if attempt == 0 {
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_slice()
            } else {
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".as_slice()
            };
            stream.write_all(response).unwrap();
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.txt");
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        path.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(
        control.state(),
        transfer::State::Completed,
        "transfer progress: {:?}",
        control.progress()
    );
    assert_eq!(std::fs::read(path).unwrap(), b"ok");
}

#[test]
fn interrupted_download_retries_using_a_range() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        for attempt in 0..2 {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10))
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            let request = read_request_headers(&mut stream);
            if attempt == 0 {
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhel",
                    )
                    .unwrap();
            } else {
                assert!(request.to_ascii_lowercase().contains("range: bytes=3-"));
                stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-4/5\r\nConnection: close\r\n\r\nlo").unwrap();
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file.txt");
    let control = transfer::Control::default();
    transfer::download(
        &format!("http://{address}/file"),
        path.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Completed);
    assert_eq!(std::fs::read(path).unwrap(), b"hello");
}

#[test]
fn transfer_resolves_download_link_when_worker_runs() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let control = transfer::Control::default();
    transfer::download_with_resolver(
        || Ok(format!("http://{address}/file")),
        output.clone(),
        control.clone(),
    );
    server.join().unwrap();
    assert_eq!(control.state(), transfer::State::Completed);
    assert_eq!(std::fs::read(output).unwrap(), b"ok");
}

#[test]
fn expired_link_is_refreshed_and_partial_download_is_resumed() {
    use std::{
        io::Write,
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for attempt in 0..3 {
            let deadline = Instant::now() + Duration::from_secs(8);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(error) => panic!("mock listener: {error}"),
                }
            };
            let request = read_request_headers(&mut stream);
            requests.push(request);
            let response = match attempt {
                0 => b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhel".as_slice(),
                1 => b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".as_slice(),
                _ => b"HTTP/1.1 206 Partial Content\r\nContent-Length: 2\r\nContent-Range: bytes 3-4/5\r\nConnection: close\r\n\r\nlo".as_slice(),
            };
            stream.write_all(response).unwrap();
        }
        requests
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let control = transfer::Control::default();
    let calls = AtomicUsize::new(0);
    transfer::download_with_resolver_and_size(
        || {
            let call = calls.fetch_add(1, Ordering::SeqCst);
            Ok(format!(
                "http://{address}/{}",
                if call == 0 { "expired" } else { "fresh" }
            ))
        },
        output.clone(),
        control.clone(),
        Some(5),
    );
    let requests = server.join().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(requests[0].starts_with("GET /expired "));
    assert!(requests[1].to_ascii_lowercase().contains("range: bytes=3-"));
    assert!(requests[2].starts_with("GET /fresh "));
    assert!(requests[2].to_ascii_lowercase().contains("range: bytes=3-"));
    assert_eq!(
        control.state(),
        transfer::State::Completed,
        "{:?}",
        control.progress()
    );
    assert_eq!(std::fs::read(output).unwrap(), b"hello");
}

#[test]
fn repeated_expired_links_fail_after_a_bounded_number_of_refreshes() {
    use std::{
        io::Write,
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..4 {
            let deadline = Instant::now() + Duration::from_secs(8);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(error) => panic!("mock listener: {error}"),
                }
            };
            let _ = read_request_headers(&mut stream);
            stream
                .write_all(
                    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.txt");
    let control = transfer::Control::default();
    let calls = AtomicUsize::new(0);
    transfer::download_with_resolver_and_size(
        || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(format!("http://{address}/file?token=private"))
        },
        output.clone(),
        control.clone(),
        Some(5),
    );
    server.join().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(control.state(), transfer::State::Failed);
    let error = control.progress().error.unwrap();
    assert_eq!(error, "Download link expired or was rejected");
    assert!(!error.contains("private"));
    assert!(!output.exists());
}

#[test]
fn complete_destination_is_not_downloaded_again() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.mkv");
    std::fs::write(&output, b"hello").unwrap();
    let control = transfer::Control::default();
    transfer::download_with_resolver_and_size(
        || panic!("a complete file must not request a link"),
        output.clone(),
        control.clone(),
        Some(5),
    );
    assert_eq!(control.state(), transfer::State::Completed);
    assert_eq!(control.progress().bytes, 5);
    assert_eq!(std::fs::read(output).unwrap(), b"hello");
}

#[test]
fn cancelled_transfer_removes_its_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("file.mkv");
    let partial = transfer::partial_path(&output);
    std::fs::write(&partial, b"he").unwrap();
    let control = transfer::Control::default();
    control.set(transfer::State::Cancelled);
    transfer::download_with_resolver_and_size(
        || panic!("a cancelled transfer must not request a link"),
        output.clone(),
        control,
        Some(5),
    );
    assert!(!partial.exists());
    assert!(!output.exists());
}

#[test]
fn transfer_text_covers_speed_time_left_and_pauses() {
    assert_eq!(transfer::format_eta(0.0), "–");
    assert_eq!(transfer::format_eta(12.9), "12s");
    assert_eq!(transfer::format_eta(200.0), "3m 20s");
    assert_eq!(transfer::format_eta(7500.0), "2h 05m");
    let mut progress = transfer::Control::default().progress();
    assert_eq!(transfer::describe(&progress), "Queued…");
    progress.state = transfer::State::Running;
    progress.bytes = 50;
    progress.total = Some(200);
    progress.bytes_per_second = 1024.0 * 1024.0;
    progress.eta_seconds = Some(5.0);
    assert_eq!(transfer::describe(&progress), "25% · 1.00 MB/s · 5s left");
    progress.state = transfer::State::Paused;
    assert_eq!(transfer::describe(&progress), "Paused · 25%");
}

#[test]
fn descriptions_are_shown_as_plain_text() {
    use ltf_mediabox::catalog::plain_text;
    assert_eq!(
        plain_text("One <i>day</i>.<br><br>\n\nTom &amp; Ann &lt;3"),
        "One day.\n\nTom & Ann <3"
    );
    assert_eq!(plain_text("5 < 6 and a <b"), "5 < 6 and a <b");
}

#[test]
fn excluded_words_hide_whole_words_only() {
    use ltf_mediabox::torrents::has_excluded_word;
    let words = "CAM; TS , screener,,  hd cam";
    assert!(has_excluded_word("Dune.2021.CAM.x264", words));
    assert!(has_excluded_word("Dune 2021 TS XviD", words));
    assert!(has_excluded_word("Dune SCREENER", words));
    assert!(has_excluded_word("Dune HD-CAM", words));
    assert!(!has_excluded_word("Dune ITS 1080p", words));
    assert!(!has_excluded_word("Dune HDCAMERA", words));
    assert!(!has_excluded_word("Anything", ""));
}

#[test]
fn saved_progress_is_read_from_the_partial_file() {
    use ltf_mediabox::transfer::{partial_path, saved_bytes};
    let folder = tempfile::tempdir().unwrap();
    let destination = folder.path().join("movie.mkv");
    assert_eq!(saved_bytes(&destination, Some(100)), 0);
    std::fs::write(partial_path(&destination), vec![7u8; 40]).unwrap();
    assert_eq!(saved_bytes(&destination, Some(100)), 40);
    assert_eq!(saved_bytes(&destination, None), 40);
    // Written by several connections: the note says what is still missing.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(partial_path(&destination))
        .unwrap();
    file.set_len(100).unwrap();
    ltf_mediabox::segments::write_note(&file, 100, 1, &[(30, 50), (80, 100)]).unwrap();
    drop(file);
    assert_eq!(saved_bytes(&destination, Some(100)), 60);
}

#[test]
fn anime_are_searched_under_their_season_and_other_names() {
    use ltf_mediabox::torrents::{anime_queries, season_form};
    assert_eq!(
        season_form("Mushoku Tensei: Jobless Reincarnation Season 3").as_deref(),
        Some("Mushoku Tensei: Jobless Reincarnation S03")
    );
    assert_eq!(
        season_form("Mushoku Tensei: Isekai Ittara Honki Dasu 3rd Season").as_deref(),
        Some("Mushoku Tensei: Isekai Ittara Honki Dasu S03")
    );
    assert_eq!(season_form("Seasonal Tales"), None);
    assert_eq!(season_form("One Piece"), None);
    let names = [
        "Mushoku Tensei III: Isekai Ittara Honki Dasu".to_owned(),
        "Mushoku Tensei: Jobless Reincarnation Season 3".to_owned(),
        "Mushoku Tensei: Isekai Ittara Honki Dasu 3rd Season".to_owned(),
    ];
    assert_eq!(
        anime_queries("Mushoku Tensei: Jobless Reincarnation Season 3", &names),
        [
            "Mushoku Tensei: Jobless Reincarnation Season 3",
            "Mushoku Tensei: Jobless Reincarnation S03",
            "Mushoku Tensei III: Isekai Ittara Honki Dasu",
            "Mushoku Tensei: Isekai Ittara Honki Dasu 3rd Season",
        ]
    );
    assert_eq!(anime_queries("Bleach", &[]), ["Bleach"]);
}

#[test]
fn complete_partial_file_with_a_long_path_gets_its_name() {
    use ltf_mediabox::transfer::{Control, State, download_with_resolver_and_size, partial_path};
    let root = std::env::temp_dir().join(format!("mediabox-long-{}", std::process::id()));
    let folder = root.join("a".repeat(130)).join("b".repeat(130));
    std::fs::create_dir_all(&folder).unwrap();
    let destination = folder.join("Episode 01.mkv");
    assert!(destination.as_os_str().len() > 260);
    std::fs::write(partial_path(&destination), b"complete").unwrap();
    let control = Control::default();
    // Everything is already there, so the link is never opened.
    download_with_resolver_and_size(
        || Ok("http://127.0.0.1:9/unused".into()),
        destination.clone(),
        control.clone(),
        Some(8),
    );
    let state = control.state();
    let detail = control.progress().detail;
    let content = std::fs::read(&destination).unwrap_or_default();
    let left = partial_path(&destination).exists();
    let _ = std::fs::remove_dir_all(&root);
    assert!(state == State::Completed, "{detail}");
    assert_eq!(content, b"complete");
    assert!(!left);
}

#[test]
fn only_a_restart_made_by_hand_opens_in_front() {
    let asked = |args: &[&str]| {
        ltf_mediabox::startup::asked_restart(args.iter().map(|arg| (*arg).to_owned()))
    };
    assert!(asked(&["app.exe", "--after-update", "12"]));
    assert!(asked(&["app.exe", "--after-import", "12"]));
    assert!(!asked(&[
        "app.exe",
        "--after-update",
        "12",
        "--in-background"
    ]));
    assert!(!asked(&["app.exe"]));
}
