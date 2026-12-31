use crate::catalog::{Title, http, parse_anime};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub fn library_query_for_username(username: &str) -> Result<Value, String> {
    let username = username.trim();
    if username.is_empty() {
        return Err("Enter an AniList username".into());
    }
    Ok(
        json!({"query":"query($userName:String,$chunk:Int){MediaListCollection(userName:$userName,type:ANIME,chunk:$chunk,perChunk:500){hasNextChunk lists{entries{status media{id idMal status episodes nextAiringEpisode{episode} title{english romaji} coverImage{large} description(asHtml:false) startDate{year} genres}}}}}","variables":{"userName":username,"chunk":1}}),
    )
}

pub fn public_library(username: &str) -> Result<Vec<Title>, String> {
    load_chunks(library_query_for_username(username)?, None)
}

/// Every status an anime in the library can have.
pub const STATUSES: [&str; 6] = [
    "CURRENT",
    "PLANNING",
    "PAUSED",
    "REPEATING",
    "COMPLETED",
    "DROPPED",
];

/// Request that changes the status of one anime. The watched episodes are only
/// changed when their number is given.
pub fn status_request(id: u64, status: &str, episodes: Option<u64>) -> Result<Value, String> {
    if !STATUSES.contains(&status) {
        return Err("Unknown AniList status".into());
    }
    let mut variables = json!({"mediaId": id, "status": status});
    if let Some(episodes) = episodes {
        variables["progress"] = json!(episodes);
    }
    Ok(
        json!({"query":"mutation($mediaId:Int,$status:MediaListStatus,$progress:Int){SaveMediaListEntry(mediaId:$mediaId,status:$status,progress:$progress){id status}}","variables":variables}),
    )
}

/// Send a request of the connected account. `failure` describes an error that
/// AniList reports in its answer.
fn send(
    client: &reqwest::blocking::Client,
    token: &str,
    body: &Value,
    failure: &str,
) -> Result<Value, String> {
    let response = client
        .post("https://graphql.anilist.co")
        .bearer_auth(token)
        .json(body)
        .send()
        .map_err(|_| "Could not reach AniList")?;
    match response.status().as_u16() {
        401 | 403 => {
            return Err("AniList refused the change; connect your account again".into());
        }
        429 => return Err("AniList rate limit reached; try again later".into()),
        _ => {}
    }
    let value: Value = response.json().map_err(|_| "Invalid AniList response")?;
    if value.get("errors").is_some() {
        let message = value
            .pointer("/errors/0/message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        return Err(if message.to_lowercase().contains("token") {
            "AniList refused the change; connect your account again".into()
        } else {
            failure.into()
        });
    }
    Ok(value)
}

/// Remove an anime from the library of the connected account, with its
/// progress and score. An anime that is not there counts as removed.
pub fn remove(token: &str, id: &str) -> Result<(), String> {
    let id = id.parse::<u64>().map_err(|_| "Invalid AniList entry")?;
    let client = http()?;
    let failure = "AniList could not remove the anime";
    let entry = send(
        &client,
        token,
        &json!({"query":"query($id:Int){Media(id:$id){mediaListEntry{id}}}","variables":{"id":id}}),
        failure,
    )?;
    let Some(entry) = entry
        .pointer("/data/Media/mediaListEntry/id")
        .and_then(Value::as_u64)
    else {
        return Ok(());
    };
    let value = send(
        &client,
        token,
        &json!({"query":"mutation($id:Int){DeleteMediaListEntry(id:$id){deleted}}","variables":{"id":entry}}),
        failure,
    )?;
    if value.pointer("/data/DeleteMediaListEntry/deleted") == Some(&Value::Bool(true)) {
        Ok(())
    } else {
        Err(failure.into())
    }
}

/// Change the status of an anime in the library of the connected account. A
/// completed one also gets all its episodes marked as watched, as on AniList.
pub fn set_status(token: &str, id: &str, status: &str) -> Result<(), String> {
    let id = id.parse::<u64>().map_err(|_| "Invalid AniList entry")?;
    let client = http()?;
    let send = |body: &Value| send(&client, token, body, "AniList could not change the status");
    let episodes = if status == "COMPLETED" {
        send(&json!({"query":"query($id:Int){Media(id:$id){episodes}}","variables":{"id":id}}))?
            .pointer("/data/Media/episodes")
            .and_then(Value::as_u64)
    } else {
        None
    };
    let value = send(&status_request(id, status, episodes)?)?;
    if value
        .pointer("/data/SaveMediaListEntry/status")
        .and_then(Value::as_str)
        == Some(status)
    {
        Ok(())
    } else {
        Err("AniList could not change the status".into())
    }
}

pub fn parse_library(value: &Value) -> Result<Vec<Title>, String> {
    let lists = value
        .pointer("/data/MediaListCollection/lists")
        .and_then(Value::as_array)
        .ok_or("Invalid AniList library response")?;
    let mut titles = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for list in lists {
        for entry in list["entries"].as_array().into_iter().flatten() {
            if !matches!(
                entry["status"].as_str(),
                Some(status) if STATUSES.contains(&status)
            ) {
                continue;
            }
            let wrapper = json!({"data":{"Page":{"media":[entry["media"].clone()]}}});
            for mut title in parse_anime(&wrapper)? {
                if seen.insert(title.id.clone()) {
                    title.list_status = entry["status"].as_str().map(str::to_owned);
                    titles.push(title);
                }
            }
        }
    }
    Ok(titles)
}

