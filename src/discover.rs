use crate::catalog::{self, Title};
use serde_json::{Value, json};

#[derive(Default)]
pub struct SearchGeneration(u64);
impl SearchGeneration {
    pub fn advance(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(1);
        self.0
    }
    pub fn is_current(&self, generation: u64) -> bool {
        self.0 == generation
    }
}

#[derive(Clone, Debug)]
pub struct CatalogBatch {
    pub titles: Vec<Title>,
    pub errors: Vec<String>,
    pub completed: usize,
}

/// Search all catalogs concurrently and publish each completed batch.
pub fn search_with<F>(
    query: &str,
    key: &str,
    fetch: F,
    mut on_progress: impl FnMut(CatalogBatch),
) -> CatalogBatch
where
    F: Fn(&str, &str, &str) -> Result<Vec<Title>, String> + Sync,
{
    std::thread::scope(|scope| {
        let (sender, receiver) = std::sync::mpsc::channel();
        for (kind, _) in KINDS {
            let sender = sender.clone();
            let fetch = &fetch;
            scope.spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    fetch(query, kind, key)
                }))
                .unwrap_or_else(|_| Err("Catalog search failed".into()));
                let _ = sender.send((kind, result));
            });
        }
        drop(sender);
        let mut batch = CatalogBatch {
            titles: Vec::new(),
            errors: Vec::new(),
            completed: 0,
        };
        for (kind, result) in receiver {
            batch.completed += 1;
            match result {
                Ok(titles) => batch.titles.extend(titles),
                Err(error) => batch.errors.push(format!("{kind}: {error}")),
            }
            on_progress(batch.clone());
        }
        batch
    })
}

pub fn search_with_progress(
    query: &str,
    key: &str,
    on_progress: impl FnMut(CatalogBatch),
) -> CatalogBatch {
    search_with(query, key, catalog::search, on_progress)
}

pub fn parse_tmdb_titles(value: &Value, kind: &str) -> Result<Vec<Title>, String> {
    let items = value["results"].as_array().ok_or("Invalid TMDb response")?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let name = if kind == "Series" { "name" } else { "title" };
            let date = if kind == "Series" {
                "first_air_date"
            } else {
                "release_date"
            };
            Some(Title {
                id: item["id"].as_u64()?.to_string(),
                title: item[name].as_str()?.to_owned(),
                kind: kind.into(),
                list_status: None,
                genres: genre_names(kind, &item["genre_ids"]),
                mal_id: None,
                release: None,
                aired: None,
                poster: item["poster_path"].as_str().map(|s| {
                    format!(
                        "https://image.tmdb.org{}{}",
                        crate::catalog::POSTER_SIZE,
                        s.trim_start_matches('/')
                    )
                }),
                description: item["overview"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                year: item[date]
                    .as_str()
                    .and_then(|s| s.get(..4))
                    .and_then(|s| s.parse().ok()),
            })
        })
        .collect())
}

/// Catalog kind and its display name.
pub const KINDS: [(&str, &str); 4] = [
    ("Anime", "Anime"),
    ("Series", "Series"),
    ("Movie", "Movies"),
    ("Game", "Games"),
];

/// Anime whose English dub was finished lately, a list of its own.
pub const DUBBED: &str = "Dubbed";

pub struct Genre {
    pub name: &'static str,
    /// Whether AniList has a genre with this name.
    anilist: bool,
    /// TMDb identifiers and Steam tag, or 0 where no such genre exists.
    movie: u64,
    series: u64,
    game: u64,
}

const fn genre(name: &'static str, anilist: bool, movie: u64, series: u64, game: u64) -> Genre {
    Genre {
        name,
        anilist,
        movie,
        series,
        game,
    }
}

