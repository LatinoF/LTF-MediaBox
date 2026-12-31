use ltf_mediabox::torrents::parse_yts;
use serde_json::json;

#[test]
fn yts_maps_multiple_torrents_with_quality_and_size() {
    let value = json!({"data":{"movies":[{"title_long":"Example (2024)","torrents":[{"hash":"abcdef0123456789abcdef0123456789abcdef01","quality":"1080p","type":"web","size_bytes":1200},{"hash":"0123456789abcdef0123456789abcdef01234567","quality":"720p","type":"bluray","size_bytes":900}]}]}});
    let results = parse_yts(&value).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].name, "Example (2024) [1080p web]");
    assert_eq!(results[0].size, 1200);
    assert_eq!(results[0].source, "YTS");
}

#[test]
fn yts_preserves_detail_page_url() {
    let value = json!({"data":{"movies":[{"title":"Example","url":"https://example.com/movie","torrents":[{"hash":"abcdef0123456789abcdef0123456789abcdef01"}]}]}});
    let results = parse_yts(&value).unwrap();
    assert_eq!(
        results[0].detail_url.as_deref(),
        Some("https://example.com/movie")
    );
}

#[test]
fn yts_invalid_response_is_an_error() {
    assert!(parse_yts(&json!({"error":"offline"})).is_err());
}

#[test]
fn base32_magnet_is_accepted_as_in_reference() {
    assert!(ltf_mediabox::torrents::valid_magnet(
        "magnet:?xt=urn:btih:ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"
    ));
    assert!(!ltf_mediabox::torrents::valid_magnet(
        "magnet:?xt=urn:btih:ABCDEFGHIJKLMNOPQRSTUVWXYZ234568"
    ));
}

#[test]
fn magnet_hash_normalization_handles_base32_hex_and_multiple_xt_values() {
    use ltf_mediabox::torrents::magnet_info_hash;
    let expected = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(
        magnet_info_hash(
            "magnet:?xt=urn:sha1:ignored&xt=URN:BTIH:AERUKZ4JVPG66AJDIVTYTK6N54ASGRLH"
        )
        .as_deref(),
        Some(expected)
    );
    assert_eq!(
        magnet_info_hash("magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567").as_deref(),
        Some(expected)
    );
    assert!(magnet_info_hash("magnet:?xt=urn:btih:invalid").is_none());
}

#[test]
fn equivalent_torrents_keep_every_provider_and_known_size() {
    use ltf_mediabox::torrents::{SourceOutcome, Torrent, merge_outcomes};
    let item = |source: &str, magnet: &str, size| Torrent {
        name: "Example".into(),
        magnet: magnet.into(),
        size,
        source: source.into(),
        estimate: None,
        links: vec![],
        other_names: vec![],
        alternate_sources: vec![],
        detail_url: None,
    };
    let merged = merge_outcomes(vec![
        SourceOutcome {
            id: "nyaa".into(),
            result: Ok(vec![item(
                "Nyaa",
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                0,
            )]),
        },
        SourceOutcome {
            id: "anime".into(),
            result: Ok(vec![item(
                "AnimeTosho",
                "magnet:?xt=urn:btih:AERUKZ4JVPG66AJDIVTYTK6N54ASGRLH",
                42,
            )]),
        },
    ]);
    assert_eq!(merged.results.len(), 1);
    assert_eq!(merged.results[0].source, "Nyaa");
    assert_eq!(merged.results[0].alternate_sources, vec!["AnimeTosho"]);
    assert_eq!(merged.results[0].size, 42);
}

#[test]
fn subsplease_prefers_1080p() {
    let data = json!({"show":{"show":"Example","episode":"01","downloads":[{"res":"720","magnet":"magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01"},{"res":"1080","magnet":"magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"}]}});
    let results = ltf_mediabox::torrents::parse_subsplease(&data).unwrap();
    assert_eq!(results[0].name, "Example - 01 [1080]p");
    assert!(results[0].magnet.contains("0123456789abcdef"));
}

#[test]
fn nyaa_rss_maps_hash_and_binary_size() {
    let rss = r#"<rss xmlns:nyaa="https://nyaa.si/xmlns/nyaa"><channel><item><title>Example</title><nyaa:infoHash>abcdef0123456789abcdef0123456789abcdef01</nyaa:infoHash><nyaa:size>1.5 GiB</nyaa:size></item></channel></rss>"#;
    let results = ltf_mediabox::torrents::parse_nyaa(rss).unwrap();
    assert_eq!(results[0].source, "Nyaa");
    assert_eq!(results[0].size, 1610612736);
}

#[test]
fn fitgirl_feed_extracts_magnet_from_encoded_content() {
    let rss = r#"<rss xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><item><title>Example</title><content:encoded><![CDATA[<a href="magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01">Magnet</a>]]></content:encoded></item></channel></rss>"#;
    let results = ltf_mediabox::torrents::parse_fitgirl(rss).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, "Example");
    assert_eq!(results[0].source, "FitGirl");
}

