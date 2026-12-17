use ltf_mediabox::settings::{AppSettings, ProviderSettings};

#[test]
fn reference_provider_catalog_defaults_to_enabled() {
    let settings = AppSettings::default();
    assert_eq!(settings.providers.len(), 16);
    for id in [
        "yts",
        "tpb",
        "eztv",
        "nyaa",
        "subsplease",
        "animetosho",
        "fitgirl",
        "bitsearch",
        "btdigg",
        "knaben",
        "limetorrents",
        "torrentdownloads",
        "torrentgalaxy",
        "torrentscsv",
        "torrentio",
        "icv",
    ] {
        assert!(settings.providers.get(id).unwrap().enabled);
    }
    assert_eq!(settings.search_delay_ms, 350);
    assert_eq!(settings.sync_interval_seconds, 30);
}

#[test]
fn settings_round_trip_preserves_provider_preferences() {
    let mut settings = AppSettings::default();
    settings.providers.insert(
        "nyaa".into(),
        ProviderSettings {
            enabled: false,
            base_url: Some("https://example.invalid".into()),
        },
    );
    let json = serde_json::to_string(&settings).unwrap();
    let restored: AppSettings = serde_json::from_str(&json).unwrap();
    assert!(!restored.providers["nyaa"].enabled);
    assert_eq!(
        restored.providers["nyaa"].base_url.as_deref(),
        Some("https://example.invalid")
    );
}

#[test]
fn provider_url_uses_valid_override_or_default() {
    let mut settings = AppSettings::default();
    assert_eq!(settings.provider_base("nyaa").unwrap(), "https://nyaa.si");
    settings.providers.get_mut("nyaa").unwrap().base_url = Some("https://mirror.example/".into());
    assert_eq!(
        settings.provider_base("nyaa").unwrap(),
        "https://mirror.example"
    );
    settings.providers.get_mut("nyaa").unwrap().base_url = Some("file:///secret".into());
    assert!(settings.provider_base("nyaa").is_err());
}

#[test]
fn missing_provider_preference_defaults_to_enabled() {
    let mut settings = AppSettings::default();
    settings.providers.remove("nyaa");
    assert!(settings.provider_enabled("nyaa"));
}

#[test]
fn validates_supported_theme_modes() {
    assert!(AppSettings::is_valid_theme("system"));
    assert!(AppSettings::is_valid_theme("light"));
    assert!(AppSettings::is_valid_theme("dark"));
    assert!(!AppSettings::is_valid_theme("unknown"));
}

#[test]
fn accent_color_requires_six_hex_digits() {
    assert_eq!(AppSettings::parse_accent("#315A8A"), Some((49, 90, 138)));
    assert_eq!(AppSettings::parse_accent("#nope"), None);
    assert_eq!(AppSettings::parse_accent("#12345678"), None);
}

#[test]
fn all_reference_accent_presets_are_valid_and_unique() {
    let mut colors = std::collections::BTreeSet::new();
    for (name, value) in ltf_mediabox::settings::ACCENT_PRESETS {
        assert!(!name.is_empty());
        assert!(AppSettings::parse_accent(value).is_some());
        assert!(colors.insert(value));
    }
    assert_eq!(colors.len(), 12);
}

#[test]
fn download_folder_must_be_absolute_and_not_a_file() {
    use ltf_mediabox::settings::validate_download_folder;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("not-a-folder");
    std::fs::write(&file, b"example").unwrap();
    assert!(validate_download_folder("").is_err());
    assert!(validate_download_folder("relative/path").is_err());
    assert!(validate_download_folder(file.to_str().unwrap()).is_err());
    assert!(validate_download_folder(dir.path().to_str().unwrap()).is_ok());
    assert!(validate_download_folder(dir.path().join("new-folder").to_str().unwrap()).is_ok());
}

#[test]
fn intervals_require_valid_bounded_values() {
    use ltf_mediabox::settings::validate_intervals;
    assert_eq!(validate_intervals("350", "30"), Ok((350, 30)));
    assert_eq!(validate_intervals(" 0 ", "5"), Ok((0, 5)));
    assert!(validate_intervals("", "30").is_err());
    assert!(validate_intervals("5001", "30").is_err());
    assert!(validate_intervals("350", "4").is_err());
}

#[test]
fn immediate_saves_do_not_store_values_that_are_still_being_typed() {
    use ltf_mediabox::settings::AppSettings;
    let saved = AppSettings::default();
    let mut edited = saved.clone();
    edited.theme = "light".into();
    edited.anilist_username = "half-typ".into();
    let provider = edited.providers.get_mut("nyaa").unwrap();
    provider.enabled = false;
    provider.base_url = Some("https://ny".into());
    let stored = edited.with_typed_values_from(&saved);
    assert_eq!(stored.theme, "light");
    assert!(!stored.provider_enabled("nyaa"));
    assert_eq!(stored.providers["nyaa"].base_url, None);
    assert_eq!(stored.anilist_username, "");
}

#[test]
fn number_steps_stay_within_their_range() {
    use ltf_mediabox::settings::step;
    assert_eq!(step("30", 1, 5, 3600), "31");
    assert_eq!(step("5", -1, 5, 3600), "5");
    assert_eq!(step("20", 1, 1, 20), "20");
    assert_eq!(step("abc", 1, 1, 20), "2");
}

#[test]
fn torrent_sort_order_and_filters_are_saved_and_optional() {
    use ltf_mediabox::{
        settings::AppSettings,
        torrents::{SortColumn, Tag},
    };
    let mut settings = AppSettings::default();
    assert_eq!(settings.torrent_sort, None);
    settings.torrent_sort = Some((SortColumn::Size, true));
    settings.torrent_tags.toggle(Tag::Ita);
    let text = serde_json::to_string(&settings).unwrap();
    let loaded: AppSettings = serde_json::from_str(&text).unwrap();
    assert_eq!(loaded.torrent_sort, Some((SortColumn::Size, true)));
    assert!(loaded.torrent_tags.contains(Tag::Ita));
    assert!(!loaded.torrent_tags.contains(Tag::Eng));
    // Files written by earlier versions have no such entry.
    let old: AppSettings = serde_json::from_str("{\"theme\":\"light\"}").unwrap();
    assert_eq!(old.torrent_sort, None);
}
