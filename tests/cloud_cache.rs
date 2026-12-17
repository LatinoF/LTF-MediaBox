use ltf_mediabox::torbox::{CloudItem, load_cache_from, save_cache_to};

#[test]
fn cloud_caches_are_scoped_by_key_without_exposing_credentials() {
    let first = ltf_mediabox::torbox::account_cache_path("test-secret-a").unwrap();
    let second = ltf_mediabox::torbox::account_cache_path("test-secret-b").unwrap();
    assert_ne!(first, second);
    assert!(!first.to_string_lossy().contains("test-secret-a"));
    assert!(ltf_mediabox::torbox::account_cache_path("").is_err());
}

#[test]
fn refreshes_coalesce_and_invalid_results_are_not_accepted() {
    let mut refresh = ltf_mediabox::torbox::RefreshCoordinator::default();
    assert!(refresh.request(false));
    assert!(!refresh.request(false));
    assert_eq!(refresh.finish(), (true, false));
    assert!(refresh.request(false));
    assert!(!refresh.request(true));
    assert!(!refresh.request(true));
    assert_eq!(refresh.finish(), (false, true));
    assert!(refresh.request(false));
    refresh.invalidate();
    assert_eq!(refresh.finish(), (false, false));
    assert_eq!(refresh.finish(), (false, false));
}

#[test]
fn malformed_cloud_responses_are_not_treated_as_empty_lists() {
    let bad_id = serde_json::json!({"success": true, "data": [{"name": "missing id"}]});
    let bad_shape = serde_json::json!({"success": true, "data": "unexpected"});
    assert!(ltf_mediabox::torbox::parse_items(&bad_id, "torrent", false).is_err());
    assert!(ltf_mediabox::torbox::parse_items(&bad_shape, "torrent", false).is_err());
}

#[test]
fn deletion_confirmation_is_required_unless_direct_mode_is_explicit() {
    assert!(ltf_mediabox::torbox::should_confirm_deletion("ask"));
    assert!(ltf_mediabox::torbox::should_confirm_deletion(""));
    assert!(ltf_mediabox::torbox::should_confirm_deletion("unknown"));
    assert!(!ltf_mediabox::torbox::should_confirm_deletion("direct"));
}

#[test]
fn cloud_filter_is_case_insensitive_and_ignores_surrounding_spaces() {
    use ltf_mediabox::torbox::matches_cloud_filter;
    assert!(matches_cloud_filter("Example Pack", "  EXAMPLE  "));
    assert!(matches_cloud_filter("Example Pack", " "));
    assert!(!matches_cloud_filter("Example Pack", "different"));
}

#[test]
fn bulk_delete_is_bounded_and_reports_failures_in_selection_order() {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    use std::time::Duration;
    let items = (0..12)
        .map(|id| CloudItem {
            id,
            name: format!("Item {id}"),
            kind: "torrent".into(),
            state: "ready".into(),
            queued: false,
            ready: true,
            files: vec![],
        })
        .collect::<Vec<_>>();
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let attempted = Mutex::new(Vec::new());
    let errors = ltf_mediabox::torbox::delete_many_with(&items, 50, |item| {
        let current = active.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(current, Ordering::SeqCst);
        attempted.lock().unwrap().push(item.id);
        std::thread::sleep(Duration::from_millis(20));
        active.fetch_sub(1, Ordering::SeqCst);
        if item.id == 1 || item.id == 8 {
            Err("mock failure".into())
        } else {
            Ok(())
        }
    });
    assert!(peak.load(Ordering::SeqCst) <= ltf_mediabox::torbox::DELETE_WORKERS);
    assert!(peak.load(Ordering::SeqCst) > 1);
    let mut attempted = attempted.into_inner().unwrap();
    attempted.sort_unstable();
    assert_eq!(attempted, (0..12).collect::<Vec<_>>());
    assert_eq!(
        errors,
        vec![
            ("Item 1".into(), "mock failure".into()),
            ("Item 8".into(), "mock failure".into()),
        ]
    );
}

#[test]
fn cloud_actions_resolve_stable_item_and_file_ids_after_reordering() {
    use ltf_mediabox::torbox::{CloudFile, find_file, find_item};
    let make = |kind: &str, queued, file_id, name: &str| CloudItem {
        id: 7,
        name: name.into(),
        kind: kind.into(),
        state: "ready".into(),
        queued,
        ready: !queued,
        files: vec![CloudFile {
            id: file_id,
            name: format!("{name}.mkv"),
            size: 12,
        }],
    };
    let torrent = make("torrent", false, 1, "torrent");
    let usenet = make("usenet", false, 1, "usenet");
    let queued = make("torrent", true, 1, "queued");
    let target = torrent.key();
    let reordered = vec![queued, usenet, torrent];
    assert_eq!(find_item(&reordered, &target).unwrap().name, "torrent");
    assert_eq!(
        find_file(&reordered, &target, 1).unwrap().1.name,
        "torrent.mkv"
    );
    assert!(find_file(&reordered, &target, 99).is_none());
    assert!(find_item(&reordered[..2], &target).is_none());
}