#[test]
fn torrent_size_sort_can_reverse_without_changing_results() {
    use ltf_mediabox::torrents::{Torrent, sort_by_size};
    let mut items = vec![
        Torrent {
            name: "large".into(),
            magnet: String::new(),
            size: 9,
            source: "A".into(),
            estimate: None,
            links: vec![],
            other_names: vec![],
            alternate_sources: vec![],
            detail_url: None,
        },
        Torrent {
            name: "small".into(),
            magnet: String::new(),
            size: 2,
            source: "B".into(),
            estimate: None,
            links: vec![],
            other_names: vec![],
            alternate_sources: vec![],
            detail_url: None,
        },
    ];
    sort_by_size(&mut items, false);
    assert_eq!(items[0].name, "small");
    sort_by_size(&mut items, true);
    assert_eq!(items[0].name, "large");
}

#[test]
fn eztv_latest_feed_maps_torrent_fields() {
    let data = json!({"torrents":[{"hash":"abcdef0123456789abcdef0123456789abcdef01","title":"Example S01E01","size_bytes":1200}]});
    let results = ltf_mediabox::torrents::parse_eztv(&data).unwrap();
    assert_eq!(results[0].source, "EZTV");
    assert_eq!(results[0].size, 1200);
}

#[test]
fn search_with_every_provider_disabled_returns_without_network() {
    let mut settings = ltf_mediabox::settings::AppSettings::default();
    for provider in settings.providers.values_mut() {
        provider.enabled = false;
    }
    assert!(
        ltf_mediabox::torrents::search_configured("Example", &settings)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn result_size_format_matches_binary_units() {
    assert_eq!(ltf_mediabox::torrents::format_size(0), "—");
    assert_eq!(
        ltf_mediabox::torrents::format_size(1_073_741_824),
        "1.00 GB"
    );
}

#[test]
fn provider_failures_do_not_hide_successful_results() {
    use ltf_mediabox::torrents::{SourceOutcome, Torrent, merge_outcomes};
    let outcomes = vec![
        SourceOutcome {
            id: "nyaa".into(),
            result: Ok(vec![Torrent {
                name: "Show".into(),
                magnet: "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01".into(),
                size: 10,
                source: "Nyaa".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: None,
            }]),
        },
        SourceOutcome {
            id: "yts".into(),
            result: Err("offline".into()),
        },
    ];
    let batch = merge_outcomes(outcomes);
    assert_eq!(batch.results.len(), 1);
    assert_eq!(batch.health["yts"].as_deref(), Some("offline"));
    assert_eq!(batch.health["nyaa"], None);
}

#[test]
fn provider_results_are_reported_before_slow_sources_finish() {
    use ltf_mediabox::{settings::AppSettings, torrents::search_with_progress};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        time::Duration,
    };

    let fast = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow = TcpListener::bind("127.0.0.1:0").unwrap();
    let fast_address = fast.local_addr().unwrap();
    let slow_address = slow.local_addr().unwrap();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let fast_worker = std::thread::spawn(move || {
        let (mut stream, _) = fast.accept().unwrap();
        let mut request = [0; 4096];
        let _ = stream.read(&mut request);
        let body = r#"[{"title":"Fast","magnet_uri":"magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01","total_size":100}]"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
    });
    let slow_worker = std::thread::spawn(move || {
        let (mut stream, _) = slow.accept().unwrap();
        let mut request = [0; 4096];
        let _ = stream.read(&mut request);
        let released_early = release_rx.recv_timeout(Duration::from_secs(5)).is_ok();
        let body = r#"{"data":{"movies":[{"title":"Slow","torrents":[{"hash":"0123456789abcdef0123456789abcdef01234567"}]}]}}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
        released_early
    });
    let mut settings = AppSettings::default();
    for provider in settings.providers.values_mut() {
        provider.enabled = false;
    }
    let anime = settings.providers.get_mut("animetosho").unwrap();
    anime.enabled = true;
    anime.base_url = Some(format!("http://{fast_address}"));
    let yts = settings.providers.get_mut("yts").unwrap();
    yts.enabled = true;
    yts.base_url = Some(format!("http://{slow_address}"));
    let mut saw_partial = false;
    let batch = search_with_progress("Example", &settings, |batch| {
        if batch.health.contains_key("animetosho") && !batch.health.contains_key("yts") {
            saw_partial = batch.results.iter().any(|item| item.name == "Fast");
            let _ = release_tx.send(());
        }
    })
    .unwrap();
    fast_worker.join().unwrap();
    assert!(
        slow_worker.join().unwrap(),
        "slow source completed before partial results were published"
    );
    assert!(saw_partial);
    assert_eq!(batch.results.len(), 2);
}

#[test]
fn results_sort_by_name_and_source_in_both_directions() {
    use ltf_mediabox::torrents::{SortColumn, parse_apibay, sort_by};
    let data = json!([
        {"id":"1","name":"beta","info_hash":"abcdef0123456789abcdef0123456789abcdef01","size":"5"},
        {"id":"2","name":"Alpha","info_hash":"0123456789abcdef0123456789abcdef01234567","size":"9"},
        {"id":"0","name":"No results returned","info_hash":"0000000000000000000000000000000000000000","size":"0"}
    ]);
    let mut items = parse_apibay(&data).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].source, "TPB");
    sort_by(&mut items, SortColumn::Name, false);
    assert_eq!(items[0].name, "Alpha");
    sort_by(&mut items, SortColumn::Name, true);
    assert_eq!(items[0].name, "beta");
    items[1].source = "EZTV".into();
    sort_by(&mut items, SortColumn::Source, false);
    assert_eq!(items[0].source, "EZTV");
}

