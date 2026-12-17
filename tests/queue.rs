use ltf_mediabox::queue::{QueueRecord, load_from, save_to};
use ltf_mediabox::torbox::{CloudFile, CloudItem};

#[test]
fn pending_queue_round_trips_without_temporary_links_or_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("queue.json");
    let item = CloudItem {
        id: 5,
        name: "Pack".into(),
        kind: "torrent".into(),
        state: "ready".into(),
        queued: false,
        ready: true,
        files: vec![],
    };
    let record = QueueRecord {
        item,
        file: CloudFile {
            id: 2,
            name: "episode.mkv".into(),
            size: 100,
        },
        destination: "C:\\Downloads\\episode.mkv".into(),
        failed: true,
        pack: None,
        account: Some(ltf_mediabox::torbox::account_fingerprint("private-api-key").unwrap()),
    };
    save_to(&path, &[record]).unwrap();
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].file.id, 2);
    assert!(loaded[0].failed);
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains("token"));
    assert!(!text.contains("https://"));
    assert!(!text.contains("private-api-key"));
}

#[test]
fn absent_queue_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        load_from(&dir.path().join("missing.json"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn repeated_queue_refresh_requests_share_one_timer() {
    let mut timer = ltf_mediabox::queue::TickScheduler::default();
    assert!(timer.request());
    assert!(!timer.request());
    assert!(!timer.request());
    timer.received();
    assert!(timer.request());
    assert!(!timer.request());
}

#[test]
fn pack_records_share_an_id_keep_paths_and_survive_queue_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let item = CloudItem {
        id: 5,
        name: "Series".into(),
        kind: "torrent".into(),
        state: "ready".into(),
        queued: false,
        ready: true,
        files: vec![
            CloudFile {
                id: 1,
                name: "Season 1/one.mkv".into(),
                size: 10,
            },
            CloudFile {
                id: 2,
                name: "Season 2/two.mkv".into(),
                size: 20,
            },
        ],
    };
    let records = ltf_mediabox::queue::prepare_pack(&item, dir.path(), "account-a").unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.item.files.is_empty()));
    assert!(
        records
            .iter()
            .all(|record| record.account.as_deref() == Some("account-a"))
    );
    let group = records[0].pack.as_ref().unwrap();
    assert_eq!(records[1].pack.as_ref(), Some(group));
    assert!(std::path::Path::new(&records[1].destination).ends_with("Season 2\\two.mkv"));
    let other = ltf_mediabox::queue::prepare_pack(&item, dir.path(), "account-a").unwrap();
    assert_ne!(other[0].pack.as_ref().unwrap().id, group.id);
    let path = dir.path().join("queue.json");
    save_to(&path, &records).unwrap();
    let loaded = load_from(&path).unwrap();
    assert_eq!(loaded[0].pack.as_ref(), Some(group));
    let mut not_ready = item;
    not_ready.ready = false;
    assert!(ltf_mediabox::queue::prepare_pack(&not_ready, dir.path(), "account-a").is_err());
}

#[test]
fn pack_progress_combines_files_without_claiming_unknown_totals() {
    use ltf_mediabox::transfer::{Progress, State};
    let progress = |state, bytes, total, speed| Progress {
        state,
        bytes,
        total,
        error: None,
        bytes_per_second: speed,
        eta_seconds: None,
        detail: String::new(),
    };
    let complete = progress(State::Completed, 10, Some(10), 0.0);
    let active = progress(State::Running, 5, Some(20), 4.0);
    let failed = progress(State::Failed, 2, None, 0.0);
    let aggregate =
        ltf_mediabox::queue::aggregate_pack([(&complete, 10), (&active, 20), (&failed, 30)]);
    assert_eq!(aggregate.bytes, 17);
    assert_eq!(aggregate.total, Some(60));
    assert_eq!(aggregate.bytes_per_second, 4.0);
    assert_eq!(
        (aggregate.completed, aggregate.active, aggregate.failed),
        (1, 1, 1)
    );
    let unknown = ltf_mediabox::queue::aggregate_pack([(&failed, 0)]);
    assert_eq!(unknown.total, None);
}