pub const GENRES: [Genre; 21] = [
    genre("Action", true, 28, 10759, 19),
    genre("Adventure", true, 12, 10759, 21),
    genre("Animation", false, 16, 16, 0),
    genre("Comedy", true, 35, 35, 1719),
    genre("Crime", false, 80, 80, 6378),
    genre("Documentary", false, 99, 99, 0),
    genre("Drama", true, 18, 18, 5984),
    genre("Family", false, 10751, 10751, 5350),
    genre("Fantasy", true, 14, 10765, 1684),
    genre("History", false, 36, 0, 3987),
    genre("Horror", true, 27, 0, 1667),
    genre("Mecha", true, 0, 0, 4821),
    genre("Music", true, 10402, 0, 1621),
    genre("Mystery", true, 9648, 9648, 5716),
    genre("Romance", true, 10749, 0, 4947),
    genre("Sci-Fi", true, 878, 10765, 3942),
    genre("Slice of Life", true, 0, 0, 0),
    genre("Sports", true, 0, 0, 701),
    genre("Supernatural", true, 0, 0, 10808),
    genre("Thriller", true, 53, 0, 4064),
    genre("War", false, 10752, 10768, 1678),
];

impl Genre {
    /// Identifier in the catalog of this kind, for the kinds that use one.
    fn number(&self, kind: &str) -> u64 {
        match kind {
            "Series" => self.series,
            "Game" => self.game,
            _ => self.movie,
        }
    }
}

fn genre_names(kind: &str, ids: &Value) -> Vec<String> {
    let ids = ids
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect::<Vec<_>>();
    GENRES
        .iter()
        .filter(|genre| genre.number(kind) != 0 && ids.contains(&genre.number(kind)))
        .map(|genre| genre.name.to_owned())
        .collect()
}

/// Discover filters. `kind` and `genre` are positions in the lists above.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub kind: Option<usize>,
    pub genre: Option<usize>,
    pub year: Option<u64>,
}

impl Filters {
    pub fn active(&self) -> usize {
        usize::from(self.kind.is_some())
            + usize::from(self.genre.is_some())
            + usize::from(self.year.is_some())
    }

    fn selected_genre(&self) -> Option<&'static Genre> {
        self.genre.and_then(|index| GENRES.get(index))
    }

    /// Whether this kind can have results at all with these filters.
    pub fn includes_kind(&self, kind: &str) -> bool {
        let kind = if kind == DUBBED { "Anime" } else { kind };
        self.kind
            .and_then(|index| KINDS.get(index))
            .is_none_or(|(wanted, _)| *wanted == kind)
            && self.selected_genre().is_none_or(|genre| {
                if kind == "Anime" {
                    genre.anilist
                } else {
                    genre.number(kind) != 0
                }
            })
    }

    pub fn matches(&self, title: &Title) -> bool {
        self.includes_kind(&title.kind)
            && self.year.is_none_or(|year| title.year == Some(year))
            && self
                .selected_genre()
                .is_none_or(|genre| title.genres.iter().any(|name| name == genre.name))
    }
}

/// Years offered by the filter, newest first.
pub fn filter_years() -> Vec<u64> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_secs())
        .unwrap_or_default();
    let current = year_of(seconds);
    (1950..=current.max(2026)).rev().collect()
}

/// Request body for one page of popular anime. Filters that are not set are
/// left out, because AniList treats an explicit null as a value.
pub fn anime_query(filters: &Filters, page: u64) -> Value {
    let mut variables = json!({});
    if let Some(genre) = filters.selected_genre() {
        variables["genre"] = json!(genre.name);
    }
    if let Some(year) = filters.year {
        variables["year"] = json!(year);
    }
    let query = format!(
        "query($genre:String,$year:Int){{Page(page:{page},perPage:50){{pageInfo{{hasNextPage}} media(type:ANIME,sort:TRENDING_DESC,isAdult:false,genre:$genre,seasonYear:$year){{id idMal status episodes nextAiringEpisode{{episode}} title{{english romaji}} coverImage{{large}} description(asHtml:false) startDate{{year}} genres}}}}}}"
    );
    json!({"query":query,"variables":variables})
}

/// Part of a list of popular titles.
#[derive(Clone, Debug)]
pub struct Page {
    pub titles: Vec<Title>,
    /// Whether there are more titles after these.
    pub more: bool,
}