#[test]
fn built_magnets_carry_an_encoded_name() {
    use ltf_mediabox::torrents::{build_magnet, valid_magnet};
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let magnet = build_magnet(hash, "Show & Tell é");
    assert_eq!(
        magnet,
        format!("magnet:?xt=urn:btih:{hash}&dn=Show%20%26%20Tell%20%C3%A9")
    );
    assert!(valid_magnet(&magnet));
}

#[test]
fn subsplease_without_matches_is_empty_instead_of_unavailable() {
    let results = ltf_mediabox::torrents::parse_subsplease(&json!([])).unwrap();
    assert!(results.is_empty());
    assert!(ltf_mediabox::torrents::parse_subsplease(&json!("blocked")).is_err());
}

#[test]
fn release_names_are_tagged_by_whole_words() {
    use ltf_mediabox::torrents::{Tag, Tags};
    let has = |name: &str, tag| Tags::of(name).contains(tag);
    let name = "Tulsa.King.S04E03.ITA.ENG.2160p.ATV.WEB-DL.DDP5.1.H.265-MeM.GP.mkv";
    assert!(has(name, Tag::Ita) && has(name, Tag::Eng));
    assert!(!has(name, Tag::Dub) && !has(name, Tag::Dual));
    let anime = "[Group] Show - 01 (1080p) [Dual-Audio] [Multi-Subs] English Dub";
    assert!(has(anime, Tag::Dual) && has(anime, Tag::Dub) && has(anime, Tag::Eng));
    assert!(!has("Digital Capital", Tag::Ita));
}

#[test]
fn torrent_filter_needs_every_word_and_tag() {
    use ltf_mediabox::torrents::{Tag, TorrentFilter};
    let mut filter = TorrentFilter::default();
    assert!(!filter.is_active() && filter.matches("Anything"));
    filter.tags.toggle(Tag::Ita);
    filter.tags.toggle(Tag::Eng);
    assert!(filter.matches("Show.S01.ITA.ENG.1080p"));
    assert!(!filter.matches("Show.S01.ITA.1080p"));
    filter.text = "s02 show".into();
    assert!(!filter.matches("Show.S01.ITA.ENG.1080p"));
    assert!(filter.matches("Show.S02.ITA.ENG.1080p"));
}

