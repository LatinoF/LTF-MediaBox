//! Torrentio and Il Corsaro Viola: Stremio add-ons that list the torrents of a
//! film, or of one episode of a series, by IMDb or Kitsu id. For series and
//! anime only packs are kept: the other sources already list single episodes.

use crate::torrents::{Torrent, build_magnet, valid_magnet};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

/// What the add-ons are asked about.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Movie {
        imdb: String,
    },
    /// Seasons with their numbers of episodes; specials are left out.
    Series {
        imdb: String,
        seasons: Vec<(u32, u32)>,
    },
    /// AniList keeps every season of an anime apart, and so does Kitsu.
    Anime {
        kitsu: String,
        episodes: Option<u32>,
    },
}

/// At most this many seasons are asked about, one request each.
const MAX_SEASONS: usize = 30;

fn valid_imdb(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The ids of a title. Films and series come from TheMovieDB, anime from
/// AniList and Kitsu.
pub fn target(kind: &str, id: &str, tmdb_key: &str) -> Option<Target> {
    if !id.bytes().all(|byte| byte.is_ascii_digit()) || id.is_empty() {
        return None;
    }
    let client = crate::catalog::http().ok()?;
    let json = |request: reqwest::blocking::RequestBuilder| -> Option<Value> {
        request
            .send()
            .and_then(|response| response.error_for_status())
            .ok()?
            .json()
            .ok()
    };
    match kind {
        "Movie" if !tmdb_key.trim().is_empty() => {
            let value = json(
                client
                    .get(format!(
                        "https://api.themoviedb.org/3/movie/{id}/external_ids"
                    ))
                    .query(&[("api_key", tmdb_key)]),
            )?;
            let imdb = value["imdb_id"].as_str().filter(|id| valid_imdb(id))?;
            Some(Target::Movie { imdb: imdb.into() })
        }
        "Series" if !tmdb_key.trim().is_empty() => {
            let value = json(
                client
                    .get(format!("https://api.themoviedb.org/3/tv/{id}"))
                    .query(&[
                        ("api_key", tmdb_key),
                        ("append_to_response", "external_ids"),
                    ]),
            )?;
            parse_series(&value)
        }
        "Anime" => {
            let anilist = id.parse::<u64>().ok()?;
            let from_anilist = || {
                let value = json(
                    client
                        .post("https://graphql.anilist.co")
                        .json(&serde_json::json!({
                            "query": "query($id:Int){Media(id:$id,type:ANIME){idMal episodes startDate{year} title{romaji english}}}",
                            "variables": {"id": anilist},
                        })),
                )?;
                let media = &value["data"]["Media"];
                let episodes = media["episodes"].as_u64().map(|count| count as u32);
                // Recent anime often have no link from MyAnimeList on Kitsu yet.
                let kitsu = media["idMal"]
                    .as_u64()
                    .and_then(|mal| kitsu_id(&client, mal))
                    .or_else(|| {
                        let year = media["startDate"]["year"].as_u64()?;
                        ["romaji", "english"].iter().find_map(|kind| {
                            kitsu_by_name(&client, media["title"][kind].as_str()?, year)
                        })
                    })?;
                Some(Target::Anime { kitsu, episodes })
            };
            from_anilist().or_else(|| {
                let entry = kitsu_entry(anilist)?;
                Some(Target::Anime {
                    kitsu: entry.id,
                    episodes: entry.episodes,
                })
            })
        }
        _ => None,
    }
}

/// Seasons and IMDb id of a TheMovieDB series.
pub fn parse_series(value: &Value) -> Option<Target> {
    let imdb = value["external_ids"]["imdb_id"]
        .as_str()
        .filter(|id| valid_imdb(id))?;
    let seasons = value["seasons"]
        .as_array()?
        .iter()
        .filter_map(|season| {
            let number = season["season_number"].as_u64()? as u32;
            let episodes = season["episode_count"].as_u64()? as u32;
            (number > 0 && episodes > 0).then_some((number, episodes))
        })
        .collect::<Vec<_>>();
    (!seasons.is_empty()).then(|| Target::Series {
        imdb: imdb.into(),
        seasons,
    })
}

static KITSU: LazyLock<std::sync::Mutex<std::collections::HashMap<u64, String>>> =
    LazyLock::new(Default::default);

/// Kitsu's id of a MyAnimeList anime, kept for the rest of the session.
fn kitsu_id(client: &reqwest::blocking::Client, mal: u64) -> Option<String> {
    if let Some(id) = KITSU.lock().ok()?.get(&mal) {
        return Some(id.clone());
    }
    let value: Value = client
        .get("https://kitsu.app/api/edge/mappings")
        .query(&[
            ("filter[externalSite]", "myanimelist/anime"),
            ("filter[externalId]", &mal.to_string()),
            ("include", "item"),
        ])
        .send()
        .and_then(|response| response.error_for_status())
        .ok()?
        .json()
        .ok()?;
    let id = value["data"]
        .as_array()?
        .iter()
        .find(|mapping| mapping["relationships"]["item"]["data"]["type"] == "anime")?
        ["relationships"]["item"]["data"]["id"]
        .as_str()?
        .to_owned();
    id.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
    KITSU.lock().ok()?.insert(mal, id.clone());
    Some(id)
}

/// What Kitsu knows about an anime of AniList.
pub struct KitsuEntry {
    pub id: String,
    pub names: Vec<String>,
    pub episodes: Option<u32>,
}

/// The Kitsu entry linked to an AniList anime, for when AniList is busy.
pub fn kitsu_entry(anilist: u64) -> Option<KitsuEntry> {
    let value: Value = crate::catalog::http()
        .ok()?
        .get("https://kitsu.app/api/edge/mappings")
        .query(&[
            ("filter[externalSite]", "anilist/anime"),
            ("filter[externalId]", &anilist.to_string()),
            ("include", "item"),
        ])
        .send()
        .and_then(|response| response.error_for_status())
        .ok()?
        .json()
        .ok()?;
    parse_kitsu_entry(&value)
}

pub fn parse_kitsu_entry(value: &Value) -> Option<KitsuEntry> {
    let anime = value["included"]
        .as_array()?
        .iter()
        .find(|item| item["type"] == "anime")?;
    let id = anime["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))?;
    let attributes = &anime["attributes"];
    let titles = &attributes["titles"];
    let mut names: Vec<String> = Vec::new();
    for name in [
        &titles["en_jp"],
        &titles["en"],
        &titles["en_us"],
        &attributes["canonicalTitle"],
    ]
    .into_iter()
    .chain(
        attributes["abbreviatedTitles"]
            .as_array()
            .into_iter()
            .flatten(),
    )
    .filter_map(Value::as_str)
    {
        if name.is_ascii() && !name.trim().is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    Some(KitsuEntry {
        id: id.to_owned(),
        names,
        episodes: attributes["episodeCount"]
            .as_u64()
            .map(|count| count as u32),
    })
}

/// Kitsu's id of the anime with this name that started in this year.
fn kitsu_by_name(client: &reqwest::blocking::Client, name: &str, year: u64) -> Option<String> {
    let value: Value = client
        .get("https://kitsu.app/api/edge/anime")
        .query(&[("filter[text]", name), ("page[limit]", "5")])
        .send()
        .and_then(|response| response.error_for_status())
        .ok()?
        .json()
        .ok()?;
    let year = year.to_string();
    value["data"].as_array()?.iter().find(|anime| {
        anime["attributes"]["startDate"]
            .as_str()
            .is_some_and(|date| date.starts_with(&year))
    })?["id"]
        .as_str()
        .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
}

/// The requests for a target: a path and, for series, the season it asks about.
fn requests(target: &Target) -> Vec<(String, Option<u32>)> {
    match target {
        Target::Movie { imdb } => vec![(format!("/stream/movie/{imdb}.json"), None)],
        Target::Series { imdb, seasons } => seasons
            .iter()
            .take(MAX_SEASONS)
            .map(|(season, _)| {
                (
                    format!("/stream/series/{imdb}:{season}:1.json"),
                    Some(*season),
                )
            })
            .collect(),
        // Il Corsaro Viola only answers anime asked about as series.
        Target::Anime { kitsu, .. } => vec![(format!("/stream/series/kitsu:{kitsu}:1.json"), None)],
    }
}

/// Il Corsaro Viola blocks an address for a while after about eight
/// searches in a minute, longer each time; the app stays below that.
const VIOLA_PER_MINUTE: usize = 6;
/// Pause after Il Corsaro Viola reported its limit anyway.
const VIOLA_PAUSE: std::time::Duration = std::time::Duration::from_secs(130);

#[derive(Default)]
struct Budget {
    asked: std::collections::VecDeque<std::time::Instant>,
    paused_until: Option<std::time::Instant>,
}

static VIOLA: LazyLock<std::sync::Mutex<Budget>> = LazyLock::new(Default::default);

/// How many of `wanted` requests Il Corsaro Viola may get now, counted as
/// sent; an error while it is paused.
fn viola_allowance(wanted: usize) -> Result<usize, String> {
    let mut budget = VIOLA
        .lock()
        .map_err(|_| "Il Corsaro Viola failed".to_owned())?;
    let now = std::time::Instant::now();
    if let Some(until) = budget.paused_until.filter(|until| *until > now) {
        return Err(format!(
            "Il Corsaro Viola asked to wait; it is searched again in {} s",
            (until - now).as_secs() + 1
        ));
    }
    while budget
        .asked
        .front()
        .is_some_and(|time| now.duration_since(*time).as_secs() >= 60)
    {
        budget.asked.pop_front();
    }
    let allowed = wanted.min(VIOLA_PER_MINUTE.saturating_sub(budget.asked.len()));
    budget.asked.extend(std::iter::repeat_n(now, allowed));
    Ok(allowed)
}

fn pause_viola() {
    if let Ok(mut budget) = VIOLA.lock() {
        budget.paused_until = Some(std::time::Instant::now() + VIOLA_PAUSE);
    }
}

/// Ask one add-on about a target, every season at once.
pub fn search(
    client: &reqwest::blocking::Client,
    base: &str,
    source: &str,
    target: &Target,
) -> Result<Vec<Torrent>, String> {
    // Il Corsaro Viola limits how often it may be asked.
    let at_once = if source == "Torrentio" { 6 } else { 2 };
    let mut all = requests(target);
    let viola = source != "Torrentio";
    if viola {
        let allowed = viola_allowance(all.len())?;
        if allowed == 0 {
            return Err(
                "Il Corsaro Viola was searched often in the last minute; try again shortly".into(),
            );
        }
        all.truncate(allowed);
    }
    let mut answers = Vec::new();
    for group in all.chunks(at_once) {
        answers.extend(std::thread::scope(|scope| {
            group
                .iter()
                .map(|(path, season)| {
                    scope.spawn(move || {
                        let request = client.get(format!("{base}{path}"));
                        crate::torrents::fetch_text(source, request).map(|text| (text, *season))
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err(format!("{source} failed")))
                })
                .collect::<Vec<_>>()
        }));
    }
    let mut results = Vec::<Torrent>::new();
    let mut error = None;
    for answer in answers {
        match answer {
            Ok((text, season)) => {
                let value: Value = serde_json::from_str(&text)
                    .map_err(|_| format!("{source} returned an invalid response"))?;
                for torrent in parse_streams(&value, source, target, season) {
                    if !results.iter().any(|known| known.magnet == torrent.magnet) {
                        results.push(torrent);
                    }
                }
            }
            Err(reason) => {
                if viola && reason.contains("rate limit") {
                    pause_viola();
                }
                error = Some(reason);
            }
        }
    }
    // Some seasons may fail while others answer.
    match error {
        Some(reason) if results.is_empty() => Err(reason),
        _ => Ok(results),
    }
}

/// The torrents of an add-on's answer. `season` is the one asked about.
pub fn parse_streams(
    value: &Value,
    source: &str,
    target: &Target,
    season: Option<u32>,
) -> Vec<Torrent> {
    let packs_only = !matches!(target, Target::Movie { .. });
    value["streams"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|stream| {
            let hash = stream["infoHash"].as_str()?.to_ascii_lowercase();
            let title = stream["title"].as_str()?;
            let lines = title.lines().map(str::trim).collect::<Vec<_>>();
            let name = clean_name(lines.first()?);
            if name.is_empty() || russian(&name, title) || other_language(title) {
                return None;
            }
            // The line with the size; a pack has its file name before it.
            let stats = lines.iter().position(|line| line.contains("💾"))?;
            let folder = stream["folderSize"].as_u64();
            let file = stream["size"]
                .as_u64()
                .or_else(|| size_after_disk(lines[stats]))
                .unwrap_or(0);
            let (size, estimate) = match folder {
                // Il Corsaro Viola gives the size of the whole torrent.
                Some(total) if total > 0 => {
                    if packs_only && total < file.saturating_mul(3) / 2 {
                        return None;
                    }
                    (total, None)
                }
                _ => {
                    let pack = stats >= 2;
                    if packs_only && !pack {
                        return None;
                    }
                    match (pack && packs_only, episodes_in(&name, target, season)) {
                        (true, Some(count)) if count > 1 && file > 0 => {
                            (file.saturating_mul(u64::from(count)), Some((file, count)))
                        }
                        (true, _) => (0, None),
                        _ => (file, None),
                    }
                }
            };
            let magnet = build_magnet(&hash, &name);
            valid_magnet(&magnet).then(|| Torrent {
                name,
                magnet,
                size,
                source: source.into(),
                alternate_sources: vec![],
                detail_url: None,
                estimate,
                links: vec![],
                other_names: vec![],
            })
        })
        .collect()
}

/// Russian releases fill these add-ons; they are left out. Their names are
/// in Cyrillic or they come from Russian trackers, which the add-ons name.
fn russian(name: &str, title: &str) -> bool {
    let cyrillic = name.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let lower = title.to_lowercase();
    cyrillic
        || ["rutracker", "rutor", "nnmclub", "nnm-club", "kinozal"]
            .iter()
            .any(|tracker| lower.contains(tracker))
}

/// Whether the add-on marks a release only with languages other than Italian
/// and English. Releases in English usually carry no flag at all, and those
/// marked only "Multi" or "Dual Audio" may have either.
fn other_language(title: &str) -> bool {
    let details = title.lines().skip(1).collect::<Vec<_>>().join(" ");
    let flags = details.chars().collect::<Vec<_>>();
    // A flag is two regional indicator letters.
    let mut found = Vec::new();
    let mut index = 0;
    while index + 1 < flags.len() {
        let (a, b) = (flags[index], flags[index + 1]);
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&a) && ('\u{1F1E6}'..='\u{1F1FF}').contains(&b) {
            found.push([a, b]);
            index += 2;
        } else {
            index += 1;
        }
    }
    let italian = ['\u{1F1EE}', '\u{1F1F9}'];
    let english = ['\u{1F1EC}', '\u{1F1E7}'];
    !found.is_empty()
        && !found
            .iter()
            .any(|flag| *flag == italian || *flag == english)
}

/// A name without the symbol the add-on puts before it.
fn clean_name(line: &str) -> String {
    line.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '[' && c != '(')
        .trim()
        .to_owned()
}

/// The size written after 💾, the first one when two are given.
fn size_after_disk(line: &str) -> Option<u64> {
    let rest = &line[line.find("💾")? + "💾".len()..];
    let text = rest.split(['⚙', '/']).next()?.trim();
    Some(crate::sources::parse_size(text)).filter(|size| *size > 0)
}

static EPISODE_RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:(?:^|[^a-z])E|episod[ei]s?\s*|серии:?\s*|\s-\s)(\d{1,4})\s*[-–~]\s*E?(\d{1,4})\b",
    )
    .unwrap()
});
static SEASON_RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:\bS|seasons?\s*|stagion[ei]\s*|сезоны?:?\s*)(\d{1,2})\s*[-–~]\s*S?(\d{1,2})\b",
    )
    .unwrap()
});
static SEASON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\bS(\d{1,2})(?:[^0-9E]|$)|\bseason\s*(\d{1,2})\b|\bstagione\s*(\d{1,2})\b|сезон:?\s*(\d{1,2}))")
        .unwrap()
});
static COMPLETE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(complete|completa|integrale|all\s+seasons|tutte\s+le\s+stagioni)\b")
        .unwrap()
});

