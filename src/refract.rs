//! Refract, a tracker for series and movies. Anime stay with AniList.

use crate::catalog::Title;
use serde_json::{Value, json};
use std::collections::HashMap;

const API: &str = "https://getrefract.app/v1";

/// Statuses in the order of the AniList lists: watching, planned, paused, the
/// fourth one, completed, dropped.
pub const STATUSES: [&str; 6] = [
    "in_progress",
    "planned",
    "on_hold",
    "up_to_date",
    "completed",
    "dropped",
];
/// A movie is only on the watchlist or watched.
pub const MOVIE_STATUSES: [&str; 2] = ["planned", "completed"];

/// Statuses that can be chosen for a title of this kind.
pub fn statuses(kind: &str) -> &'static [&'static str] {
    if kind == "Movie" {
        &MOVIE_STATUSES
    } else {
        &STATUSES
    }
}

/// Page that lists titles of this kind.
pub fn page(kind: &str) -> &'static str {
    if kind == "Movie" { "Movies" } else { "Shows" }
}

/// Kind of the titles on a page, see `page`.
pub fn kind(page: &str) -> &'static str {
    if page == "Movies" { "Movie" } else { "Series" }
}

/// Identifies a title across catalogs: kind and TheMovieDB id.
pub fn key(kind: &str, id: &str) -> String {
    format!("{kind}/{id}")
}

/// A title of the library and Refract's own id for it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub title: Title,
    pub refract_id: String,
}

fn request(
    method: reqwest::Method,
    key: &str,
    path: &str,
) -> Result<reqwest::blocking::RequestBuilder, String> {
    if key.trim().is_empty() {
        return Err("Set your Refract API key in Settings".into());
    }
    Ok(crate::catalog::http()?
        .request(method, format!("{API}{path}"))
        .bearer_auth(key.trim()))
}

/// Only known codes are shown, never the text sent by the server.
fn explain(code: &str, status: u16) -> String {
    match code {
        "INVALID_TOKEN" => "The Refract API key is invalid, expired, or revoked",
        "INSUFFICIENT_SCOPE" => {
            "The Refract API key lacks a permission; create one with library access"
        }
        "RATE_LIMITED" => "Refract rate limit reached; try again in a minute",
        "NOT_FOUND" => "Refract does not know this title",
        _ if status >= 500 => "Refract is unavailable; try again later",
        _ => "Refract rejected the request",
    }
    .into()
}

fn read(request: reqwest::blocking::RequestBuilder) -> Result<Value, String> {
    let response = request.send().map_err(|_| "Could not reach Refract")?;
    let status = response.status().as_u16();
    let value: Value = response.json().unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        Ok(value)
    } else {
        Err(explain(value["code"].as_str().unwrap_or_default(), status))
    }
}

/// Library entry as a title of the app. Anime are left to AniList.
pub fn parse_entry(item: &Value) -> Option<Entry> {
    if item["is_anime"].as_bool() == Some(true) {
        return None;
    }
    let kind = match item["type"].as_str()? {
        "show" => "Series",
        "movie" => "Movie",
        _ => return None,
    };
    Some(Entry {
        title: Title {
            id: item["ids"]["tmdb"].as_u64()?.to_string(),
            title: item["title"]
                .as_str()
                .or_else(|| item["original_title"].as_str())?
                .to_owned(),
            kind: kind.into(),
            poster: None,
            description: None,
            year: item["year"].as_u64(),
            list_status: item["status"].as_str().map(str::to_owned),
            genres: Vec::new(),
            mal_id: None,
            release: None,
            aired: None,
        },
        refract_id: item["ids"]["refract"].as_str()?.to_owned(),
    })
}

/// The whole library of series and movies, most recently changed first.
pub fn library(key: &str) -> Result<Vec<Entry>, String> {
    let mut items = Vec::new();
    let mut cursor = None::<String>;
    loop {
        let mut query = vec![("limit", "200".to_owned()), ("anime", "false".to_owned())];
        query.extend(cursor.map(|cursor| ("cursor", cursor)));
        let page = read(request(reqwest::Method::GET, key, "/library")?.query(&query))?;
        items.extend(page["data"].as_array().into_iter().flatten().cloned());
        cursor = page["next_cursor"]
            .as_str()
            .filter(|_| page["has_more"].as_bool() == Some(true))
            .map(str::to_owned);
        if cursor.is_none() {
            break;
        }
        if items.len() > 100_000 {
            return Err("The Refract library is too large".into());
        }
    }
    items.sort_by(|a, b| {
        b["updated_at"]
            .as_str()
            .unwrap_or_default()
            .cmp(a["updated_at"].as_str().unwrap_or_default())
    });
    Ok(items.iter().filter_map(parse_entry).collect())
}

