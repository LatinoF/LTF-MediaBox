use ltf_mediabox::discover::{SearchGeneration, parse_tmdb_titles};
use serde_json::json;

#[test]
fn stale_search_results_are_not_accepted() {
    let mut state = SearchGeneration::default();
    let old = state.advance();
    let current = state.advance();
    assert!(!state.is_current(old));
    assert!(state.is_current(current));
}

#[test]
fn movie_and_tv_trending_results_are_mapped_independently() {
    let value = json!({"results":[{"id":1,"title":"Film","poster_path":"/film.jpg","release_date":"2024-04-01"},{"id":2,"title":"Other"}]});
    let results = parse_tmdb_titles(&value, "Movie").unwrap();
    assert_eq!(results[0].title, "Film");
    assert_eq!(results[0].kind, "Movie");
    assert_eq!(results[0].year, Some(2024));
    let tv = json!({"results":[{"id":3,"name":"Show","first_air_date":"2023-01-01"}]});
    assert_eq!(parse_tmdb_titles(&tv, "Series").unwrap()[0].title, "Show");
}

#[test]
fn invalid_trending_response_is_reported() {
    assert!(parse_tmdb_titles(&json!({"status_message":"invalid key"}), "Movie").is_err());
}

#[test]
fn live_search_shows_fast_catalog_results_before_slow_catalog_finishes() {
    use ltf_mediabox::{catalog::Title, discover::search_with};
    use std::{
        sync::{Mutex, mpsc},
        time::Duration,
    };
    let (release, wait) = mpsc::channel();
    let wait = Mutex::new(wait);
    let mut saw_partial = false;
    let result = search_with(
        "example",
        "unused-test-key",
        |_, kind, _| match kind {
            "Anime" => Ok(vec![Title {
                id: "1".into(),
                title: "Fast anime".into(),
                kind: "Anime".into(),
                poster: None,
                description: None,
                year: None,
                list_status: None,
                genres: vec![],
                mal_id: None,
                release: None,
                aired: None,
            }]),
            "Movie" => {
                wait.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(|_| "Fast results were not published in time".to_owned())?;
                Ok(vec![Title {
                    id: "2".into(),
                    title: "Slow movie".into(),
                    kind: "Movie".into(),
                    poster: None,
                    description: None,
                    year: None,
                    list_status: None,
                    genres: vec![],
                    mal_id: None,
                    release: None,
                    aired: None,
                }])
            }
            _ => Err("offline".into()),
        },
        |batch| {
            if batch.titles.iter().any(|title| title.title == "Fast anime")
                && !batch.titles.iter().any(|title| title.title == "Slow movie")
            {
                saw_partial = true;
                let _ = release.send(());
            }
        },
    );
    assert!(saw_partial);
    assert_eq!(result.completed, 4);
    assert_eq!(result.titles.len(), 2);
    let mut errors = result.errors.clone();
    errors.sort();
    assert_eq!(errors, ["Game: offline", "Series: offline"]);
}

fn title(kind: &str, year: u64, genres: &[&str]) -> ltf_mediabox::catalog::Title {
    ltf_mediabox::catalog::Title {
        id: "1".into(),
        title: "Example".into(),
        kind: kind.into(),
        poster: None,
        description: None,
        year: Some(year),
        list_status: None,
        genres: genres.iter().map(|genre| (*genre).to_owned()).collect(),
        mal_id: None,
        release: None,
        aired: None,
    }
}

fn genre(name: &str) -> Option<usize> {
    ltf_mediabox::discover::GENRES
        .iter()
        .position(|genre| genre.name == name)
}

#[test]
fn filters_combine_type_genre_and_year() {
    use ltf_mediabox::discover::Filters;
    let anime = title("Anime", 2024, &["Mecha", "Action"]);
    let movie = title("Movie", 2024, &["Action"]);
    let none = Filters::default();
    assert_eq!(none.active(), 0);
    assert!(none.matches(&anime) && none.matches(&movie));
    let filters = Filters {
        kind: Some(0),
        genre: genre("Action"),
        year: Some(2024),
    };
    assert_eq!(filters.active(), 3);
    assert!(filters.matches(&anime));
    assert!(!filters.matches(&movie));
    assert!(!filters.matches(&title("Anime", 2023, &["Action"])));
    assert!(!filters.matches(&title("Anime", 2024, &["Drama"])));
    // TMDb has no Mecha genre, so only anime can match it.
    let mecha = Filters {
        genre: genre("Mecha"),
        ..Filters::default()
    };
    assert!(mecha.includes_kind("Anime"));
    assert!(!mecha.includes_kind("Movie") && !mecha.includes_kind("Series"));
}

#[test]
fn anime_request_only_contains_filters_that_are_set() {
    use ltf_mediabox::discover::{Filters, anime_query};
    assert_eq!(anime_query(&Filters::default(), 1)["variables"], json!({}));
    let filters = Filters {
        genre: genre("Sci-Fi"),
        year: Some(2020),
        ..Filters::default()
    };
    assert_eq!(
        anime_query(&filters, 2)["variables"],
        json!({"genre": "Sci-Fi", "year": 2020})
    );
}

#[test]
fn tmdb_genre_numbers_become_names_for_each_kind() {
    let value = json!({"results":[{"id":1,"title":"A","name":"A","genre_ids":[10765, 878, 18]}]});
    assert_eq!(
        parse_tmdb_titles(&value, "Movie").unwrap()[0].genres,
        ["Drama", "Sci-Fi"]
    );
    assert_eq!(
        parse_tmdb_titles(&value, "Series").unwrap()[0].genres,
        ["Drama", "Fantasy", "Sci-Fi"]
    );
}