/// How many episodes a pack holds, judged from its name.
pub fn episodes_in(name: &str, target: &Target, season: Option<u32>) -> Option<u32> {
    if let Some(range) = EPISODE_RANGE.captures(name) {
        let (first, last) = (range[1].parse::<u32>().ok()?, range[2].parse::<u32>().ok()?);
        if last > first && last - first < 2000 {
            return Some(last - first + 1);
        }
    }
    let seasons = match target {
        Target::Series { seasons, .. } => seasons,
        Target::Anime { episodes, .. } => return *episodes,
        Target::Movie { .. } => return None,
    };
    let count = |from: u32, to: u32| {
        let total = seasons
            .iter()
            .filter(|(number, _)| (from..=to).contains(number))
            .map(|(_, episodes)| *episodes)
            .sum::<u32>();
        (total > 0).then_some(total)
    };
    // Every season the name mentions: a range, or a list such as S01-S02-S03.
    let mut numbers = Vec::new();
    for range in SEASON_RANGE.captures_iter(name) {
        numbers.extend([&range[1], &range[2]].map(|n| n.parse::<u32>().unwrap_or(0)));
    }
    for found in SEASON.captures_iter(name) {
        numbers.extend(
            (1..=4)
                .find_map(|group| found.get(group))
                .and_then(|m| m.as_str().parse::<u32>().ok()),
        );
    }
    numbers.retain(|number| *number > 0);
    if let (Some(first), Some(last)) = (numbers.iter().min(), numbers.iter().max()) {
        return count(*first, *last);
    }
    if COMPLETE.is_match(name) {
        return count(1, u32::MAX);
    }
    season.and_then(|season| count(season, season))
}
