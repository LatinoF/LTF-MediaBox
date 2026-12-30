//! Seasons of an anime: AniList links each one to the ones before and after
//! it, including the movies and specials that continue the story.

use crate::catalog::{Title, http, parse_anime};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// One part of a series.
#[derive(Clone, Debug, PartialEq)]
pub struct Season {
    pub title: Title,
    /// "TV", "Movie" and so on; empty when not known yet.
    pub format: String,
    pub episodes: Option<u64>,
    /// Year, month and day it starts; the unknown ones come last.
    start: (u64, u64, u64),
}

impl Season {
    /// Such as "TV · 2023 · 13 episodes".
    pub fn facts(&self) -> String {
        let episodes = |count: u64| match count {
            1 => "1 episode".to_owned(),
            _ => format!("{count} episodes"),
        };
        let release = self.title.release.as_deref();
        let length = match (release, self.title.aired, self.episodes) {
            (Some("NOT_YET_RELEASED"), ..) => Some("Upcoming".to_owned()),
            // Movies have a single episode, which says nothing.
            (_, _, Some(1)) if self.format == "Movie" => None,
            (Some("RELEASING"), Some(aired), Some(total)) => {
                Some(format!("{aired} of {total} episodes"))
            }
            (Some("RELEASING"), Some(aired), None) => Some(episodes(aired)),
            (_, _, total) => total.map(episodes),
        };
        [
            Some(self.format.clone()).filter(|format| !format.is_empty()),
            self.title.year.map(|year| year.to_string()),
            length,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

const FIELDS: &str = "id type idMal status format episodes nextAiringEpisode{episode} title{english romaji} coverImage{large} description(asHtml:false) startDate{year month day} genres";

/// Request for some anime with the ones around them, two steps away.
fn request(ids: &[u64]) -> Value {
    let query = format!(
        "query($ids:[Int]){{Page(perPage:50){{media(id_in:$ids,type:ANIME){{{FIELDS} relations{{edges{{relationType(version:2) node{{{FIELDS} relations{{edges{{relationType(version:2) node{{id type}}}}}}}}}}}}}}}}}}"
    );
    json!({"query": query, "variables": {"ids": ids}})
}

fn parse_season(media: &Value) -> Option<Season> {
    let wrapper = json!({"data": {"Page": {"media": [media]}}});
    let title = parse_anime(&wrapper).ok()?.pop()?;
    let date = |part: &str| media["startDate"][part].as_u64().unwrap_or(u64::MAX);
    Some(Season {
        title,
        format: match media["format"].as_str().unwrap_or_default() {
            "TV_SHORT" => "TV short",
            "MOVIE" => "Movie",
            "SPECIAL" => "Special",
            "MUSIC" => "Music",
            other => other,
        }
        .to_owned(),
        episodes: media["episodes"].as_u64(),
        start: (date("year"), date("month"), date("day")),
    })
}

/// Series found so far while following the links.
#[derive(Default)]
pub struct Chain {
    seasons: HashMap<u64, Season>,
    /// Anime whose links are known.
    followed: HashSet<u64>,
}

impl Chain {
    /// Read one answer and return the anime to ask for next.
    pub fn add(&mut self, answer: &Value) -> Vec<u64> {
        let mut found = HashSet::new();
        for media in answer
            .pointer("/data/Page/media")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            self.visit(media, &mut found);
        }
        found.retain(|id| !self.followed.contains(id));
        let mut next = found.into_iter().collect::<Vec<_>>();
        next.sort_unstable();
        next
    }

    fn visit(&mut self, media: &Value, found: &mut HashSet<u64>) {
        let Some(id) = media["id"].as_u64() else {
            return;
        };
        if let Some(season) = parse_season(media) {
            self.seasons.entry(id).or_insert(season);
        }
        let Some(edges) = media["relations"]["edges"].as_array() else {
            found.insert(id);
            return;
        };
        self.followed.insert(id);
        for edge in edges {
            if matches!(edge["relationType"].as_str(), Some("PREQUEL" | "SEQUEL"))
                && edge["node"]["type"] == "ANIME"
            {
                self.visit(&edge["node"], found);
            }
        }
    }

    /// The parts in the order they came out.
    pub fn finish(self) -> Vec<Season> {
        let mut seasons = self.seasons.into_iter().collect::<Vec<_>>();
        seasons.sort_by_key(|(id, season)| (season.start, *id));
        seasons.into_iter().map(|(_, season)| season).collect()
    }
}

/// All parts of the series of an anime, itself included.
pub fn load(anilist_id: &str) -> Result<Vec<Season>, String> {
    /// Enough for the longest series, and an end for endless ones.
    const ROUNDS: usize = 8;
    let mut next = vec![
        anilist_id
            .parse::<u64>()
            .map_err(|_| "Not an AniList id".to_owned())?,
    ];
    let client = http()?;
    let mut chain = Chain::default();
    for round in 0..ROUNDS {
        next.truncate(50);
        let answer = client
            .post("https://graphql.anilist.co")
            .json(&request(&next))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::json::<Value>);
        match answer {
            Ok(answer) => next = chain.add(&answer),
            // What is known already is better than nothing.
            Err(_) if round > 0 => break,
            Err(_) => return Err("AniList is unavailable".into()),
        }
        if next.is_empty() {
            break;
        }
    }
    Ok(chain.finish())
}