#[test]
fn failed_cloud_groups_retain_cache_without_reviving_deleted_items() {
    let make = |id, kind: &str, queued| CloudItem {
        id,
        name: format!("item {id}"),
        kind: kind.into(),
        state: "unknown".into(),
        queued,
        ready: false,
        files: Vec::new(),
    };
    let cached = vec![
        make(1, "torrent", false),
        make(2, "usenet", false),
        make(3, "usenet", true),
    ];
    let listing = ltf_mediabox::torbox::CloudListing {
        items: vec![make(4, "torrent", false)],
        failed: vec![("usenet".into(), false)],
    };
    let (merged, failed) = listing.merge_with_cached(&cached);
    assert_eq!(
        merged.iter().map(|item| item.id).collect::<Vec<_>>(),
        vec![4, 2]
    );
    assert_eq!(failed, vec![("usenet".to_string(), false)]);
}

#[test]
fn cloud_cache_round_trips_items() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cloud.json");
    let item = CloudItem {
        id: 42,
        name: "Pack".into(),
        kind: "torrent".into(),
        state: "ready".into(),
        queued: false,
        ready: true,
        files: vec![],
    };
    save_cache_to(&path, &[item]).unwrap();
    let restored = load_cache_from(&path).unwrap();
    assert_eq!(restored[0].id, 42);
    assert!(restored[0].ready);
}

#[test]
fn missing_cache_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        load_cache_from(&dir.path().join("missing"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn clearing_the_cache_keeps_the_queue_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "cloud_cache.json",
        "cloud_cache-abc.json",
        "queue.json",
        "settings.json",
    ] {
        std::fs::write(dir.path().join(name), b"[]").unwrap();
    }
    assert_eq!(ltf_mediabox::torbox::clear_cache_in(dir.path()).unwrap(), 2);
    assert!(dir.path().join("queue.json").exists());
    assert!(dir.path().join("settings.json").exists());
    assert_eq!(
        ltf_mediabox::torbox::clear_cache_in(&dir.path().join("missing")).unwrap(),
        0
    );
}

fn cloud_items(count: u64) -> Vec<ltf_mediabox::torbox::CloudItem> {
    (1..=count)
        .map(|id| ltf_mediabox::torbox::CloudItem {
            id,
            name: format!("Item {id}"),
            kind: "torrent".into(),
            state: String::new(),
            queued: false,
            ready: true,
            files: vec![],
        })
        .collect()
}

#[test]
fn shift_range_covers_both_ends_in_either_direction() {
    use ltf_mediabox::torbox::CloudSelection;
    let items = cloud_items(5);
    let visible = items.iter().collect::<Vec<_>>();
    let mut selection = CloudSelection::default();
    assert!(selection.toggle_range(&visible, &items[3].key(), &items[1].key()));
    let chosen = |selection: &CloudSelection| {
        items
            .iter()
            .filter(|item| selection.contains(item))
            .map(|item| item.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(chosen(&selection), [2, 3, 4]);
    // Extending from the same start keeps what is already selected.
    assert!(selection.toggle_range(&visible, &items[3].key(), &items[4].key()));
    assert_eq!(chosen(&selection), [2, 3, 4, 5]);
    // Ending on a selected item deselects the range again.
    assert!(selection.toggle_range(&visible, &items[3].key(), &items[2].key()));
    assert_eq!(chosen(&selection), [2, 5]);
    // A start that is filtered out cannot define a range.
    assert!(!selection.toggle_range(&visible[..2], &items[3].key(), &items[0].key()));
    assert_eq!(selection.len(), 2);
}

#[test]
fn select_all_shortcut_works_both_ways_on_visible_items_only() {
    use ltf_mediabox::torbox::CloudSelection;
    let items = cloud_items(4);
    let visible = items.iter().take(3).collect::<Vec<_>>();
    let mut selection = CloudSelection::default();
    selection.select(&items[0]);
    selection.select(&items[3]);
    selection.toggle_all(&visible);
    assert_eq!(selection.len(), 4);
    selection.toggle_all(&visible);
    // The item hidden by the search keeps its selection.
    assert_eq!(selection.len(), 1);
    assert!(selection.contains(&items[3]));
}
