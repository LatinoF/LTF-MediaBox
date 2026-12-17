use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

/// Torrent sources in alphabetical order: id, name, and address.
pub const PROVIDERS: [(&str, &str, &str); 16] = [
    ("animetosho", "AnimeTosho", "https://feed.animetosho.xyz"),
    ("bitsearch", "BitSearch", "https://bitsearch.eu"),
    ("btdigg", "BTDigg", "https://btdig.com"),
    ("eztv", "EZTV", "https://eztvx.to"),
    ("fitgirl", "FitGirl", "https://fitgirl-repacks.site"),
    ("icv", "Il Corsaro Viola", "https://icv.stremio-italia.eu"),
    ("knaben", "Knaben", "https://api.knaben.org"),
    (
        "limetorrents",
        "LimeTorrents",
        "https://www.limetorrents.fun",
    ),
    ("nyaa", "Nyaa", "https://nyaa.si"),
    ("subsplease", "SubsPlease", "https://subsplease.org"),
    (
        "torrentdownloads",
        "TorrentDownloads",
        "https://www.torrentdownloads.pro",
    ),
    (
        "torrentgalaxy",
        "TorrentGalaxy",
        "https://torrentgalaxy.one",
    ),
    ("torrentio", "Torrentio", "https://torrentio.strem.fun"),
    ("torrentscsv", "Torrents-CSV", "https://torrents-csv.com"),
    ("tpb", "TPB", "https://apibay.org"),
    ("yts", "YTS", "https://yts.am"),
];

/// Accent colors ordered by hue.
pub const ACCENT_PRESETS: [(&str, &str); 12] = [
    ("Red", "#EF4444"),
    ("Orange", "#F97316"),
    ("Amber", "#F59E0B"),
    ("Lime", "#84CC16"),
    ("Green", "#22C55E"),
    ("Emerald", "#10B981"),
    ("Teal", "#14B8A6"),
    ("Cyan", "#06B6D4"),
    ("Blue", "#3B82F6"),
    ("Indigo", "#6366F1"),
    ("Violet", "#8B5CF6"),
    ("Pink", "#EC4899"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProviderSettings {
    pub enabled: bool,
    pub base_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub providers: BTreeMap<String, ProviderSettings>,
    pub search_delay_ms: u64,
    pub sync_interval_seconds: u64,
    pub close_to_tray: bool,
    pub minimize_to_tray: bool,
    pub start_minimized: bool,
    pub theme: String,
    pub accent_color: String,
    /// Icon in the notification area, see `tray_icons`.
    pub tray_icon: String,
    /// Icon library.
    pub icon_pack: String,
    /// "filled" or "outline".
    pub icon_type: String,
    pub font: String,
    /// Empty for the Downloads folder of the Windows user.
    pub download_folder: String,
    pub max_concurrent: usize,
    pub delete_behavior: String,
    /// Column and direction (true for descending) of the torrent table.
    pub torrent_sort: Option<(crate::torrents::SortColumn, bool)>,
    /// Language filters chosen last in the torrent table.
    pub torrent_tags: crate::torrents::Tags,
    /// Whether these filters are shown and applied.
    pub torrent_filters_open: bool,
    /// Show whether Torbox already has each torrent of a search.
    pub check_cached: bool,
    /// Words that hide a result, separated by commas or semicolons.
    pub excluded_words: String,
    /// Continue the paused downloads when the app starts.
    pub resume_on_launch: bool,
    /// Look for a new version when the app starts.
    pub check_updates: bool,
    /// Install a new version found at start without asking.
    pub auto_update: bool,
    pub anilist_username: String,
}
impl Default for AppSettings {
    fn default() -> Self {
        Self {
            providers: PROVIDERS
                .iter()
                .map(|(id, _, _)| {
                    (
                        id.to_string(),
                        ProviderSettings {
                            enabled: true,
                            base_url: None,
                        },
                    )
                })
                .collect(),
            search_delay_ms: 350,
            sync_interval_seconds: 30,
            close_to_tray: false,
            minimize_to_tray: false,
            start_minimized: false,
            theme: "dark".into(),
            accent_color: "#3B82F6".into(),
            tray_icon: crate::tray_icons::TRAY_ICONS[0].id.into(),
            icon_pack: "tabler".into(),
            icon_type: "filled".into(),
            font: crate::fonts::DEFAULT.into(),
            download_folder: String::new(),
            max_concurrent: 3,
            delete_behavior: "ask".into(),
            torrent_sort: None,
            torrent_tags: Default::default(),
            torrent_filters_open: false,
            check_cached: true,
            excluded_words: String::new(),
            resume_on_launch: false,
            check_updates: true,
            auto_update: false,
            anilist_username: String::new(),
        }
    }
}

impl AppSettings {
    pub fn parse_accent(value: &str) -> Option<(u8, u8, u8)> {
        let value = value.strip_prefix('#')?;
        if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        Some((
            u8::from_str_radix(&value[0..2], 16).ok()?,
            u8::from_str_radix(&value[2..4], 16).ok()?,
            u8::from_str_radix(&value[4..6], 16).ok()?,
        ))
    }
    pub fn is_valid_theme(theme: &str) -> bool {
        matches!(theme, "system" | "light" | "dark")
    }
    /// Copy these preferences, but take the free text fields from `saved`.
    pub fn with_typed_values_from(&self, saved: &Self) -> Self {
        let mut next = self.clone();
        next.anilist_username.clone_from(&saved.anilist_username);
        next.excluded_words.clone_from(&saved.excluded_words);
        for (id, provider) in &mut next.providers {
            provider.base_url = saved
                .providers
                .get(id)
                .and_then(|provider| provider.base_url.clone());
        }
        next.sync_interval_seconds = saved.sync_interval_seconds;
        next.download_folder.clone_from(&saved.download_folder);
        next.max_concurrent = saved.max_concurrent;
        next
    }
    pub fn provider_enabled(&self, id: &str) -> bool {
        self.providers.get(id).is_none_or(|p| p.enabled)
    }
    pub fn provider_base(&self, id: &str) -> Result<String, String> {
        let default = PROVIDERS
            .iter()
            .find(|(key, _, _)| *key == id)
            .map(|(_, _, base)| *base)
            .ok_or("Unknown provider")?;
        let value = self
            .providers
            .get(id)
            .and_then(|p| p.base_url.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default);
        let url = url::Url::parse(value).map_err(|_| "Invalid provider URL")?;
        if !matches!(url.scheme(), "https" | "http")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Provider URL must be an HTTP(S) address without credentials".into());
        }
        Ok(value.trim_end_matches('/').to_owned())
    }
}
/// Settings and credentials are kept in AppData\Roaming\LTF\LTF MediaBox.
pub fn config_path() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("", "LTF", "LTF MediaBox")
        .and_then(|folders| {
            folders
                .config_dir()
                .parent()
                .map(|folder| folder.join("settings.json"))
        })
        .ok_or_else(|| "Cannot locate application settings".into())
}

