//! English dubs of anime. MAL-Dubs lists every anime with a dub, by
//! MyAnimeList id; Anime Dub Status adds the dubs that are airing now, with
//! their episodes, and the ones with a start date.

use crate::catalog::Title;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const LIST: &str = "https://raw.githubusercontent.com/MAL-Dubs/MAL-Dubs/main/data/dubInfo.json";
const LIST_COPY: &str = "https://animedubstatus.com/data/dub-info.json";
const AIRING: &str = "https://animedubstatus.com/data/airing.json";

/// The English dub of one anime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dub {
    /// Coming out now, with the weekday of new episodes.
    Airing {
        episodes: Option<u64>,
        total: Option<u64>,
        /// The total only counts the episodes out in Japan so far, because
        /// the series has no known end.
        ongoing: bool,
        paused: bool,
        day: String,
    },
    /// Announced, with its first day such as "January 8, 2027" when known.
    Announced(Option<String>),
    Complete,
    /// Only some of the episodes are dubbed.
    Partial,
    /// There is a dub, but how much of it is out is not known.
    Confirmed,
    Missing,
}

impl Dub {
    /// Short text for under a cover.
    pub fn short(&self) -> String {
        match self {
            Self::Airing {
                episodes,
                total,
                paused,
                ..
            } => {
                let name = if *paused { "Dub paused" } else { "Dub" };
                match (episodes, total) {
                    (Some(episodes), Some(total)) => format!("{name} Ep {episodes} / {total}"),
                    (Some(episodes), None) => format!("{name} Ep {episodes}"),
                    _ if *paused => name.into(),
                    _ => "Dub airing".into(),
                }
            }
            Self::Announced(Some(date)) => format!("Dub from {}", short_date(date)),
            Self::Announced(None) => "Dub announced".into(),
            Self::Complete => "Dubbed".into(),
            Self::Partial => "Partly dubbed".into(),
            Self::Confirmed => "Dub confirmed".into(),
            Self::Missing => "No dub".into(),
        }
    }

    /// Full text for the page of the anime.
    pub fn long(&self) -> String {
        match self {
            Self::Airing {
                episodes,
                total,
                ongoing,
                paused,
                day,
            } => {
                let count = match (episodes, total) {
                    (Some(episodes), Some(total)) if *ongoing => {
                        format!("Episode {episodes} of {total} so far")
                    }
                    (Some(episodes), Some(total)) => format!("Episode {episodes} of {total}"),
                    (Some(episodes), None) => format!("Episode {episodes}"),
                    _ => "Airing".into(),
                };
                if *paused {
                    format!("{count} · paused")
                } else if day.is_empty() || (!ongoing && episodes.is_some() && episodes >= total) {
                    count
                } else {
                    format!("{count} · {day}s")
                }
            }
            Self::Announced(Some(date)) => format!("Starts on {date}"),
            Self::Announced(None) => "Announced".into(),
            Self::Complete => "Available".into(),
            Self::Partial => "Only some episodes".into(),
            Self::Confirmed => "Confirmed, episode count not known".into(),
            Self::Missing => "Not available".into(),
        }
    }

    /// How much of the dub is out, in percent, when that is known.
    pub fn percent(&self) -> Option<f64> {
        match self {
            Self::Airing {
                episodes: Some(episodes),
                total: Some(total),
                ..
            } if *total > 0 => Some((*episodes as f64 / *total as f64 * 100.0).min(100.0)),
            Self::Complete => Some(100.0),
            _ => None,
        }
    }
}

/// "January 8, 2027" as "Jan 8"; other texts stay as they are.
fn short_date(date: &str) -> String {
    let Some((day, _)) = date.split_once(',') else {
        return date.into();
    };
    match day.split_once(' ') {
        Some((month, day)) => format!("{} {day}", month.chars().take(3).collect::<String>()),
        None => day.into(),
    }
}

/// Everything known about English dubs. Either half may be missing when its
/// source did not answer.
#[derive(Clone, Debug, Default)]
pub struct Dubs {
    list: Option<List>,
    schedule: Option<Schedule>,
}

#[derive(Clone, Debug, Default)]
struct List {
    dubbed: HashSet<u64>,
    partial: HashSet<u64>,
}

#[derive(Clone, Debug, Default)]
struct Schedule {
    by_mal: HashMap<u64, Dub>,
    by_anilist: HashMap<String, Dub>,
    /// Announced dubs only have a title.
    announced: HashMap<String, Dub>,
}

