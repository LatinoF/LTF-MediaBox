use ltf_mediabox::seasons::Chain;
use serde_json::{Value, json};

fn media(id: u64, year: Option<u64>, links: Option<Vec<(&str, Value)>>) -> Value {
    let mut media = json!({
        "id": id, "type": "ANIME", "status": "FINISHED", "format": "TV", "episodes": 12,
        "title": {"english": format!("Part {id}")},
        "startDate": {"year": year, "month": 4, "day": 1}
    });
    if let Some(links) = links {
        media["relations"]["edges"] = links
            .into_iter()
            .map(|(kind, node)| json!({"relationType": kind, "node": node}))
            .collect();
    }
    media
}

fn answer(list: Vec<Value>) -> Value {
    json!({"data": {"Page": {"media": list}}})
}

#[test]
fn seasons_are_followed_in_both_directions_and_sorted() {
    let id = |id: u64| json!({"id": id, "type": "ANIME"});
    let mut chain = Chain::default();
    let next = chain.add(&answer(vec![media(
        2,
        Some(2021),
        Some(vec![
            ("SEQUEL", media(3, None, Some(vec![("PREQUEL", id(2))]))),
            (
                "PREQUEL",
                media(
                    1,
                    Some(2019),
                    Some(vec![("SEQUEL", id(2)), ("PREQUEL", id(9))]),
                ),
            ),
            ("SPIN_OFF", media(7, Some(2020), Some(vec![]))),
            ("PREQUEL", json!({"id": 8, "type": "MANGA"})),
        ]),
    )]));
    assert_eq!(next, [9]);
    let next = chain.add(&answer(vec![media(
        9,
        Some(2015),
        Some(vec![(
            "SEQUEL",
            media(1, Some(2019), Some(vec![("PREQUEL", id(9))])),
        )]),
    )]));
    assert!(next.is_empty());
    // The part without a date is still to come.
    let names = chain.finish();
    let names = names.iter().map(|season| season.title.title.as_str());
    assert_eq!(
        names.collect::<Vec<_>>(),
        ["Part 9", "Part 1", "Part 2", "Part 3"]
    );
}

#[test]
fn facts_of_a_season_tell_its_length() {
    let facts = |change: Value| {
        let mut item = media(1, Some(2023), Some(vec![]));
        for (key, value) in change.as_object().unwrap() {
            item[key] = value.clone();
        }
        let mut chain = Chain::default();
        chain.add(&answer(vec![item]));
        chain.finish()[0].facts()
    };
    assert_eq!(facts(json!({})), "TV · 2023 · 12 episodes");
    assert_eq!(
        facts(json!({"format": "MOVIE", "episodes": 1})),
        "Movie · 2023"
    );
    assert_eq!(
        facts(json!({"format": "SPECIAL", "episodes": 1})),
        "Special · 2023 · 1 episode"
    );
    assert_eq!(
        facts(json!({"status": "RELEASING", "nextAiringEpisode": {"episode": 11}})),
        "TV · 2023 · 10 of 12 episodes"
    );
    assert_eq!(
        facts(json!({"status": "NOT_YET_RELEASED", "episodes": null})),
        "TV · 2023 · Upcoming"
    );
}