/// Versions before 1.17 used a folder of its own for the settings.
fn take_over_old_file(path: &std::path::Path) -> Result<(), String> {
    let folder = path.with_file_name("config");
    let old = folder.join("settings.json");
    if path.exists() || !old.exists() {
        return Ok(());
    }
    std::fs::rename(&old, path).map_err(|_| "Cannot move the settings file")?;
    // Only removes the folder when nothing else is in it.
    let _ = std::fs::remove_dir(folder);
    Ok(())
}

pub fn validate_download_folder(value: &str) -> Result<(), &'static str> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Choose a download folder");
    }
    let path = std::path::Path::new(value);
    if !path.is_absolute() {
        return Err("The download folder must be an absolute path");
    }
    if path.exists() && !path.is_dir() {
        return Err("The download folder must be a directory");
    }
    Ok(())
}
/// Change a typed whole number by `step`, staying within the allowed range.
pub fn step(value: &str, step: i64, minimum: i64, maximum: i64) -> String {
    let current = value.trim().parse::<i64>().unwrap_or(minimum);
    current
        .saturating_add(step)
        .clamp(minimum, maximum)
        .to_string()
}
pub fn validate_intervals(
    search_delay: &str,
    sync_interval: &str,
) -> Result<(u64, u64), &'static str> {
    let search_delay = search_delay
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|value| *value <= 5000)
        .ok_or("Search delay must be between 0 and 5000 milliseconds")?;
    let sync_interval = sync_interval
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|value| *value >= 5)
        .ok_or("Cloud sync interval must be at least 5 seconds")?;
    Ok((search_delay, sync_interval))
}
pub fn load() -> Result<AppSettings, String> {
    load_from(&config_path()?)
}
pub fn load_from(path: &std::path::Path) -> Result<AppSettings, String> {
    take_over_old_file(path)?;
    if !path.exists() {
        return Ok(AppSettings::default());
    }
    let contents = std::fs::read_to_string(path).map_err(|_| "Cannot read settings")?;
    let mut settings: AppSettings =
        serde_json::from_str(&contents).map_err(|_| "Invalid settings file")?;
    // Sources that no longer exist.
    settings
        .providers
        .retain(|id, _| PROVIDERS.iter().any(|(known, _, _)| known == id));
    // Sources added since the file was written start enabled.
    for (id, _, _) in PROVIDERS {
        settings
            .providers
            .entry(id.to_owned())
            .or_insert(ProviderSettings {
                enabled: true,
                base_url: None,
            });
    }
    Ok(settings)
}
pub fn save(settings: &AppSettings) -> Result<(), String> {
    let path = config_path()?;
    std::fs::create_dir_all(path.parent().ok_or("Invalid settings path")?)
        .map_err(|_| "Cannot create settings directory")?;
    let data = serde_json::to_vec_pretty(settings).map_err(|_| "Cannot serialize settings")?;
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite)
        .write(|file| std::io::Write::write_all(file, &data))
        .map_err(|_| "Cannot save settings".into())
}