/// Other names of an anime: the romaji title and the Latin-script synonyms,
/// which release groups often use instead of the English title. AniList
/// refuses requests when it gets many, so Kitsu answers in its place, and
/// the names are kept for the rest of the session.
pub fn other_titles(id: &str) -> Vec<String> {
    static KNOWN: LazyLock<Mutex<HashMap<u64, Vec<String>>>> = LazyLock::new(Default::default);
    let Ok(id) = id.parse::<u64>() else {
        return Vec::new();
    };
    if let Some(names) = KNOWN.lock().ok().and_then(|known| known.get(&id).cloned()) {
        return names;
    }
    let mut names = anilist_titles(id);
    if names.is_empty() {
        names = crate::stremio::kitsu_entry(id).map_or_else(Vec::new, |entry| entry.names);
    }
    if names.is_empty() {
        std::thread::sleep(std::time::Duration::from_secs(2));
        names = anilist_titles(id);
    }
    if !names.is_empty()
        && let Ok(mut known) = KNOWN.lock()
    {
        known.insert(id, names.clone());
    }
    names
}

fn anilist_titles(id: u64) -> Vec<String> {
    let body = json!({"query":"query($id:Int){Media(id:$id,type:ANIME){title{romaji english} synonyms}}","variables":{"id":id}});
    let Ok(value) = http().and_then(|client| {
        client
            .post("https://graphql.anilist.co")
            .json(&body)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(reqwest::blocking::Response::json::<Value>)
            .map_err(|_| "AniList is unavailable".to_owned())
    }) else {
        return Vec::new();
    };
    let media = &value["data"]["Media"];
    [&media["title"]["romaji"], &media["title"]["english"]]
        .into_iter()
        .chain(media["synonyms"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .filter(|name| name.is_ascii() && !name.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn library(token: &str) -> Result<Vec<Title>, String> {
    if token.trim().is_empty() {
        return Err("Set your AniList access token in Settings".into());
    }
    let client = http()?;
    let viewer: Value = client
        .post("https://graphql.anilist.co")
        .bearer_auth(token)
        .json(&json!({"query":"query{Viewer{id}}"}))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "AniList authentication failed")?
        .json()
        .map_err(|_| "Invalid AniList response")?;
    let id = viewer
        .pointer("/data/Viewer/id")
        .and_then(Value::as_u64)
        .ok_or("Invalid AniList account response")?;
    let body = json!({"query":"query($userId:Int,$chunk:Int){MediaListCollection(userId:$userId,type:ANIME,chunk:$chunk,perChunk:500){hasNextChunk lists{entries{status media{id idMal status episodes nextAiringEpisode{episode} title{english romaji} coverImage{large} description(asHtml:false) startDate{year} genres}}}}}","variables":{"userId":id,"chunk":1}});
    load_chunks(body, Some(token))
}

fn load_chunks(mut body: Value, token: Option<&str>) -> Result<Vec<Title>, String> {
    let client = http()?;
    let mut titles = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for chunk in 1..=100 {
        body["variables"]["chunk"] = json!(chunk);
        let mut request = client.post("https://graphql.anilist.co").json(&body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let value: Value = request
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Could not load AniList library")?
            .json()
            .map_err(|_| "Invalid AniList response")?;
        if value.get("errors").is_some() {
            return Err("AniList profile is unavailable or private".into());
        }
        for title in parse_library(&value)? {
            if seen.insert(title.id.clone()) {
                titles.push(title);
            }
        }
        match value
            .pointer("/data/MediaListCollection/hasNextChunk")
            .and_then(Value::as_bool)
        {
            Some(false) => return Ok(titles),
            Some(true) => {}
            None => return Err("Invalid AniList pagination response".into()),
        }
    }
    Err("AniList library exceeds the supported number of pages".into())
}

/// Check the token or, without one, that the public profile exists.
pub fn check_account(token: &str, username: &str) -> Result<String, String> {
    let (token, username) = (token.trim(), username.trim());
    let client = http()?.post("https://graphql.anilist.co");
    let request = if !token.is_empty() {
        client
            .bearer_auth(token)
            .json(&json!({"query":"query{Viewer{name}}"}))
    } else if !username.is_empty() {
        client.json(&json!({"query":"query($name:String){User(name:$name){name}}","variables":{"name":username}}))
    } else {
        return Err("Enter a username or a token first".into());
    };
    let response = request.send().map_err(|_| "Could not reach AniList")?;
    let status = response.status().as_u16();
    if status == 429 || status >= 500 {
        return Err("AniList is unavailable; try again later".into());
    }
    let value: Value = response.json().map_err(|_| "Invalid AniList response")?;
    let account = value
        .pointer(if token.is_empty() {
            "/data/User"
        } else {
            "/data/Viewer"
        })
        .filter(|account| account.is_object());
    match account {
        Some(_) if token.is_empty() => Ok("Public profile found".into()),
        Some(account) => Ok(account["name"]
            .as_str()
            .map_or_else(|| "Connected".into(), |name| format!("Connected as {name}"))),
        None if token.is_empty() => Err("No public profile with this username".into()),
        None => Err("The token is invalid or expired".into()),
    }
}
