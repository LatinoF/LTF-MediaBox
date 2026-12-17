use ltf_mediabox::torbox::{CloudFile, CloudItem, TorboxClient};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn read_request(stream: &mut TcpStream) -> String {
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let (header_end, length) = loop {
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "request ended before headers");
        data.extend_from_slice(&buffer[..count]);
        if let Some(position) = data.windows(4).position(|part| part == b"\r\n\r\n") {
            let header_end = position + 4;
            let headers = String::from_utf8_lossy(&data[..header_end]);
            let length = headers
                .lines()
                .find_map(|line| {
                    line.split_once(':')
                        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                })
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            break (header_end, length);
        }
    };
    while data.len() < header_end + length {
        let count = stream.read(&mut buffer).unwrap();
        assert!(count > 0, "request ended before body");
        data.extend_from_slice(&buffer[..count]);
    }
    String::from_utf8(data).unwrap()
}

fn mock_once(
    status: &str,
    body: &str,
) -> (String, mpsc::Receiver<String>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let status = status.to_owned();
    let body = body.to_owned();
    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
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
        let request = read_request(&mut stream);
        sender.send(request).unwrap();
        write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    });
    (format!("http://{address}/v1/api/"), receiver, worker)
}

fn item(kind: &str, queued: bool) -> CloudItem {
    CloudItem {
        id: 42,
        name: "Example".into(),
        kind: kind.into(),
        state: "ready".into(),
        queued,
        ready: !queued,
        files: vec![],
    }
}

#[test]
fn magnet_submission_uses_authenticated_multipart() {
    let (base, captured, worker) = mock_once("200 OK", r#"{"success":true,"data":null}"#);
    let client = TorboxClient::with_base_url(&base).unwrap();
    let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    client.add("test-key", magnet).unwrap();
    let request = captured.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
    let lower = request.to_ascii_lowercase();
    assert!(lower.starts_with("post /v1/api/torrents/createtorrent "));
    assert!(lower.contains("authorization: bearer test-key"));
    assert!(lower.contains("content-type: multipart/form-data; boundary="));
    assert!(request.contains("name=\"magnet\""));
    assert!(request.contains(magnet));
    let queued = request.split("name=\"as_queued\"").nth(1).unwrap();
    assert!(
        queued.trim_start().starts_with("false"),
        "magnets must not be forced into the queue"
    );
}

#[test]
fn deletion_uses_the_documented_identifier_for_each_type() {
    for (kind, queued, endpoint, field) in [
        ("torrent", true, "queued/controlqueued", "queued_id"),
        ("torrent", false, "torrents/controltorrent", "torrent_id"),
        ("usenet", false, "usenet/controlusenetdownload", "usenet_id"),
        ("webdl", false, "webdl/controlwebdownload", "webdl_id"),
    ] {
        let (base, captured, worker) = mock_once("200 OK", r#"{"success":true,"data":null}"#);
        let client = TorboxClient::with_base_url(&base).unwrap();
        client.delete("test-key", &item(kind, queued)).unwrap();
        let request = captured.recv_timeout(Duration::from_secs(5)).unwrap();
        worker.join().unwrap();
        assert!(request.starts_with(&format!("POST /v1/api/{endpoint} ")));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer test-key")
        );
        let json: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(json[field], 42);
        assert_eq!(json["operation"], "delete");
        assert!(json.get("all").is_none());
    }
}

#[test]
fn download_links_use_type_specific_ids_and_reject_insecure_urls() {
    let file = CloudFile {
        id: 7,
        name: "file.mkv".into(),
        size: 12,
    };
    for (kind, field) in [
        ("torrent", "torrent_id"),
        ("usenet", "usenet_id"),
        ("webdl", "web_id"),
    ] {
        let (base, captured, worker) = mock_once(
            "200 OK",
            r#"{"success":true,"data":"https://cdn.example/file"}"#,
        );
        let client = TorboxClient::with_base_url(&base).unwrap();
        assert_eq!(
            client
                .download_url("test-key", &item(kind, false), &file)
                .unwrap(),
            "https://cdn.example/file"
        );
        let request = captured.recv_timeout(Duration::from_secs(5)).unwrap();
        worker.join().unwrap();
        let target = request
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap();
        let url = url::Url::parse(&format!("http://127.0.0.1{target}")).unwrap();
        let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(params[field], "42");
        assert_eq!(params["file_id"], "7");
        assert_eq!(params["token"], "test-key");
        assert_eq!(params["redirect"], "false");
    }
    let (base, captured, worker) = mock_once(
        "200 OK",
        r#"{"success":true,"data":"http://cdn.example/file"}"#,
    );
    let client = TorboxClient::with_base_url(&base).unwrap();
    assert!(
        client
            .download_url("test-key", &item("torrent", false), &file)
            .is_err()
    );
    captured.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
}

#[test]
fn api_base_rejects_insecure_remote_or_embedded_credentials() {
    assert!(TorboxClient::with_base_url("http://example.com/v1/api/").is_err());
    assert!(TorboxClient::with_base_url("https://user:secret@example.com/v1/api/").is_err());
    assert!(TorboxClient::with_base_url("https://example.com/v1/api/?token=secret").is_err());
    assert!(TorboxClient::with_base_url("http://127.0.0.1:1234/v1/api/").is_ok());
}

#[test]
fn duplicate_and_authentication_errors_are_actionable_without_exposing_secrets() {
    let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    for (status, expected) in [
        ("409 Conflict", "conflict or duplicate"),
        ("401 Unauthorized", "invalid or missing"),
        ("429 Too Many Requests", "rate limit"),
    ] {
        let (base, captured, worker) = mock_once(
            status,
            r#"{"success":false,"detail":"test-key private server detail"}"#,
        );
        let client = TorboxClient::with_base_url(&base).unwrap();
        let error = client.add("test-key", magnet).unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("test-key"));
        assert!(!error.contains("private server detail"));
        captured.recv_timeout(Duration::from_secs(5)).unwrap();
        worker.join().unwrap();
    }
}

