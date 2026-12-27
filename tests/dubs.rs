use ltf_mediabox::catalog::Title;
use ltf_mediabox::dubs::{Dub, Dubs};
use serde_json::json;

fn anime(id: &str, mal_id: Option<u64>, title: &str, release: &str) -> Title {
    Title {
        id: id.into(),
        title: title.into(),
        kind: "Anime".into(),
        poster: None,
        description: None,
        year: None,
        list_status: None,
        genres: vec![],
        mal_id,
        release: Some(release.into()),
    }
}

fn dubs() -> Dubs {
    Dubs::parse(
        Some(&json!({"dubbed": [1, 2, 3, 4, 5], "incomplete": [6]})),
        Some(&json!({
            "days": {"Sunday": [
                {"malId": 2, "dubbedEpisodes": 10, "totalEpisodes": 12, "suspended": false,
                 "media": {"anilistId": 200}},
                {"malId": 3, "dubbedEpisodes": 1165, "totalEpisodes": null, "suspended": false,
                 "media": null},
                {"malId": 8, "dubbedEpisodes": 4, "totalEpisodes": 12, "suspended": true,
                 "media": {"anilistId": 800}}
            ]},
            "upcoming": [{"season": "Winter 2027", "items": [
                {"title": "One-Punch Man Season 3 Part 2", "date": "February 27, 2027", "confirmed": true},
                {"title": "Some Rumor", "date": null, "confirmed": false}
            ]}]
        })),
    )
}

#[test]
fn dub_of_an_anime_comes_from_the_most_precise_source() {
    let dubs = dubs();
    let short = |title: &Title| dubs.of(title).unwrap().short();
    let airing = anime("200", Some(2), "Ao Ashi Season 2", "FINISHED");
    assert_eq!(short(&airing), "Dub Ep 10 / 12");
    let dub = dubs.of(&airing).unwrap();
    assert_eq!(dub.long(), "Episode 10 of 12 · new episodes on Sunday");
    assert!((dub.percent().unwrap() - 83.33).abs() < 0.01);
    let endless = anime("300", Some(3), "One Piece", "RELEASING");
    assert_eq!(short(&endless), "Dub Ep 1165");
    assert_eq!(dubs.of(&endless).unwrap().percent(), None);
    let paused = anime("800", None, "Paused", "FINISHED");
    assert_eq!(short(&paused), "Dub paused Ep 4 / 12");
    let finished = anime("1", Some(1), "Old", "FINISHED");
    assert_eq!(short(&finished), "Dubbed");
    assert_eq!(dubs.of(&finished).unwrap().percent(), Some(100.0));
    assert_eq!(
        short(&anime("6", Some(6), "Some", "FINISHED")),
        "Partly dubbed"
    );
    assert_eq!(short(&anime("9", Some(9), "Other", "FINISHED")), "No dub");
}

#[test]
fn an_announced_dub_is_not_shown_as_available() {
    let dubs = dubs();
    // The list of dubs already has it, but the first episode is not out yet.
    let dated = anime("400", Some(4), "One Punch Man Season 3 Part 2", "FINISHED");
    assert_eq!(
        dubs.of(&dated),
        Some(Dub::Announced(Some("February 27, 2027".into())))
    );
    assert_eq!(dubs.of(&dated).unwrap().short(), "Dub from Feb 27");
    let later = anime("500", Some(5), "Next Season", "NOT_YET_RELEASED");
    assert_eq!(dubs.of(&later), Some(Dub::Announced(None)));
    let running = anime("500", Some(5), "Next Season", "RELEASING");
    assert_eq!(dubs.of(&running), Some(Dub::Confirmed));
    let rumor = anime("700", Some(7), "Some Rumor", "RELEASING");
    assert_eq!(dubs.of(&rumor), Some(Dub::Missing));
}

#[test]
fn an_unknown_dub_stays_unknown() {
    let mut dubs = dubs();
    // Without a MyAnimeList id the list says nothing about it.
    assert_eq!(dubs.of(&anime("9", None, "Other", "FINISHED")), None);
    let mut series = anime("1", Some(1), "Old", "FINISHED");
    series.kind = "Series".into();
    assert_eq!(dubs.of(&series), None);
    let known = anime("1", Some(1), "Old", "FINISHED");
    assert_eq!(Dubs::default().of(&known), None);
    // A broken answer neither counts nor replaces the last good one.
    let broken = Dubs::parse(Some(&json!({"dubbed": []})), Some(&json!("error")));
    assert!(!broken.is_complete());
    assert_eq!(broken.of(&known), None);
    dubs.update(broken);
    assert!(dubs.is_complete());
    assert_eq!(dubs.of(&known), Some(Dub::Complete));
}
