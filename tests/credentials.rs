use ltf_mediabox::{
    credentials::{Credentials, load_from, save_to},
    settings,
};

#[test]
fn credentials_are_stored_encrypted_and_read_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("credentials.dat");
    assert_eq!(load_from(&path), Ok(None));
    let credentials = Credentials {
        torbox: "torbox-secret-value".into(),
        anilist: "anilist-secret-value".into(),
        ..Default::default()
    };
    save_to(&path, &credentials).unwrap();
    let raw = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    assert!(!raw.contains("secret") && !raw.contains("torbox"));
    assert_eq!(load_from(&path), Ok(Some(credentials)));
    std::fs::write(&path, b"damaged").unwrap();
    assert!(load_from(&path).is_err());
}

#[test]
fn settings_of_earlier_versions_are_moved_and_cleaned() {
    let folder = tempfile::tempdir().unwrap();
    let old = folder.path().join("config");
    std::fs::create_dir(&old).unwrap();
    std::fs::write(
        old.join("settings.json"),
        r#"{"theme":"light","providers":{"bittorrented":{"enabled":true,"base_url":null},"nyaa":{"enabled":false,"base_url":null}}}"#,
    )
    .unwrap();
    let path = folder.path().join("settings.json");
    let loaded = settings::load_from(&path).unwrap();
    assert_eq!(loaded.theme, "light");
    assert!(!loaded.provider_enabled("nyaa"));
    assert!(!loaded.providers.contains_key("bittorrented"));
    assert_eq!((loaded.font.as_str(), loaded.max_concurrent), ("nunito", 3));
    assert!(path.exists() && !old.exists());
}