/// Serve requests until the returned stop flag is set, then give them back.
fn serve(
    answer: impl Fn(&str, &std::collections::HashMap<String, String>) -> (u16, serde_json::Value)
    + Send
    + 'static,
) -> (
    TorboxClient,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::thread::JoinHandle<Vec<String>>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopped = stop.clone();
    let worker = std::thread::spawn(move || {
        let mut requests = Vec::new();
        while !stopped.load(std::sync::atomic::Ordering::Relaxed) {
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let request = read_request(&mut stream);
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("authorization: bearer test-key")
            );
            let target = request.split_whitespace().nth(1).unwrap().to_owned();
            let url = url::Url::parse(&format!("http://127.0.0.1{target}")).unwrap();
            let query = url.query_pairs().into_owned().collect();
            let path = url.path().trim_start_matches("/v1/api/").to_owned();
            let (status, data) = answer(&path, &query);
            let body = serde_json::json!({"success": status == 200, "data": data}).to_string();
            write!(stream, "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            requests.push(target.trim_start_matches("/v1/api/").to_owned());
        }
        requests
    });
    let client = TorboxClient::with_base_url(&format!("http://{address}/v1/api/")).unwrap();
    (client, stop, worker)
}

#[test]
fn cloud_listing_uses_one_combined_list_and_reports_failed_queues() {
    let (client, stop, worker) = serve(|path, query| {
        let kind = query.get("type").map(String::as_str);
        match (path, kind, query["offset"].as_str()) {
            ("downloads/mylist", _, "0") => {
                assert_eq!(query["files"], "true");
                let mut page = vec![
                    serde_json::json!({"id": 4, "name": "Web", "download_type": "webdl"}),
                    serde_json::json!({"id": 5, "name": "New", "download_type": "future"}),
                ];
                page.extend((0..998).map(|id| serde_json::json!({"id": id, "name": "T", "download_type": "torrent", "files": [{"id": 1, "name": "a.mkv", "size": 7}]})));
                (200, page.into())
            }
            // The last item of the first page moved to the second one.
            ("downloads/mylist", _, "1000") => (
                200,
                serde_json::json!([
                    {"id": 997, "name": "T", "download_type": "torrent"},
                    {"id": 4, "name": "Usenet", "download_type": "usenet"}
                ]),
            ),
            ("queued/getqueued", Some("usenet"), _) => (503, serde_json::Value::Null),
            ("queued/getqueued", Some("torrent"), _) => {
                (200, serde_json::json!([{"id": 3, "name": "Queued"}]))
            }
            ("queued/getqueued", Some("webdl"), _) => (200, serde_json::json!([])),
            _ => panic!("unexpected request {path}"),
        }
    });
    let listing = client.list("test-key").unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let requests = worker.join().unwrap();
    assert_eq!(requests.len(), 5, "two pages and three queues");
    assert_eq!(listing.failed, vec![("usenet".to_string(), true)]);
    assert_eq!(listing.items.len(), 998 + 3);
    assert_eq!(listing.items[0].files[0].size, 7);
    // The order by kind stays the same as with separate lists.
    let tail = listing.items[998..]
        .iter()
        .map(|item| (item.kind.as_str(), item.queued))
        .collect::<Vec<_>>();
    assert_eq!(
        tail,
        [("torrent", true), ("usenet", false), ("webdl", false)]
    );
}

