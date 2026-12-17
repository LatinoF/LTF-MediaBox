use ltf_mediabox::instance::{receive_from, send_to};

#[test]
fn magnets_are_handed_over_once_and_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let inbox = dir.path().join("inbox");
    assert!(receive_from(&inbox).is_empty());
    let first = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    let second = "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01";
    send_to(&inbox, first).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    send_to(&inbox, second).unwrap();
    assert!(send_to(&inbox, "https://example.com").is_err());
    assert_eq!(receive_from(&inbox), vec![first, second]);
    assert!(receive_from(&inbox).is_empty());
}

#[test]
fn window_title_shows_the_version_and_is_recognized() {
    use ltf_mediabox::{WINDOW_TITLE, is_window_title};
    assert_eq!(
        WINDOW_TITLE,
        format!("LTF MediaBox ({})", env!("CARGO_PKG_VERSION"))
    );
    assert!(is_window_title(WINDOW_TITLE));
    assert!(is_window_title("LTF MediaBox"));
    assert!(!is_window_title("LTF MediaBox - File Explorer"));
}