/// Load one page of popular titles, starting at page 1.
pub fn popular(kind: &str, filters: &Filters, key: &str, page: u64) -> Result<Page, String> {
    let page = page.max(1);
    match kind {
        "Anime" => popular_anime(filters, page),
        "Game" => popular_games(filters, page),
        DUBBED => dubbed_anime(filters, page),
        _ => popular_tmdb(kind, filters, key, page),
    }
}

/// Anime by the time their English dub was finished, the latest first.
fn dubbed_anime(filters: &Filters, page: u64) -> Result<Page, String> {
    /// Most entries that AniList returns at once.
    const PART: usize = 50;
    let ids = crate::dubs::finished()?;
    // Only a part of the anime matches a filter, so more are looked at.
    let filtered = filters.genre.is_some() || filters.year.is_some();
    let parts = if filtered { 4 } else { 1 };
    let start = (page as usize - 1).saturating_mul(parts * PART);
    let end = start.saturating_add(parts * PART).min(ids.len());
    let mut titles = Vec::new();
    let client = catalog::http()?;
    for wanted in ids.get(start..end).unwrap_or_default().chunks(PART) {
        let response: Value = client
            .post("https://graphql.anilist.co")
            .json(&json!({"query":"query($ids:[Int]){Page(perPage:50){media(idMal_in:$ids,type:ANIME,isAdult:false){id idMal status episodes nextAiringEpisode{episode} title{english romaji} coverImage{large} description(asHtml:false) startDate{year} genres}}}","variables":{"ids":wanted}}))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "AniList is unavailable")?
            .json()
            .map_err(|_| "Invalid AniList response")?;
        let mut found = catalog::parse_anime(&response)?;
        found.retain(|title| filters.matches(title));
        found.sort_by_key(|title| wanted.iter().position(|id| Some(*id) == title.mal_id));
        titles.extend(found);
    }
    Ok(Page {
        titles,
        more: end < ids.len(),
    })
}

fn popular_anime(filters: &Filters, page: u64) -> Result<Page, String> {
    let response: Value = catalog::http()?
        .post("https://graphql.anilist.co")
        .json(&anime_query(filters, page))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "AniList trending is unavailable")?
        .json()
        .map_err(|_| "Invalid AniList response")?;
    Ok(Page {
        titles: catalog::parse_anime(&response)?,
        more: response
            .pointer("/data/Page/pageInfo/hasNextPage")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn popular_tmdb(kind: &str, filters: &Filters, key: &str, page: u64) -> Result<Page, String> {
    /// TMDb pages are short, so each page here consists of two of them.
    const PARTS: u64 = 2;
    if key.trim().is_empty() {
        return Err("Add your TMDb API key in Settings".into());
    }
    let client = catalog::http()?;
    let media = if kind == "Series" { "tv" } else { "movie" };
    // Trending cannot be filtered, so a filtered list comes from TMDb Discover.
    let browse = filters.genre.is_some() || filters.year.is_some();
    let mut titles: Vec<Title> = Vec::new();
    let mut more = true;
    let first = (page - 1) * PARTS + 1;
    for part in first..first + PARTS {
        let mut request = client
            .get(if browse {
                format!("https://api.themoviedb.org/3/discover/{media}")
            } else {
                format!("https://api.themoviedb.org/3/trending/{media}/week")
            })
            .query(&[("api_key", key), ("page", &part.to_string())]);
        if browse {
            request = request.query(&[("sort_by", "popularity.desc")]);
        }
        if let Some(genre) = filters.selected_genre() {
            request = request.query(&[("with_genres", genre.number(kind))]);
        }
        if let Some(year) = filters.year {
            let field = if kind == "Series" {
                "first_air_date_year"
            } else {
                "primary_release_year"
            };
            request = request.query(&[(field, year)]);
        }
        let response: Value = request
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "TMDb is unavailable or the key is invalid")?
            .json()
            .map_err(|_| "Invalid TMDb response")?;
        for title in parse_tmdb_titles(&response, kind)? {
            if !titles.iter().any(|known| known.id == title.id) {
                titles.push(title);
            }
        }
        // TMDb does not answer beyond page 500.
        let last = response["total_pages"].as_u64().unwrap_or(1).min(500);
        if part >= last {
            more = false;
            break;
        }
    }
    Ok(Page { titles, more })
}

fn year_of(seconds: u64) -> u64 {
    // Average Gregorian year; at most hours off around New Year.
    1970 + seconds / 31_556_952
}

/// Parse a Steam store answer. Entries other than games, and those meant for
/// adults only, are left out.
pub fn parse_steam_games(value: &Value) -> Result<Vec<Title>, String> {
    let response = value.get("response").ok_or("Invalid Steam response")?;
    Ok(response["store_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            item["type"].as_u64() == Some(0)
                && !item["content_descriptorids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|id| matches!(id.as_u64(), Some(3 | 4)))
        })
        .filter_map(|item| {
            let assets = &item["assets"];
            let poster = assets["library_capsule"].as_str().and_then(|file| {
                let path = assets["asset_url_format"].as_str()?;
                Some(format!(
                    "https://shared.akamai.steamstatic.com/store_item_assets/{}",
                    path.replace("${FILENAME}", file)
                ))
            });
            Some(Title {
                id: item["appid"].as_u64()?.to_string(),
                title: item["name"].as_str()?.to_owned(),
                kind: "Game".into(),
                poster,
                description: item["basic_info"]["short_description"]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned),
                year: item["release"]["steam_release_date"]
                    .as_u64()
                    .filter(|seconds| *seconds > 0)
                    .map(year_of),
                list_status: None,
                genres: genre_names("Game", &item["tagids"]),
                mal_id: None,
                release: None,
                aired: None,
            })
        })
        .collect())
}

