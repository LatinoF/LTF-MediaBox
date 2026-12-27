use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Title {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub poster: Option<String>,
    pub description: Option<String>,
    pub year: Option<u64>,
    #[serde(default)]
    pub list_status: Option<String>,
    /// Genre names as listed in `discover::GENRES`.
    #[serde(default)]
    pub genres: Vec<String>,
    /// MyAnimeList id of an anime.
    #[serde(default)]
    pub mal_id: Option<u64>,
    /// Whether an anime is out, as AniList says it: "FINISHED", "RELEASING",
    /// "NOT_YET_RELEASED" and so on.
    #[serde(default)]
    pub release: Option<String>,
    /// Episodes of an anime that are out in Japan, when known.
    #[serde(default)]
    pub aired: Option<u64>,
}

fn s(value: &Value) -> Option<String> {
    value.as_str().filter(|x| !x.is_empty()).map(str::to_owned)
}

pub fn parse_anime(input: &Value) -> Result<Vec<Title>, String> {
    let media = input
        .pointer("/data/Page/media")
        .and_then(Value::as_array)
        .ok_or("AniList returned an invalid response")?;
    Ok(media
        .iter()
        .filter_map(|item| {
            Some(Title {
                id: item["id"].as_u64()?.to_string(),
                title: s(&item["title"]["english"]).or_else(|| s(&item["title"]["romaji"]))?,
                kind: "Anime".into(),
                poster: s(&item["coverImage"]["large"]),
                description: s(&item["description"]),
                year: item["startDate"]["year"].as_u64(),
                list_status: None,
                genres: item["genres"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|genre| genre.as_str().map(str::to_owned))
                    .collect(),
                mal_id: item["idMal"].as_u64(),
                release: s(&item["status"]),
                aired: match item["nextAiringEpisode"]["episode"].as_u64() {
                    Some(next) => next.checked_sub(1),
                    None if item["status"] == "FINISHED" => item["episodes"].as_u64(),
                    None => None,
                },
            })
        })
        .collect())
}

pub fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("LTF MediaBox/1.0")
        .build()
        .map_err(|_| "Could not initialize HTTP client".into())
}

pub fn search(query: &str, kind: &str, key: &str) -> Result<Vec<Title>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    if kind == "Game" {
        return crate::discover::search_games(query);
    }
    let client = http()?;
    if kind == "Anime" {
        let body = json!({"query":"query($search:String){Page(perPage:30){media(search:$search,type:ANIME,sort:SEARCH_MATCH){id idMal status episodes nextAiringEpisode{episode} title{english romaji} coverImage{large} description(asHtml:false) startDate{year} genres}}}","variables":{"search":query}});
        let response = client
            .post("https://graphql.anilist.co")
            .json(&body)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "AniList is unavailable")?
            .json()
            .map_err(|_| "Invalid AniList response")?;
        return parse_anime(&response);
    }
    if key.trim().is_empty() {
        return Err("Set your TMDb API key in Settings".into());
    }
    let category = if kind == "Series" { "tv" } else { "movie" };
    let response: Value = client
        .get(format!("https://api.themoviedb.org/3/search/{category}"))
        .query(&[("api_key", key), ("query", query)])
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "TMDb is unavailable or the key is invalid")?
        .json()
        .map_err(|_| "Invalid TMDb response")?;
    crate::discover::parse_tmdb_titles(&response, kind)
}

/// IMDb identifier of a TMDb series, when TMDb knows it.
pub fn series_imdb_id(tmdb_id: &str, key: &str) -> Option<String> {
    if key.trim().is_empty() || !tmdb_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: Value = http()
        .ok()?
        .get(format!(
            "https://api.themoviedb.org/3/tv/{tmdb_id}/external_ids"
        ))
        .query(&[("api_key", key)])
        .send()
        .and_then(|response| response.error_for_status())
        .ok()?
        .json()
        .ok()?;
    s(&value["imdb_id"]).filter(|id| {
        id.strip_prefix("tt")
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Convert a catalog description containing simple HTML to plain text.
pub fn plain_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let tag = &rest[start + 1..];
        let markup = tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match tag.find('>').filter(|_| markup) {
            Some(end) => {
                let name = tag[..end].trim_start_matches('/').to_ascii_lowercase();
                if name.starts_with("br") || name == "p" {
                    text.push('\n');
                }
                rest = &tag[end + 1..];
            }
            None => {
                text.push('<');
                rest = tag;
            }
        }
    }
    text.push_str(rest);
    let text = text
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&mdash;", "—")
        .replace("&amp;", "&");
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_owned()
}

/// Check a TMDb API key.
pub fn check_tmdb(key: &str) -> Result<String, String> {
    if key.trim().is_empty() {
        return Err("Enter an API key first".into());
    }
    let response = http()?
        .get("https://api.themoviedb.org/3/configuration")
        .query(&[("api_key", key.trim())])
        .send()
        .map_err(|_| "Could not reach TheMovieDB")?;
    match response.status().as_u16() {
        200..=299 => Ok("Connected".into()),
        401 | 403 => Err("The API key is invalid".into()),
        _ => Err("TheMovieDB is unavailable".into()),
    }
}

/// Size of TheMovieDB posters. Covers are at most about 300 pixels wide.
pub const POSTER_SIZE: &str = "/t/p/w342/";

/// Poster and description of a series or movie. A title TheMovieDB does not
/// know has neither.
pub fn details(key: &str, kind: &str, id: &str) -> Result<crate::refract::Details, String> {
    if key.trim().is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("Enter a TheMovieDB API key".into());
    }
    let media = if kind == "Movie" { "movie" } else { "tv" };
    let response = http()?
        .get(format!("https://api.themoviedb.org/3/{media}/{id}"))
        .query(&[("api_key", key.trim())])
        .send()
        .map_err(|_| "Could not reach TheMovieDB")?;
    if response.status().as_u16() == 404 {
        return Ok(Default::default());
    }
    if !response.status().is_success() {
        return Err("TheMovieDB is unavailable".into());
    }
    let value: Value = response.json().map_err(|_| "Invalid TheMovieDB response")?;
    Ok(crate::refract::Details {
        poster: s(&value["poster_path"]).map(|path| {
            format!(
                "https://image.tmdb.org{POSTER_SIZE}{}",
                path.trim_start_matches('/')
            )
        }),
        description: s(&value["overview"]),
    })
}
