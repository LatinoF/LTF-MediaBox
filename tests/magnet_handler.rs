use ltf_mediabox::magnet_handler::open_command;

#[test]
fn magnet_command_quotes_executable_and_argument() {
    assert_eq!(
        open_command(r"C:\Apps\LTF MediaBox\mediabox.exe"),
        r#""C:\Apps\LTF MediaBox\mediabox.exe" "%1""#
    );
}