/// Ask the public Steam store service, which needs no key.
fn steam(method: &str, mut input: Value) -> Result<Value, String> {
    input["context"] = json!({"language": "english", "country_code": "US"});
    input["data_request"] = json!({
        "include_assets": true, "include_release": true, "include_basic_info": true, "include_tag_count": 20
    });
    catalog::http()?
        .get(format!(
            "https://api.steampowered.com/IStoreQueryService/{method}/v1/"
        ))
        .query(&[("input_json", input.to_string())])
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|_| "Steam is unavailable")?
        .json()
        .map_err(|_| "Invalid Steam response".into())
}

pub fn search_games(query: &str) -> Result<Vec<Title>, String> {
    parse_steam_games(&steam(
        "SearchSuggestions",
        json!({"query_name": "search", "search_term": query, "max_results": 30}),
    )?)
}

/// Games that sell best on Steam at the moment.
fn popular_games(filters: &Filters, page: u64) -> Result<Page, String> {
    // Steam cannot filter by year, so more games are read and then sorted out.
    let (count, parts) = if filters.year.is_some() {
        (100, 5)
    } else {
        (50, 1)
    };
    let mut titles = Vec::new();
    let mut more = true;
    for part in 0..parts {
        let start = ((page - 1) * parts + part) * count;
        let mut wanted = json!({"released_only": true, "type_filters": {"include_games": true}});
        if let Some(genre) = filters.selected_genre() {
            wanted["tagids_must_match"] = json!([{"tagids": [genre.number("Game").to_string()]}]);
        }
        let value = steam(
            "Query",
            json!({"query": {"start": start, "count": count, "sort": 12, "filters": wanted}}),
        )?;
        titles.extend(
            parse_steam_games(&value)?
                .into_iter()
                .filter(|title| filters.year.is_none_or(|year| title.year == Some(year))),
        );
        let total = value
            .pointer("/response/metadata/total_matching_records")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if start + count >= total {
            more = false;
            break;
        }
    }
    Ok(Page { titles, more })
}

/// Words to look for in torrent names: without marks that only stores use.
pub fn torrent_query(title: &Title) -> String {
    if title.kind != "Game" {
        return title.title.clone();
    }
    title
        .title
        .chars()
        .map(|character| match character {
            '™' | '®' | '©' => ' ',
            other => other,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" :", ":")
}