/// Refract's id of a title from TheMovieDB.
pub fn find(key: &str, kind: &str, tmdb_id: &str) -> Result<String, String> {
    let kind = if kind == "Movie" { "movie" } else { "show" };
    let value = read(
        request(
            reqwest::Method::GET,
            key,
            &format!("/search/tmdb/{tmdb_id}"),
        )?
        .query(&[("type", kind)]),
    )?;
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| item["type"].as_str() == Some(kind))
        .and_then(|item| item["ids"]["refract"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| "Refract does not know this title".into())
}

/// Move a title to a status, adding it to the library if needed. Returns the
/// id Refract uses for it.
pub fn set_status(
    key: &str,
    refract_id: Option<&str>,
    kind: &str,
    tmdb_id: &str,
    status: &str,
) -> Result<String, String> {
    if !STATUSES.contains(&status) {
        return Err("Unknown status".into());
    }
    let id = refract_id_of(key, refract_id, kind, tmdb_id)?;
    read(
        request(reqwest::Method::PUT, key, &format!("/library/{id}"))?
            .json(&json!({ "status": status })),
    )?;
    Ok(id)
}

fn refract_id_of(
    key: &str,
    refract_id: Option<&str>,
    kind: &str,
    tmdb_id: &str,
) -> Result<String, String> {
    let id = match refract_id {
        Some(id) => id.to_owned(),
        None => find(key, kind, tmdb_id)?,
    };
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Refract returned an invalid id".into());
    }
    Ok(id)
}

/// Remove a title from the library, with everything recorded about it: watched
/// episodes, rating, and review.
pub fn remove(
    key: &str,
    refract_id: Option<&str>,
    kind: &str,
    tmdb_id: &str,
) -> Result<(), String> {
    let id = refract_id_of(key, refract_id, kind, tmdb_id)?;
    read(request(reqwest::Method::DELETE, key, &format!("/library/{id}"))?)
        .map(|_| ())
        .map_err(|error| {
            // Removing also needs the history and ratings permissions.
            if error == explain("INSUFFICIENT_SCOPE", 403) {
                "The Refract API key cannot remove titles; create one that may also change history and ratings".into()
            } else {
                error
            }
        })
}

/// Check a key.
pub fn check_account(key: &str) -> Result<String, String> {
    if key.trim().is_empty() {
        return Err("Enter an API key first".into());
    }
    let me = read(request(reqwest::Method::GET, key, "/me")?)?;
    // The library is what the app needs; a key without it is of no use.
    read(request(reqwest::Method::GET, key, "/library")?.query(&[("limit", "1")]))?;
    Ok(me["display_name"]
        .as_str()
        .or_else(|| me["username"].as_str())
        .map_or_else(|| "Connected".into(), |name| format!("Connected as {name}")))
}

/// Poster and description of titles, which Refract does not provide. They come
/// from TheMovieDB and are kept between runs.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Details {
    pub poster: Option<String>,
    pub description: Option<String>,
}

pub fn details_path() -> Result<std::path::PathBuf, String> {
    directories::ProjectDirs::from("", "LTF", "LTF MediaBox")
        .map(|folders| folders.cache_dir().join("refract_details.json"))
        .ok_or_else(|| "Cannot locate the cache folder".into())
}

pub fn load_details() -> HashMap<String, Details> {
    let mut details: HashMap<String, Details> = details_path()
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    // Saved by earlier versions in a larger size.
    for found in details.values_mut() {
        if let Some(poster) = &mut found.poster {
            *poster = poster.replace("/t/p/w500/", crate::catalog::POSTER_SIZE);
        }
    }
    details
}

pub fn save_details(details: &HashMap<String, Details>) -> Result<(), String> {
    let path = details_path()?;
    std::fs::create_dir_all(path.parent().ok_or("Invalid cache path")?)
        .map_err(|_| "Cannot create the cache folder")?;
    let data = serde_json::to_vec(details).map_err(|_| "Cannot save the posters")?;
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite)
        .write(|file| std::io::Write::write_all(file, &data))
        .map_err(|_| "Cannot save the posters".into())
}

/// Look up several titles at the same time. A failed one is left out, so it is
/// tried again later.
pub fn fetch_details(tmdb_key: &str, titles: &[(String, String)]) -> Vec<(String, Details)> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..16.min(titles.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((kind, id)) = titles.get(index) else {
                        break;
                    };
                    if let Ok(details) = crate::catalog::details(tmdb_key, kind, id) {
                        found.lock().unwrap().push((key(kind, id), details));
                    }
                }
            });
        }
    });
    found.into_inner().unwrap()
}
