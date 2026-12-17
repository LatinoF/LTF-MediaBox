use ltf_mediabox::torrents::read_torrent_file;

#[test]
fn only_real_torrent_files_are_accepted() {
    let folder = tempfile::tempdir().unwrap();
    let good = folder.path().join("good.torrent");
    let bad = folder.path().join("bad.torrent");
    std::fs::write(&good, b"d8:announce3:url4:infod4:name1:aee").unwrap();
    std::fs::write(&bad, b"<html>").unwrap();
    assert!(read_torrent_file(&good).is_ok());
    assert_eq!(
        read_torrent_file(&bad).unwrap_err(),
        "bad.torrent is not a torrent file"
    );
    assert!(read_torrent_file(&folder.path().join("missing")).is_err());
}