/// Titles are compared without case and punctuation.
fn plain(title: &str) -> String {
    title
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn parse_list(value: &Value) -> Option<List> {
    let ids = |key: &str| -> Option<HashSet<u64>> {
        Some(
            value[key]
                .as_array()?
                .iter()
                .filter_map(Value::as_u64)
                .collect(),
        )
    };
    let list = List {
        dubbed: ids("dubbed")?,
        partial: ids("incomplete").unwrap_or_default(),
    };
    // An empty list would mark every anime as not dubbed.
    (!list.dubbed.is_empty()).then_some(list)
}

fn parse_schedule(value: &Value) -> Option<Schedule> {
    let mut schedule = Schedule::default();
    for (day, shows) in value["days"].as_object()? {
        for show in shows.as_array().into_iter().flatten() {
            let dub = Dub::Airing {
                episodes: show["dubbedEpisodes"].as_u64(),
                total: show["totalEpisodes"].as_u64().filter(|total| *total > 0),
                ongoing: false,
                paused: show["suspended"].as_bool().unwrap_or(false),
                day: day.clone(),
            };
            if let Some(id) = show["malId"].as_u64() {
                schedule.by_mal.insert(id, dub.clone());
            }
            if let Some(id) = show["media"]["anilistId"].as_u64() {
                schedule.by_anilist.insert(id.to_string(), dub);
            }
        }
    }
    for show in value["upcoming"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|season| season["items"].as_array().into_iter().flatten())
        .filter(|show| show["confirmed"].as_bool() == Some(true))
    {
        if let Some(title) = show["title"].as_str().map(plain).filter(|t| !t.is_empty()) {
            let date = show["date"].as_str().map(str::to_owned);
            schedule.announced.insert(title, Dub::Announced(date));
        }
    }
    Some(schedule)
}

impl Dubs {
    /// Read the answers of the two sources.
    pub fn parse(list: Option<&Value>, schedule: Option<&Value>) -> Self {
        Self {
            list: list.and_then(parse_list),
            schedule: schedule.and_then(parse_schedule),
        }
    }

    pub fn is_complete(&self) -> bool {
        self.list.is_some() && self.schedule.is_some()
    }

    /// Take over newer data; a source that did not answer keeps the old one.
    pub fn update(&mut self, newer: Self) {
        if newer.list.is_some() {
            self.list = newer.list;
        }
        if newer.schedule.is_some() {
            self.schedule = newer.schedule;
        }
    }

    /// The dub of an anime; `None` while it is not known.
    pub fn of(&self, title: &Title) -> Option<Dub> {
        if title.kind != "Anime" {
            return None;
        }
        if let Some(schedule) = &self.schedule {
            let found = schedule
                .by_anilist
                .get(&title.id)
                .or_else(|| schedule.by_mal.get(&title.mal_id?))
                .or_else(|| schedule.announced.get(&plain(&title.title)));
            if let Some(dub) = found {
                return Some(with_total(dub.clone(), title.aired));
            }
        }
        let (list, id) = (self.list.as_ref()?, title.mal_id?);
        Some(if list.partial.contains(&id) {
            Dub::Partial
        } else if !list.dubbed.contains(&id) {
            // Before an anime is out, nobody can tell.
            if title.release.as_deref() == Some("NOT_YET_RELEASED") {
                return None;
            }
            Dub::Missing
        } else {
            // The list also has dubs that are only announced.
            match title.release.as_deref() {
                Some("FINISHED") => Dub::Complete,
                Some("NOT_YET_RELEASED") => Dub::Announced(None),
                _ => Dub::Confirmed,
            }
        })
    }
}

/// Compare a dub without a known total with the episodes out in Japan. Fewer
/// of them than dubbed ones means that the two are counted differently.
fn with_total(mut dub: Dub, aired: Option<u64>) -> Dub {
    if let Dub::Airing {
        episodes: Some(episodes),
        total: total @ None,
        ongoing,
        ..
    } = &mut dub
        && let Some(aired) = aired.filter(|aired| aired >= episodes)
    {
        *total = Some(aired);
        *ongoing = true;
    }
    dub
}

/// Load what both sources know now.
pub fn load() -> Dubs {
    let Ok(client) = crate::catalog::http() else {
        return Dubs::default();
    };
    let get = |url: &str| {
        client
            .get(url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .and_then(reqwest::blocking::Response::json::<Value>)
            .ok()
    };
    Dubs::parse(
        get(LIST).or_else(|| get(LIST_COPY)).as_ref(),
        get(AIRING).as_ref(),
    )
}

/// Kenny_Stryker's list of dubs on MyAnimeList. Finished dubs are added at
/// the end of the list of the year.
const FINISHED: &str = "https://myanimelist.net/forum/?topicid=1692966";

/// MyAnimeList ids of the finished dubs in the post, the latest first. The
/// current year comes before the past ones and starts empty in January.
pub fn parse_finished(page: &str) -> Vec<u64> {
    let mut seen = HashSet::new();
    page.split("<b>Finished SimulDubbed Anime")
        .skip(1)
        .flat_map(|section| {
            // Comments follow the last list.
            let list = section.split("</ul>").next().unwrap_or_default();
            let mut ids = list
                .split("<li>")
                .skip(1)
                .filter_map(|item| {
                    let (_, link) = item.split_once("myanimelist.net/anime/")?;
                    let end = link.find(|c: char| !c.is_ascii_digit())?;
                    link[..end].parse::<u64>().ok()
                })
                .collect::<Vec<_>>();
            ids.reverse();
            ids
        })
        .filter(|id| seen.insert(*id))
        .collect()
}

/// Finished dubs, the latest first. The list is kept for a while, because
/// its parts are asked for one after the other.
pub fn finished() -> Result<Vec<u64>, String> {
    static KEPT: std::sync::Mutex<Option<(std::time::Instant, Vec<u64>)>> =
        std::sync::Mutex::new(None);
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((since, ids)) = &*kept
        && since.elapsed() < std::time::Duration::from_secs(30 * 60)
    {
        return Ok(ids.clone());
    }
    let ids = crate::catalog::http()?
        .get(FINISHED)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::text)
        .map(|page| parse_finished(&page))
        .unwrap_or_default();
    if ids.is_empty() {
        return Err("The list of finished dubs is unavailable".into());
    }
    *kept = Some((std::time::Instant::now(), ids.clone()));
    Ok(ids)
}
