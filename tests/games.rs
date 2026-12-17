use ltf_mediabox::{
    color,
    discover::{Filters, parse_steam_games, torrent_query},
};
use serde_json::json;

#[test]
fn steam_games_have_cover_year_and_genres() {
    let item = |id: u64, kind: u64, descriptors: &[u64]| {
        json!({
            "appid": id, "type": kind, "name": "Example™ Game®: Part 2", "content_descriptorids": descriptors,
            "tagids": [1667, 19, 5], "release": {"steam_release_date": 1_600_000_000},
            "basic_info": {"short_description": "Text"},
            "assets": {"asset_url_format": "steam/apps/7/${FILENAME}?t=1", "library_capsule": "abc/library_capsule.jpg"}
        })
    };
    let value = json!({"response": {"store_items": [item(7, 0, &[2, 5]), item(8, 4, &[]), item(9, 0, &[3])]}});
    let games = parse_steam_games(&value).unwrap();
    assert_eq!(games.len(), 1, "demos and adult games are left out");
    let game = &games[0];
    assert_eq!(
        game.poster.as_deref(),
        Some(
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/7/abc/library_capsule.jpg?t=1"
        )
    );
    assert_eq!((game.kind.as_str(), game.year), ("Game", Some(2020)));
    assert_eq!(game.genres, ["Action", "Horror"]);
    assert_eq!(torrent_query(game), "Example Game: Part 2");
    let filters = Filters {
        kind: Some(3),
        ..Default::default()
    };
    assert!(filters.matches(game) && !filters.includes_kind("Anime"));
    assert!(parse_steam_games(&json!({})).is_err());
}

#[test]
fn colors_survive_the_conversion_of_the_picker() {
    for value in (0..=255).step_by(15) {
        for rgb in [(value, 130, 246), (59, value, 20), (200, 200, value)] {
            let (hue, saturation, brightness) = color::to_hsv(rgb);
            assert_eq!(color::from_hsv(hue, saturation, brightness), rgb);
        }
    }
    assert_eq!(color::parse_hex("3b82f6"), Some((59, 130, 246)));
    assert_eq!(color::parse_hex(" #3B82F6 "), Some((59, 130, 246)));
    assert_eq!(color::parse_hex("#3B82"), None);
    assert_eq!(color::to_hex((59, 130, 246)), "#3B82F6");
}
