pub mod anilist;
pub mod backup;
pub mod catalog;
pub mod cdn;
pub mod color;
pub mod credentials;
pub mod discover;
pub mod dubs;
pub mod fonts;
pub mod instance;
pub mod layout;
pub mod magnet_handler;
pub mod memory;
pub mod migrate;
pub mod queue;
pub mod refract;
pub mod seadex;
pub mod seasons;
pub mod segments;
pub mod selection;
pub mod settings;
pub mod sources;
pub mod startup;
pub mod stremio;
pub mod torbox;
pub mod torrents;
pub mod transfer;
pub mod tray;
pub mod tray_icons;
pub mod update;
pub mod window_state;

/// Title of the main window, including the version.
/// Name of the app, also of its data folders.
pub const APP_NAME: &str = "LTF MediaBox";
pub const WINDOW_TITLE: &str = concat!("LTF MediaBox (", env!("CARGO_PKG_VERSION"), ")");

/// Recognizes the main window of any version, whose title may differ.
pub fn is_window_title(title: &str) -> bool {
    title == "LTF MediaBox" || title.starts_with("LTF MediaBox (")
}