#[test]
fn cloud_listing_falls_back_to_separate_lists() {
    let (client, stop, worker) = serve(|path, _| match path {
        "downloads/mylist" => (404, serde_json::Value::Null),
        "torrents/mylist" => (200, serde_json::json!([{"id": 1, "name": "Torrent"}])),
        "usenet/mylist" => (500, serde_json::Value::Null),
        "webdl/mylist" => (200, serde_json::json!([{"id": 2, "name": "Web"}])),
        _ => (200, serde_json::json!([])),
    });
    let listing = client.list("test-key").unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(worker.join().unwrap().len(), 7);
    assert_eq!(listing.failed, vec![("usenet".to_string(), false)]);
    assert_eq!(listing.items.len(), 2);
}

#[test]
fn rejected_key_and_rate_limit_do_not_cause_more_requests() {
    for (status, text) in [(401, "invalid"), (429, "rate limit")] {
        let (client, stop, worker) = serve(move |_, _| (status, serde_json::Value::Null));
        let error = client.list("test-key").unwrap_err();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(error.contains(text), "{error}");
        assert_eq!(worker.join().unwrap().len(), 4);
    }
}

#[test]
fn live_check_notices_every_visible_change_without_loading_files() {
    use ltf_mediabox::torbox::CloudKey;
    let (client, stop, worker) = serve(|path, query| match path {
        "downloads/mylist" => {
            assert_eq!(query["files"], "false");
            (
                200,
                serde_json::json!([{"id": 42, "name": "Example", "cached": true, "download_type": "torrent"}]),
            )
        }
        _ if query["type"] == "usenet" => (200, serde_json::json!([{"id": 42, "name": "Example"}])),
        _ => (200, serde_json::json!([])),
    });
    let light = client.check("test-key", false).unwrap();
    let full = client.check("test-key", true).unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(worker.join().unwrap().len(), 1 + 4);
    let none = |_: &CloudKey| false;
    let active = item("torrent", false);
    let queued = item("usenet", true);
    let shown = [active.clone(), queued.clone()];
    assert!(light.matches(&shown, none) && full.matches(&shown, none));
    // Without the queues only the list itself can be judged.
    assert!(light.matches(std::slice::from_ref(&active), none));
    assert!(!full.matches(std::slice::from_ref(&active), none));
    let mut changed = active.clone();
    changed.ready = false;
    assert!(!light.matches(&[changed, queued.clone()], none));
    let mut renamed = active.clone();
    renamed.name = "Other".into();
    assert!(!light.matches(&[renamed, queued.clone()], none));
    assert!(!light.matches(std::slice::from_ref(&queued), none));
    // A deleted item that Torbox still reports is no change.
    assert!(light.matches(&[queued], |key| *key == active.key()));
}

