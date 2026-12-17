use ltf_mediabox::refract::{key, parse_entry, statuses};
use serde_json::json;

#[test]
fn library_entries_become_titles_and_anime_stay_out() {
    let show = json!({"type": "show", "is_anime": false, "title": "Severance", "year": 2022,
        "status": "up_to_date", "ids": {"refract": "abc-1", "tmdb": 95396}});
    let entry = parse_entry(&show).unwrap();
    assert_eq!(entry.refract_id, "abc-1");
    assert_eq!(
        (entry.title.kind.as_str(), entry.title.id.as_str()),
        ("Series", "95396")
    );
    assert_eq!(entry.title.list_status.as_deref(), Some("up_to_date"));
    assert_eq!(key(&entry.title.kind, &entry.title.id), "Series/95396");
    let movie = json!({"type": "movie", "is_anime": false, "title": null, "original_title": "Le Film",
        "year": null, "status": "planned", "ids": {"refract": "m", "tmdb": 7}});
    assert_eq!(parse_entry(&movie).unwrap().title.title, "Le Film");
    let anime = json!({"type": "show", "is_anime": true, "title": "Frieren", "status": "planned",
        "ids": {"refract": "a", "tmdb": 209867}});
    assert!(parse_entry(&anime).is_none());
    let without_id = json!({"type": "movie", "is_anime": false, "title": "X", "status": "planned",
        "ids": {"refract": "x", "tmdb": null}});
    assert!(parse_entry(&without_id).is_none());
    assert_eq!(statuses("Movie"), ["planned", "completed"]);
    assert_eq!(statuses("Series").len(), 6);
}