#[test]
fn sources_and_results_follow_the_kind_of_title() {
    use ltf_mediabox::torrents::{is_relevant, keep_category, source_suits};
    let sources = |kind: &str| {
        ltf_mediabox::settings::PROVIDERS
            .iter()
            .map(|(id, _, _)| *id)
            .filter(|id| source_suits(id, kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(sources("Game"), ["fitgirl", "nyaa", "tpb"]);
    assert!(!sources("Anime").contains(&"fitgirl"));
    assert_eq!(sources("").len(), 16);
    assert!(is_relevant("Counter-Strike 2 v1.40", "Counter-Strike 2"));
    assert!(!is_relevant("Ninjala S01E138-S01E198", "Counter-Strike 2"));
    assert!(!is_relevant(
        "[KaiDubs] Dragon Ball Super 2",
        "Counter-Strike 2"
    ));
    let list = serde_json::json!([{"category": "401"}, {"category": "205"}, {}]);
    for (kind, count) in [("Game", 2), ("Movie", 2), ("", 3)] {
        let mut value = list.clone();
        keep_category(&mut value, kind);
        assert_eq!(value.as_array().unwrap().len(), count, "{kind}");
    }
}

#[test]
fn general_sites_are_read() {
    use ltf_mediabox::sources::*;
    let hash = "7cfa6110939559a9bdc93b5f095b43e2f136fc1d";
    let upper = hash.to_ascii_uppercase();
    let knaben = serde_json::json!({"hits": [
        {"title": "Dune 2021", "hash": hash, "bytes": 2_000, "details": "https://knaben.org/x"},
        {"title": "No hash"}
    ]});
    let proxied = serde_json::json!({"hits": [
        {"title": "Dune", "hash": hash, "details": "https://knaben.xyz/thepiratebay/description.php?id=5"}
    ]});
    assert_eq!(
        parse_knaben(&proxied).unwrap()[0].detail_url.as_deref(),
        Some("https://thepiratebay.org/description.php?id=5")
    );
    let found = parse_knaben(&knaben).unwrap();
    assert_eq!(
        (found.len(), found[0].size, found[0].source.as_str()),
        (1, 2_000, "Knaben")
    );
    let csv =
        serde_json::json!({"torrents": [{"infohash": hash, "name": "Dune", "size_bytes": 5}]});
    assert_eq!(parse_torrents_csv(&csv).unwrap()[0].name, "Dune");
    let galaxy = format!(
        r#"<div class="tgxtablerow txlight"><a title="x" href="/post-detail/92cf2d/dune/"><span><b>Dune.2021 &amp; More</b></span></a>
        <a href="magnet:?xt=urn:btih:{upper}&amp;dn=x">m</a>
        <span class="badge badge-secondary txlight" style="border-radius:4px;">1.4 GB</span></div>"#
    );
    let found = parse_torrentgalaxy(&galaxy, "https://tgx.example");
    assert_eq!(found[0].name, "Dune.2021 & More");
    assert_eq!(found[0].size, (1.4 * 1073741824.0) as u64);
    assert_eq!(
        found[0].detail_url.as_deref(),
        Some("https://tgx.example/post-detail/92cf2d/dune/")
    );
    assert!(found[0].magnet.contains(hash));
    let bitsearch = format!(
        r#"<div class="torrent-result-card"><h3><a href="/torrent/658f" data-listed-torrent="658f" class="x"> Dune - Dune </a></h3>
        <span><i class="fas fa-download"></i> <span>138.02 MB</span></span>
        <span><i class="fas fa-download"></i> <span class="font-medium">5</span></span>
        <a href="magnet:?xt&#x3D;urn:btih:{upper}&amp;dn&#x3D;x">m</a></div>"#
    );
    let found = parse_bitsearch(&bitsearch, "https://bs.example");
    assert_eq!(
        (found[0].name.as_str(), found[0].size),
        ("Dune - Dune", (138.02 * 1048576.0) as u64)
    );
    let btdigg = format!(
        r#"<div class="one_result"><div class="torrent_name" style="x"><a style="y" href="https://btdig.com/{hash}/dune">Frank <b>Dune</b></a></div>
        <span class="torrent_size" style="z">4.25 GB</span>
        <a href="magnet:?xt=urn:btih:{hash}&amp;dn=Frank">m</a></div>"#
    );
    let found = parse_btdigg(&btdigg);
    assert_eq!(
        (found[0].name.as_str(), found[0].size),
        ("Frank Dune", (4.25 * 1073741824.0) as u64)
    );
    let downloads = format!(
        "<rss><item><title>Dune (2021)</title><link>/torrent/1/Dune</link><size>2947989023</size><info_hash>{hash}</info_hash></item></rss>"
    );
    let found = parse_torrentdownloads(&downloads, "https://td.example");
    assert_eq!(
        found[0].detail_url.as_deref(),
        Some("https://td.example/torrent/1/Dune")
    );
    assert_eq!(found[0].size, 2_947_989_023);
    let lime = format!(
        r#"<rss><item><title>Dune (2021)</title><link>https://lime.example/Dune torrent-1.html</link><size>10</size><enclosure url="https://itorrents.net/torrent/{upper}.torrent?title=Dune" /></item></rss>"#
    );
    let found = parse_limetorrents(&lime);
    assert_eq!(
        found[0].detail_url.as_deref(),
        Some("https://lime.example/Dune%20torrent-1.html")
    );
    assert!(found[0].magnet.contains(hash));
    assert_eq!(parse_size("1,5 GB"), (1.5 * 1073741824.0) as u64);
}

fn series_target() -> ltf_mediabox::stremio::Target {
    ltf_mediabox::stremio::Target::Series {
        imdb: "tt0903747".into(),
        seasons: vec![(1, 7), (2, 13), (3, 13), (4, 13), (5, 16)],
    }
}

#[test]
fn addon_packs_get_real_or_estimated_sizes() {
    use ltf_mediabox::stremio::{Target, episodes_in, parse_streams};
    let series = Target::Series {
        imdb: "tt0903747".into(),
        seasons: vec![(1, 7), (2, 13), (3, 13), (4, 13), (5, 16)],
    };
    let hash = "1b42b99b9fbc0e0416a379787f250eb73b7434e3";
    let torrentio = serde_json::json!({"streams": [
        {"infoHash": hash, "title": "Breaking.Bad.S02.1080p\nBreaking.Bad.S02E01.mkv\n👤 5 💾 1.50 GB ⚙️ TPB"},
        {"infoHash": "2b42b99b9fbc0e0416a379787f250eb73b7434e3", "title": "Breaking.Bad.S02E01.1080p\n👤 5 💾 1.50 GB ⚙️ TPB\n🇬🇧"}
    ]});
    let russian = serde_json::json!({"streams": [
        {"infoHash": hash, "title": "Властелины воздуха / Masters of the Air [01x01-05 из 09]\nx.mkv\n👤 5 💾 1.50 GB ⚙️ TPB"},
        {"infoHash": hash, "title": "Breaking.Bad.S02.1080p\nx.mkv\n👤 5 💾 1.50 GB ⚙️ Rutracker"}
    ]});
    assert!(parse_streams(&russian, "Torrentio", &series, Some(2)).is_empty());
    let found = parse_streams(&torrentio, "Torrentio", &series, Some(2));
    // The single episode is left to the other sources.
    assert_eq!(found.len(), 1);
    let gb = 1073741824u64;
    assert_eq!(found[0].estimate, Some(((1.5 * gb as f64) as u64, 13)));
    assert_eq!(found[0].size, (1.5 * gb as f64) as u64 * 13);
    let icv = serde_json::json!({"streams": [
        {"infoHash": hash, "title": "🗳️ Breaking Bad - Stagione 2\n📂 x.mkv\n💾 29.32 GB / 2.21 GB", "size": 2_000, "folderSize": 30_000},
        {"infoHash": "3b42b99b9fbc0e0416a379787f250eb73b7434e3", "title": "🎬 Breaking Bad S02E01\n💾 2 GB", "size": 2_000, "folderSize": 2_100}
    ]});
    let found = parse_streams(&icv, "Il Corsaro Viola", &series, Some(2));
    assert_eq!(
        (found.len(), found[0].size, found[0].estimate),
        (1, 30_000, None)
    );
    assert_eq!(found[0].name, "Breaking Bad - Stagione 2");
    let movie = Target::Movie {
        imdb: "tt1160419".into(),
    };
    let films = serde_json::json!({"streams": [{"infoHash": hash, "title": "Dune 2021\n👤 9 💾 2 GB ⚙️ 1337x"}]});
    assert_eq!(
        parse_streams(&films, "Torrentio", &movie, None)[0].size,
        2 * gb
    );
    for (name, count) in [
        ("Breaking Bad COMPLETE S01-S05 2160p", Some(62)),
        ("Breaking.Bad.S01-S02-S03.1080p", Some(33)),
        ("Breaking Bad Season 1-2", Some(20)),
        ("Breaking Bad - Stagione 3", Some(13)),
        ("Breaking Bad S01E01-E05", Some(5)),
        ("Breaking Bad Complete Series", Some(62)),
        ("Breaking Bad 1080p", Some(13)),
    ] {
        assert_eq!(episodes_in(name, &series, Some(2)), count, "{name}");
    }
    let anime = Target::Anime {
        kitsu: "46474".into(),
        episodes: Some(28),
    };
    assert_eq!(episodes_in("Frieren S01 E01-E14", &anime, None), Some(14));
    assert_eq!(episodes_in("Frieren Season 1", &anime, None), Some(28));
    assert_eq!(
        episodes_in("[Raze] Overgeared - 01-10 (Dual-Audio)", &anime, None),
        Some(10)
    );
    assert_eq!(
        episodes_in(
            "Breaking Bad - Stagione 01-05 (2008-2013)",
            &series_target(),
            Some(2)
        ),
        Some(62)
    );
}

#[test]
fn merged_results_keep_every_page_and_other_languages_go() {
    use ltf_mediabox::stremio::{Target, parse_streams};
    use ltf_mediabox::torrents::{SourceOutcome, Torrent, merge_outcomes};
    let hash = "1b42b99b9fbc0e0416a379787f250eb73b7434e3";
    let item = |source: &str, url: Option<&str>| Torrent {
        name: "Dune".into(),
        magnet: format!("magnet:?xt=urn:btih:{hash}"),
        size: 1,
        source: source.into(),
        alternate_sources: vec![],
        detail_url: url.map(str::to_owned),
        estimate: None,
        links: vec![],
        other_names: vec![],
    };
    let merged = merge_outcomes(vec![
        SourceOutcome {
            id: "torrentscsv".into(),
            result: Ok(vec![item("Torrents-CSV", None)]),
        },
        SourceOutcome {
            id: "tpb".into(),
            result: Ok(vec![item("TPB", Some("https://tpb.example/1"))]),
        },
        SourceOutcome {
            id: "knaben".into(),
            result: Ok(vec![item("Knaben", Some("https://knaben.example/1"))]),
        },
    ]);
    let found = &merged.results[0];
    assert_eq!(found.detail_url.as_deref(), Some("https://tpb.example/1"));
    assert_eq!(found.links.len(), 2);
    assert_eq!(
        found.links[1],
        ("Knaben".to_owned(), "https://knaben.example/1".to_owned())
    );
    let movie = Target::Movie {
        imdb: "tt1160419".into(),
    };
    let streams = serde_json::json!({"streams": [
        {"infoHash": hash, "title": "Dune FRENCH\n👤 1 💾 2 GB ⚙️ TPB\n🇫🇷"},
        {"infoHash": "2b42b99b9fbc0e0416a379787f250eb73b7434e3", "title": "Dune MULTi\n👤 1 💾 2 GB ⚙️ TPB\n🇫🇷 / 🇮🇹"},
        {"infoHash": "3b42b99b9fbc0e0416a379787f250eb73b7434e3", "title": "Dune 1080p\n👤 1 💾 2 GB ⚙️ TPB"}
    ]});
    let kept = parse_streams(&streams, "Torrentio", &movie, None);
    assert_eq!(
        kept.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["Dune MULTi", "Dune 1080p"]
    );
}

#[test]
fn shortened_names_are_completed_from_another_provider_or_the_magnet() {
    use ltf_mediabox::torrents::{SourceOutcome, Torrent, merge_outcomes};
    let full =
        "[Cytox] Mushoku Tensei: Jobless Reincarnation S03E01-E14 1080p CR WEB-DL Dual-Audio";
    let item = |source: &str, name: &str, magnet: &str| Torrent {
        name: name.into(),
        magnet: magnet.into(),
        size: 1,
        source: source.into(),
        estimate: None,
        links: vec![],
        other_names: vec![],
        alternate_sources: vec![],
        detail_url: None,
    };
    let hash = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    let other = "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01&dn=Long%20Show%20S01%201080p%20Dual-Audio";
    let merged = merge_outcomes(vec![
        SourceOutcome {
            id: "knaben".into(),
            result: Ok(vec![
                item(
                    "Knaben",
                    "[Cytox] Mushoku Tensei: Jobless Reincarnation S03E01-E14 1080p C…",
                    hash,
                ),
                item("Knaben", "Long Show S01 1080p...", other),
                item(
                    "Knaben",
                    "Plain name",
                    "magnet:?xt=urn:btih:1123456789abcdef0123456789abcdef01234567",
                ),
            ]),
        },
        SourceOutcome {
            id: "nyaa".into(),
            result: Ok(vec![item("Nyaa", full, hash)]),
        },
    ]);
    assert_eq!(merged.results[0].name, full);
    assert_eq!(merged.results[1].name, "Long Show S01 1080p Dual-Audio");
    assert_eq!(merged.results[2].name, "Plain name");
}

#[test]
fn shortened_names_never_hide_a_result() {
    use ltf_mediabox::torrents::{Tag, Tags, TorrentFilter, is_relevant};
    let cut = "[Cytox] Mushoku Tensei: Jobless Reinc…";
    // Kept although most query words are in the missing part.
    assert!(is_relevant(
        cut,
        "Mushoku Tensei Jobless Reincarnation S03 Dual Audio"
    ));
    assert!(!is_relevant("[Group] Something Else…", "Mushoku Tensei"));
    // The cut word "Reinc" does not count as a sure word.
    assert!(!is_relevant("Reinc…", "Reincarnation"));
    // Filters never hide it for a word or tag it may have lost.
    let mut tags = Tags::default();
    tags.toggle(Tag::Dual);
    let filter = TorrentFilter {
        text: "dual".into(),
        tags,
    };
    assert!(filter.matches(cut));
    assert!(!filter.matches("[Cytox] Mushoku Tensei 1080p"));
    assert!(filter.matches("[Cytox] Mushoku Tensei 1080p Dual-Audio"));
}

#[test]
fn seadex_marks_best_and_alternative_releases() {
    use ltf_mediabox::seadex::{Mark, parse};
    let answer = serde_json::json!({"items": [{
        "alID": 108465,
        "notes": "Thighs is self encode",
        "comparison": "https://slow.pics/c/a,https://slow.pics/c/b",
        "incomplete": false,
        "theoreticalBest": "",
        "expand": {"trs": [
            {"infoHash": "0C71C94852E324E39C9D09BD45F35A60F55D9EF8", "isBest": true,
             "releaseGroup": "Thighs", "tracker": "Nyaa", "dualAudio": true},
            {"infoHash": "<redacted>", "isBest": true,
             "releaseGroup": "Thighs", "tracker": "AB", "dualAudio": true},
            {"infoHash": "1111111111111111111111111111111111111111", "isBest": false,
             "releaseGroup": "Other", "tracker": "Nyaa", "dualAudio": false}
        ]}
    }]});
    let entry = parse(&answer).unwrap();
    assert_eq!(entry.notes, "Thighs is self encode");
    assert_eq!(
        entry.mark("0c71c94852e324e39c9d09bd45f35a60f55d9ef8"),
        Some(Mark::Best)
    );
    assert_eq!(
        entry.mark("1111111111111111111111111111111111111111"),
        Some(Mark::Alternative)
    );
    assert_eq!(entry.mark("2222222222222222222222222222222222222222"), None);
    assert_eq!(entry.releases[1].hash, None);
    assert_eq!(
        entry
            .release("0c71c94852e324e39c9d09bd45f35a60f55d9ef8")
            .unwrap()
            .group,
        "Thighs"
    );
    assert_eq!(entry.page(), "https://releases.moe/108465/");
    assert!(parse(&serde_json::json!({"items": []})).is_none());
}

#[test]
fn unrelated_anime_are_left_out() {
    use ltf_mediabox::torrents::is_relevant_anime;
    let magi = ["Magi: The Labyrinth of Magic".to_owned()];
    for kept in [
        "[sam] Magi Season 1: The Labyrinth of Magic (BD 1080p HEVC x265 10-bit FLAC) [Dual-Audio]",
        "Magi S01 The Labyrinth of Magic 1080p-Hi10p BluRay FLAC2.0 x264 [CTR]",
        "[Judas] Magi - The Labyrinth of Magic (Seasons 1-2) [BD 1080p]",
        "[HorribleSubs] Magi - 01 [720p].mkv",
        "Magi.S01.1080p.BluRay.x265",
        "Magi - Collection_ (BD, 720p)_(10bit_SmoodFlamez)",
        "(project-gxs)_Magi_-_Batch_(10bit_720p)",
        "Magi BDrip 720p",
        "[Animeout] Magi Latest Episode 2 [720p miniHD 90MB]",
    ] {
        assert!(is_relevant_anime(kept, &magi), "{kept}");
    }
    for dropped in [
        "[bonkai77] Fairy Tail (2009) [BD-1080p] [DUAL-AUDIO] [x265] [HEVC] [AAC] [10bit]",
        "[Anime Time] KonoSuba - God's Blessing On This Wonderful World! (Season 1,2,3 + OVA + Movie)",
        "Witch Hat Atelier S01 1080p CR WEB-DL DUAL AAC2.0 H 264-VARYG (Tongari Boushi no Atelier)",
        "[EMBER] Frieren: Beyond Journey`s End (2023) (Season 1) [BDRip]",
        "[UDF] Magi - The Adventures of Sinbad (BDRip 1080p x265) [dual-audio] [v2]",
    ] {
        assert!(!is_relevant_anime(dropped, &magi), "{dropped}");
    }
    let mushoku = [
        "Mushoku Tensei: Jobless Reincarnation Season 3".to_owned(),
        "Mushoku Tensei III: Isekai Ittara Honki Dasu".to_owned(),
    ];
    for kept in [
        "[Cytox] Mushoku Tensei: Jobless Reincarnation S03E14 1080p CR WEB-DL Dual-Audio",
        "[SubsPlease] Mushoku Tensei III - Isekai Ittara Honki Dasu - 04 (1080p)",
        "[Group] Mushoku Tensei III - 04 (1080p)",
    ] {
        assert!(is_relevant_anime(kept, &mushoku), "{kept}");
    }
    let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let eighty_six = names(&["86: Eighty Six", "86 EIGHTY-SIX"]);
    assert!(is_relevant_anime(
        "[Erai-raws] 86 (2021) - 12 END [1080p]",
        &eighty_six
    ));
    assert!(!is_relevant_anime(
        "BusinessCards MX 4 86 - Multilanguage",
        &eighty_six
    ));
    let slayer = names(&["Demon Slayer: Kimetsu no Yaiba"]);
    assert!(is_relevant_anime(
        "[AnimeKaizoku] Demon Slayer - Infinity Train 1080p",
        &slayer
    ));
    let voice = names(&["Koe no Katachi", "A Silent Voice"]);
    assert!(is_relevant_anime(
        "LazyTSKoeNoKatachi720pBC0FE090.mkv",
        &voice
    ));
    let titan = names(&["Attack on Titan", "SnK", "AoT"]);
    assert!(!is_relevant_anime(
        "[Doomdos] - AOTU Shijie Reborn - S01E05",
        &titan
    ));
    let frieren = ["Frieren: Beyond Journey's End Season 2".to_owned()];
    assert!(is_relevant_anime("[Group] Frieren S02E03 1080p", &frieren));
}

#[test]
fn a_magnet_without_a_name_gets_the_one_of_the_release() {
    use ltf_mediabox::torrents::{SourceOutcome, Torrent, merge_outcomes};
    let hash = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    let merged = merge_outcomes(vec![SourceOutcome {
        id: "nyaa".into(),
        result: Ok(vec![Torrent {
            name: "Blue Box S02E04".into(),
            magnet: hash.into(),
            size: 1,
            source: "Nyaa".into(),
            estimate: None,
            links: vec![],
            other_names: vec![],
            alternate_sources: vec![],
            detail_url: None,
        }]),
    }]);
    assert_eq!(
        merged.results[0].magnet,
        format!("{hash}&dn=Blue%20Box%20S02E04")
    );
}

#[test]
fn cloud_items_named_by_their_hash_take_the_name_of_their_files() {
    use ltf_mediabox::torbox::parse_items;
    let hash = "37f21ffa8bb6f0bc2ee83861fa9275929f70aecc";
    let name = |name: &str, files: serde_json::Value| {
        let answer = serde_json::json!({"success": true, "data": [
            {"id": 1, "name": name, "files": files}
        ]});
        parse_items(&answer, "torrent", false).unwrap()[0]
            .name
            .clone()
    };
    let episode = "Blue.Box.S02E04.1080p.H.264-VARYG";
    let single = serde_json::json!([{"id": 1, "name": format!("{episode}.mkv"), "size": 5}]);
    assert_eq!(name(hash, single.clone()), episode);
    let inside = serde_json::json!([{"id": 1, "name": format!("{hash}/{episode}.mkv"), "size": 5}]);
    assert_eq!(name(hash, inside), episode);
    let pack = serde_json::json!([
        {"id": 1, "name": "Blue Box S02/01.mkv", "size": 5},
        {"id": 2, "name": "Blue Box S02/02.mkv", "size": 6}
    ]);
    assert_eq!(name(hash, pack), "Blue Box S02");
    assert_eq!(name("Own name", single), "Own name");
    // Nothing better is known before the files are.
    assert_eq!(name(hash, serde_json::json!([])), hash);
}

#[test]
fn the_name_that_tells_most_is_shown_whichever_source_answers_first() {
    use ltf_mediabox::torrents::{
        SourceOutcome, Tag, Tags, Torrent, TorrentFilter, merge_outcomes,
    };
    let short = "[sam] Magi The Labyrinth of Magic [BD 1080p FLAC]";
    let full =
        "[sam] Magi Season 1: The Labyrinth of Magic (BD 1080p HEVC x265 10-bit FLAC) [Dual-Audio]";
    let outcome = |source: &str, name: &str| SourceOutcome {
        id: source.to_lowercase(),
        result: Ok(vec![Torrent {
            name: name.into(),
            magnet: "magnet:?xt=urn:btih:199bc42fdccd8e65de42ed1d14f17c43275ff9f3".into(),
            size: 1,
            source: source.into(),
            estimate: None,
            links: vec![],
            other_names: vec![],
            alternate_sources: vec![],
            detail_url: None,
        }]),
    };
    let lime = outcome("LimeTorrents", short);
    let nyaa = outcome("Nyaa", full);
    let mut tags = Tags::default();
    tags.toggle(Tag::Dual);
    let dual = TorrentFilter {
        text: "labyrinth".into(),
        tags,
    };
    for order in [vec![lime.clone(), nyaa.clone()], vec![nyaa, lime]] {
        let merged = merge_outcomes(order);
        assert_eq!(merged.results.len(), 1);
        assert_eq!(merged.results[0].name, full);
        assert!(dual.matches(&merged.results[0].all_names()));
    }
}

#[test]
fn nyaa_pages_are_read() {
    let html = r##"<tbody><tr class="default"><td><a href="/?c=1_2" title="Anime - English-translated"></a></td>
<td colspan="2"><a href="/view/1729241#comments" class="comments" title="3 comments">3</a>
<a href="/view/1729241" title="[SubsPlease] Jitsu wa Ore, Saikyou deshita (01-12) (1080p) [Unofficial Batch] &amp; more">x</a></td>
<td class="text-center"><a href="/download/1729241.torrent"></a><a href="magnet:?xt=urn:btih:4f1d9071daaf3dc8adc7bfe92349a2ba2c28ace7&amp;dn=x"></a></td>
<td class="text-center">1.5 GiB</td><td class="text-center" data-timestamp="1">2023-10-16</td><td class="text-center">9</td></tr></tbody>"##;
    let found = ltf_mediabox::sources::parse_nyaa_page(html, "https://nyaa.si");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].name,
        "[SubsPlease] Jitsu wa Ore, Saikyou deshita (01-12) (1080p) [Unofficial Batch] & more"
    );
    assert_eq!(found[0].size, 1_610_612_736);
    assert_eq!(
        found[0].detail_url.as_deref(),
        Some("https://nyaa.si/view/1729241")
    );
}

#[test]
fn kitsu_gives_the_names_when_anilist_is_busy() {
    let value = serde_json::json!({"included":[{"id":"46456","type":"anime","attributes":{
        "titles":{"en":"Am I Actually the Strongest?","en_jp":"Jitsu wa Ore, Saikyou Deshita?","ja_jp":"実は俺、最強でした？"},
        "canonicalTitle":"Jitsu wa Ore, Saikyou Deshita?","abbreviatedTitles":[],"episodeCount":12}}]});
    let entry = ltf_mediabox::stremio::parse_kitsu_entry(&value).unwrap();
    assert_eq!(entry.id, "46456");
    assert_eq!(entry.episodes, Some(12));
    assert_eq!(
        entry.names,
        [
            "Jitsu wa Ore, Saikyou Deshita?",
            "Am I Actually the Strongest?"
        ]
    );
}