#[test]
fn adding_several_magnets_reports_failures_and_stops_at_the_rate_limit() {
    use ltf_mediabox::torbox::add_many_with;
    let magnets = ["a", "b", "c", "d"].map(str::to_owned);
    assert_eq!(
        add_many_with(&magnets, |_| Ok(())).unwrap(),
        "4 added to Torbox"
    );
    let mixed = add_many_with(&magnets, |magnet| match magnet {
        "b" => Err("duplicate".into()),
        _ => Ok(()),
    });
    assert_eq!(mixed.unwrap(), "3 added to Torbox · 1 failed: duplicate");
    let mut calls = 0;
    let limited = add_many_with(&magnets, |_| {
        calls += 1;
        if calls > 1 {
            Err("Torbox rate limit reached".into())
        } else {
            Ok(())
        }
    });
    assert_eq!(calls, 2);
    assert!(limited.unwrap().contains("3 failed"));
    assert!(add_many_with(&magnets, |_| Err("offline".into())).is_err());
}

#[test]
fn torrent_files_and_links_use_their_own_requests() {
    let (base, captured, worker) = mock_once("200 OK", r#"{"success":true,"data":null}"#);
    TorboxClient::with_base_url(&base)
        .unwrap()
        .add_torrent("test-key", "one.torrent", b"d4:infoe", "My name")
        .unwrap();
    let request = captured.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
    assert!(request.starts_with("POST /v1/api/torrents/createtorrent "));
    assert!(request.contains("name=\"file\"; filename=\"one.torrent\""));
    assert!(request.contains("d4:infoe") && request.contains("My name"));
    assert!(!request.contains("name=\"magnet\""));

    let (base, captured, worker) = mock_once("200 OK", r#"{"success":true,"data":null}"#);
    let client = TorboxClient::with_base_url(&base).unwrap();
    assert!(
        client
            .add_link("test-key", "ftp://example.com/a", "", "")
            .is_err()
    );
    client
        .add_link("test-key", " https://example.com/a?b=c ", "secret", "")
        .unwrap();
    let request = captured.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
    assert!(request.starts_with("POST /v1/api/webdl/createwebdownload "));
    assert!(request.ends_with("link=https%3A%2F%2Fexample.com%2Fa%3Fb%3Dc&password=secret"));

    let (base, _captured, worker) = mock_once(
        "400 Bad Request",
        r#"{"success":false,"error":"UNSUPPORTED_SITE","detail":"private"}"#,
    );
    let error = TorboxClient::with_base_url(&base)
        .unwrap()
        .add_link("test-key", "https://example.com", "", "")
        .unwrap_err();
    worker.join().unwrap();
    assert_eq!(error, "Torbox does not support this site");
}

#[test]
fn links_are_matched_with_supported_sites() {
    use ltf_mediabox::torbox::{find_site, parse_sites};
    let sites = parse_sites(&serde_json::json!({"data": [
        {"name": "Mega", "domains": ["mega.nz", "mega.co.nz"], "status": true},
        {"name": "Old", "domains": ["old.example"], "status": false},
    ]}));
    let name = |link| find_site(&sites, link).map(|site| site.name.as_str());
    assert_eq!(name("https://mega.nz/file/1"), Some("Mega"));
    assert_eq!(name("https://www.old.example/x"), Some("Old"));
    assert_eq!(name("https://notmega.nz/file/1"), None);
    assert_eq!(name("mega.nz"), None);
}

#[test]
fn cached_torrents_are_read_from_the_check() {
    let (base, captured, worker) = mock_once(
        "200 OK",
        r#"{"success":true,"data":[{"hash":"ABCDEF0123456789ABCDEF0123456789ABCDEF01","name":"x","size":1}]}"#,
    );
    let hashes = vec![
        "abcdef0123456789abcdef0123456789abcdef01".to_owned(),
        "1111111111111111111111111111111111111111".to_owned(),
    ];
    let cached = TorboxClient::with_base_url(&base)
        .unwrap()
        .check_cached("test-key", &hashes)
        .unwrap();
    let request = captured.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
    assert!(request.starts_with("POST /v1/api/torrents/checkcached?format=list&list_files=false "));
    assert!(request.to_ascii_lowercase().contains("authorization: bearer test-key"));
    assert!(request.contains(&hashes[1]));
    assert_eq!(cached.len(), 1);
    assert_eq!(cached.get(&hashes[0]), Some(&1));
    let object = serde_json::json!({"data": {"AA": {"hash": "aa"}}});
    assert!(ltf_mediabox::torbox::parse_cached(&object).contains_key("aa"));
}
