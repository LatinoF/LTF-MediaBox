//! SeaDex (releases.moe): a hand-picked index of the best anime releases,
//! looked up by AniList id.

use serde_json::Value;

/// One release that SeaDex lists for an anime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Info hash in lowercase hex; missing for private trackers, which hide it.
    pub hash: Option<String>,
    /// The best release; otherwise an alternative.
    pub best: bool,
    pub group: String,
    pub tracker: String,
    pub dual_audio: bool,
}

/// What SeaDex says about one anime.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub anilist_id: u64,
    pub notes: String,
    pub releases: Vec<Release>,
}

/// How SeaDex rates a torrent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Best,
    Alternative,
}

impl Entry {
    /// The release of a torrent found by a search, by its info hash; the
    /// best one when SeaDex lists it more than once.
    pub fn release(&self, hash: &str) -> Option<&Release> {
        let mut found = self
            .releases
            .iter()
            .filter(|release| release.hash.as_deref() == Some(hash));
        let first = found.next()?;
        Some(if first.best {
            first
        } else {
            found.find(|release| release.best).unwrap_or(first)
        })
    }

    /// How SeaDex rates a torrent found by a search, by its info hash.
    pub fn mark(&self, hash: &str) -> Option<Mark> {
        self.release(hash).map(|release| {
            if release.best {
                Mark::Best
            } else {
                Mark::Alternative
            }
        })
    }

    /// Page of the anime on SeaDex.
    pub fn page(&self) -> String {
        format!("https://releases.moe/{}/", self.anilist_id)
    }
}

/// Read the answer of the SeaDex entries API for one anime.
pub fn parse(value: &Value) -> Option<Entry> {
    let item = value["items"].as_array()?.first()?;
    let text = |key: &str| item[key].as_str().unwrap_or_default().trim().to_owned();
    let releases = item["expand"]["trs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|torrent| {
            let hash = torrent["infoHash"]
                .as_str()
                .map(str::to_ascii_lowercase)
                .filter(|hash| hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit()));
            Release {
                hash,
                best: torrent["isBest"].as_bool().unwrap_or(false),
                group: torrent["releaseGroup"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                tracker: torrent["tracker"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                dual_audio: torrent["dualAudio"].as_bool().unwrap_or(false),
            }
        })
        .collect();
    Some(Entry {
        anilist_id: item["alID"].as_u64()?,
        notes: text("notes"),
        releases,
    })
}

/// Ask SeaDex about an anime by its AniList id. `Ok(None)` when SeaDex has
/// no entry for it.
pub fn lookup(anilist_id: &str) -> Result<Option<Entry>, String> {
    let id = anilist_id
        .parse::<u64>()
        .map_err(|_| "Not an AniList id".to_owned())?;
    crate::catalog::http()?
        .get("https://releases.moe/api/collections/entries/records")
        .query(&[
            ("perPage", "1".to_owned()),
            ("expand", "trs".to_owned()),
            ("filter", format!("alID={id}")),
        ])
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .and_then(reqwest::blocking::Response::json::<Value>)
        .map(|value| parse(&value))
        .map_err(|_| "SeaDex is unavailable".to_owned())
}