#[test]
fn legacy_queue_records_default_to_not_failed() {
    let data = serde_json::json!({
        "item": {"id": 5, "name": "Pack", "kind": "torrent", "state": "ready", "queued": false, "ready": true, "files": []},
        "file": {"id": 2, "name": "episode.mkv", "size": 100},
        "destination": "C:\\Downloads\\episode.mkv"
    });
    let record: QueueRecord = serde_json::from_value(data).unwrap();
    assert!(!record.failed);
    assert!(record.pack.is_none());
    assert!(record.account.is_none());
    assert_eq!(
        ltf_mediabox::queue::account_status(&record, Some("account-a")),
        ltf_mediabox::queue::AccountStatus::Unbound
    );
    assert_eq!(
        ltf_mediabox::queue::account_status(&record, None),
        ltf_mediabox::queue::AccountStatus::NoKey
    );
    assert_eq!(
        ltf_mediabox::queue::restored_control(&record).state(),
        ltf_mediabox::transfer::State::Paused
    );
    let mut failed_record = record;
    failed_record.failed = true;
    failed_record.account = Some("account-a".into());
    assert_eq!(
        ltf_mediabox::queue::account_status(&failed_record, Some("account-a")),
        ltf_mediabox::queue::AccountStatus::Matches
    );
    assert_eq!(
        ltf_mediabox::queue::account_status(&failed_record, Some("account-b")),
        ltf_mediabox::queue::AccountStatus::Different
    );
    assert_eq!(
        ltf_mediabox::queue::restored_control(&failed_record).state(),
        ltf_mediabox::transfer::State::Failed
    );
}

#[test]
fn paused_queue_item_does_not_consume_a_download_slot() {
    use ltf_mediabox::transfer::{self, Control, State};
    use std::{sync::mpsc, time::Duration};
    transfer::set_max_concurrent(1).unwrap();
    let paused = Control::default();
    paused.set(State::Paused);
    let paused_worker = paused.clone();
    let (started_tx, started_rx) = mpsc::channel();
    let first = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        transfer::download_with_resolver(
            || panic!("a paused item must not resolve a download link"),
            std::path::PathBuf::from("unused"),
            paused_worker,
        );
    });
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let active = Control::default();
    let active_worker = active.clone();
    let (resolved_tx, resolved_rx) = mpsc::channel();
    let second = std::thread::spawn(move || {
        transfer::download_with_resolver(
            || {
                let _ = resolved_tx.send(());
                Err("test resolver".into())
            },
            std::path::PathBuf::from("unused"),
            active_worker,
        );
    });
    let result = resolved_rx.recv_timeout(Duration::from_secs(2));
    active.set(State::Cancelled);
    paused.set(State::Cancelled);
    first.join().unwrap();
    second.join().unwrap();
    transfer::set_max_concurrent(3).unwrap();
    assert!(
        result.is_ok(),
        "paused item occupied the only available slot"
    );
}

#[test]
fn download_link_requires_credentials_before_any_network_request() {
    let data = serde_json::json!({
        "item": {"id": 5, "name": "Pack", "kind": "torrent", "state": "ready", "queued": false, "ready": true, "files": []},
        "file": {"id": 2, "name": "episode.mkv", "size": 100},
        "destination": "C:\\Downloads\\episode.mkv"
    });
    let record: QueueRecord = serde_json::from_value(data).unwrap();
    assert_eq!(
        ltf_mediabox::torbox::download_url("", &record.item, &record.file).unwrap_err(),
        "Set your Torbox API key in Settings"
    );
}

#[test]
fn single_file_pack_is_saved_directly_in_the_download_folder() {
    let dir = tempfile::tempdir().unwrap();
    let item = CloudItem {
        id: 5,
        name: "Movie release".into(),
        kind: "torrent".into(),
        state: "ready".into(),
        queued: false,
        ready: true,
        files: vec![CloudFile {
            id: 1,
            name: "Movie release/movie.mkv".into(),
            size: 10,
        }],
    };
    let records = ltf_mediabox::queue::prepare_pack(&item, dir.path(), "account-a").unwrap();
    assert_eq!(records.len(), 1);
    assert!(records[0].pack.is_none());
    assert_eq!(
        std::path::Path::new(&records[0].destination),
        dir.path().join("movie.mkv")
    );
}
