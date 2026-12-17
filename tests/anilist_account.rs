use ltf_mediabox::anilist::library_query_for_username;

#[test]
fn custom_lists_are_deduplicated_and_keep_the_status() {
    let response = serde_json::json!({"data":{"MediaListCollection":{"lists":[
        {"entries":[{"status":"CURRENT","media":{"id":12,"title":{"romaji":"Example"}}}]},
        {"entries":[{"status":"CURRENT","media":{"id":12,"title":{"romaji":"Example"}}}]}
    ]}}});
    let entries = ltf_mediabox::anilist::parse_library(&response).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].list_status.as_deref(), Some("CURRENT"));
}

#[test]
fn public_profile_request_uses_username_variable() {
    let request = library_query_for_username("ExampleUser").unwrap();
    assert_eq!(request["variables"]["userName"], "ExampleUser");
    assert!(
        request["query"]
            .as_str()
            .unwrap()
            .contains("MediaListCollection")
    );
}

#[test]
fn empty_username_is_rejected() {
    assert!(library_query_for_username("  ").is_err());
}

#[test]
fn status_change_only_touches_episodes_when_asked() {
    use ltf_mediabox::anilist::status_request;
    let request = status_request(12, "COMPLETED", Some(24)).unwrap();
    assert_eq!(
        request["variables"],
        serde_json::json!({"mediaId": 12, "status": "COMPLETED", "progress": 24})
    );
    let request = status_request(12, "PAUSED", None).unwrap();
    assert!(request["variables"].get("progress").is_none());
    assert!(status_request(12, "ALL", None).is_err());
}
