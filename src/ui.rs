use ltf_mediabox::seasons::Season;
use ltf_mediabox::{
    anilist,
    catalog::{self, Title},
    credentials::{self, Credentials},
    discover::{self, SearchGeneration},
    queue::{self, QueueRecord},
    refract,
    selection::Selection,
    settings::{self, AppSettings, ProviderSettings},
    torbox::{self, CloudItem, CloudKey, CloudSelection},
    torrents::{self, Torrent},
    transfer::{self, Control, State},
};
use std::path::PathBuf;
use windows_reactor::*;

// Generated: every library has the same icons, not all of them in use.
#[allow(dead_code)]
mod icon_data;
mod icons;
mod picker;
mod views;
mod widgets;

use views::ALL_TITLES as ALL_STATUSES;

use icons::Icon;

const TORRENT_PAGE: usize = 100;
/// Start of the text carried by a dragged anime, followed by its id.
/// Followed by the kind and id of the title, see `refract::key`.
const DRAGGED_TITLE: &str = "ltf-mediabox-title:";
/// The same for a dragged download, see `Download::group`.
const DRAGGED_DOWNLOAD: &str = "ltf-mediabox-download:";
/// Time between checks for changes while the Torbox page is on screen.
const LIVE_CHECK: std::time::Duration = std::time::Duration::from_secs(2);
const ANILIST_REDIRECT: &str = "https://anilist.co/api/v2/oauth/pin";

#[derive(Clone)]
struct Download {
    name: String,
    path: PathBuf,
    control: Control,
    record: QueueRecord,
    worker_started: bool,
}

impl Download {
    /// Identifies the list entry: a pack with all its files, or one file.
    fn group(&self) -> String {
        match &self.record.pack {
            Some(pack) => pack.id.clone(),
            None => format!("file-{}", self.control.id()),
        }
    }

    fn is_finished(&self) -> bool {
        matches!(self.control.state(), State::Completed | State::Cancelled)
    }
}

/// Move a list entry to the place of another one. The order of the list is the
/// priority of the downloads.
fn move_download(downloads: &mut Vec<Download>, moved: &str, target: &str) -> bool {
    let position =
        |list: &[Download], id: &str| list.iter().position(|download| download.group() == id);
    let (Some(from), Some(to)) = (position(downloads, moved), position(downloads, target)) else {
        return false;
    };
    if from == to {
        return false;
    }
    let (entry, mut rest): (Vec<_>, Vec<_>) = std::mem::take(downloads)
        .into_iter()
        .partition(|download| download.group() == moved);
    let place = if from < to {
        rest.iter()
            .rposition(|download| download.group() == target)
            .map(|last| last + 1)
    } else {
        position(&rest, target)
    };
    let place = place.unwrap_or(rest.len());
    rest.splice(place..place, entry);
    *downloads = rest;
    true
}

/// Input of the dialog that adds a download to Torbox.
#[derive(Default)]
struct AddForm {
    open: bool,
    files: Vec<PathBuf>,
    /// Something is being dragged over the field for files.
    drag: bool,
    /// Magnets and web links, one per line.
    link: String,
    password: String,
    error: String,
}

impl AddForm {
    fn take_files(&mut self, paths: Vec<PathBuf>) {
        self.error.clear();
        for path in paths {
            match torrents::read_torrent_file(&path) {
                Ok(_) if !self.files.contains(&path) => self.files.push(path),
                Ok(_) => {}
                Err(error) => self.error = error,
            }
        }
    }

    /// The lines of the field that are not empty.
    fn entries(&self) -> Vec<&str> {
        // The text box ends its lines with a carriage return alone.
        self.link
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    }

    /// Some line is a web link, which can have a password.
    fn has_web_link(&self) -> bool {
        self.entries()
            .iter()
            .any(|entry| !torbox::is_magnet_entry(entry))
    }

    /// The first line that cannot be added, with its number and the reason.
    fn first_problem(&self) -> Option<(usize, &'static str)> {
        self.entries()
            .iter()
            .enumerate()
            .find_map(|(index, entry)| {
                if torbox::is_magnet_entry(entry) {
                    (!torrents::valid_magnet(entry)).then_some("the magnet link is incomplete")
                } else {
                    (!torbox::valid_link(entry))
                        .then_some("enter a magnet, or a link that starts with https://")
                }
                .map(|reason| (index + 1, reason))
            })
    }

    fn is_ready(&self) -> bool {
        !self.files.is_empty() || (!self.entries().is_empty() && self.first_problem().is_none())
    }

    fn download(&self) -> Result<torbox::NewDownload, String> {
        // Chosen files come first; the field is hidden while there are any.
        Ok(if !self.files.is_empty() {
            torbox::NewDownload::Torrents(
                self.files
                    .iter()
                    .map(|path| {
                        let name = path.file_name().unwrap_or_default();
                        Ok((
                            name.to_string_lossy().into_owned(),
                            torrents::read_torrent_file(path)?,
                        ))
                    })
                    .collect::<Result<_, String>>()?,
            )
        } else {
            torbox::NewDownload::Links {
                entries: self.entries().into_iter().map(str::to_owned).collect(),
                password: self.password.clone(),
            }
        })
    }
}

/// Kind of the title a `refract::key` names.
fn kind_of_key(key: &str) -> String {
    key.split('/').next().unwrap_or_default().to_owned()
}

fn find_download_index(downloads: &[Download], control: &Control) -> Option<usize> {
    downloads
        .iter()
        .position(|download| download.control.is_same(control))
}

fn has_destination_conflict(downloads: &[Download], control: &Control) -> bool {
    let Some(index) = find_download_index(downloads, control) else {
        return false;
    };
    let destination = downloads[index].path.to_string_lossy().to_lowercase();
    downloads.iter().enumerate().any(|(other_index, other)| {
        other_index != index
            && matches!(
                other.control.state(),
                State::Queued | State::Running | State::Paused
            )
            && other.path.to_string_lossy().to_lowercase() == destination
    })
}

fn grouped_downloads(downloads: &[Download]) -> Vec<Vec<&Download>> {
    let mut groups: Vec<Vec<&Download>> = Vec::new();
    let mut indices = std::collections::BTreeMap::<&str, usize>::new();
    for download in downloads {
        if let Some(pack) = &download.record.pack {
            let index = *indices.entry(&pack.id).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[index].push(download);
        } else {
            groups.push(vec![download]);
        }
    }
    groups
}

fn start_download_worker(record: QueueRecord, key: String, control: Control) {
    transfer::enqueue(&control);
    std::thread::spawn(move || {
        transfer::download_with_resolver_and_size(
            || torbox::download_url(&key, &record.item, &record.file),
            PathBuf::from(&record.destination),
            control,
            Some(record.file.size),
        );
    });
}

fn configured_accent(preferences: &AppSettings) -> Color {
    let (r, g, b) = AppSettings::parse_accent(&preferences.accent_color).unwrap_or((59, 130, 246));
    Color::rgb(r, g, b)
}

fn catalog_status(batch: &discover::CatalogBatch, found: String, searching: bool) -> String {
    let mut message = found;
    if !batch.errors.is_empty() {
        message.push_str(&format!(
            " · Some catalogs unavailable: {}",
            batch.errors.join(" · ")
        ));
    }
    if searching {
        message.push_str(&format!(
            " · Searching ({}/3 catalogs checked)",
            batch.completed
        ));
    }
    message
}

#[derive(Clone)]
pub struct CloudTarget {
    key: CloudKey,
    account_revision: u64,
}

#[derive(Default)]
struct PageMessages(std::collections::BTreeMap<&'static str, String>);

/// Parts of a series and when they were loaded.
type Series = (std::time::Instant, std::rc::Rc<Vec<Season>>);
/// New seasons are rare, but the app may stay open for days.
const SEASONS_INTERVAL: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// The sources of English dubs change a few times a day.
const DUBS_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3 * 60 * 60);
const DUBS_RETRY: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// A message and when it was first seen on screen.
#[derive(Default)]
struct Seen(Option<(String, std::time::Instant)>);

impl Seen {
    /// Whether this message has been on screen long enough to go away. Work
    /// in progress ends with an ellipsis and stays until it is done.
    fn is_over(&mut self, page: &str, message: &str, now: std::time::Instant) -> bool {
        if message.is_empty() || message.ends_with('…') || message.ends_with("...") {
            self.0 = None;
            return false;
        }
        let shown = format!("{page}\n{message}");
        match &self.0 {
            Some((known, since)) if *known == shown => {
                // Long messages take longer to read.
                let seconds = if message.chars().count() > 70 { 8 } else { 4 };
                now.duration_since(*since) >= std::time::Duration::from_secs(seconds)
            }
            _ => {
                self.0 = Some((shown, now));
                false
            }
        }
    }
}

const RETRYING_ONE: &str = "Retrying download";
const RETRYING_PACK: &str = "Retrying failed files";

impl PageMessages {
    fn set(&mut self, page: &'static str, message: impl Into<String>) {
        self.0.insert(page, message.into());
    }

    fn get(&self, page: &'static str) -> String {
        self.0.get(page).cloned().unwrap_or_default()
    }

    fn publish(
        &mut self,
        current_page: &'static str,
        visible: &mut String,
        target_page: &'static str,
        message: String,
    ) {
        self.set(target_page, message.clone());
        if current_page == target_page {
            *visible = message;
        }
    }

    fn switch(
        &mut self,
        current_page: &'static str,
        visible: &str,
        target_page: &'static str,
    ) -> String {
        self.set(current_page, visible);
        self.get(target_page)
    }
}

/// Popular titles of one kind, loaded page by page.
struct ExploreList {
    titles: Vec<Title>,
    next_page: u64,
    more: bool,
    loading: bool,
    error: Option<String>,
    /// Pages in a row that brought nothing new.
    empty_pages: u32,
}

impl Default for ExploreList {
    fn default() -> Self {
        Self {
            titles: Vec::new(),
            next_page: 1,
            more: true,
            loading: false,
            error: None,
            empty_pages: 0,
        }
    }
}

impl ExploreList {
    fn add(&mut self, page: discover::Page) {
        let known = self
            .titles
            .iter()
            .map(|title| title.id.clone())
            .collect::<std::collections::HashSet<_>>();
        let before = self.titles.len();
        self.titles.extend(
            page.titles
                .into_iter()
                .filter(|title| !known.contains(&title.id)),
        );
        self.empty_pages = if self.titles.len() == before {
            self.empty_pages + 1
        } else {
            0
        };
        self.next_page += 1;
        // Strict filters could otherwise search a catalog without end.
        self.more = page.more && self.empty_pages < 5;
    }
}

/// Title page that stays open while another page is on screen.
#[derive(Default)]
struct OpenTitle {
    title: Option<Title>,
    view: u64,
    generation: u64,
    progress: Option<std::sync::mpsc::Receiver<torrents::SearchBatch>>,
    torrents: Vec<Torrent>,
    seadex: Option<ltf_mediabox::seadex::Entry>,
    query: String,
    text: String,
    limit: usize,
    multi_select: bool,
    selection: Selection<String>,
    anchor: Option<String>,
}

/// Connection test of a service in Settings.
struct IntegrationTest {
    /// Values it was made with, see `integration_values`.
    tested: String,
    /// Missing while it is running.
    result: Option<Result<String, String>>,
}

/// Last known state of a torrent source.
struct ProviderState {
    error: Option<String>,
    /// Answer time of an explicit check.
    millis: Option<u64>,
}

/// Status change that AniList has not confirmed yet.
struct PendingStatus {
    previous: Option<String>,
    status: &'static str,
}

#[derive(Clone)]
pub enum Message {
    Nothing,
    Navigate(&'static str),
    Back,
    ScrollEnd(String),
    Scrolled((String, f64)),
    OpenExplore(&'static str),
    ExploreMore,
    ExploreDone(u64, &'static str, Result<discover::Page, String>),
    NavSelection(Option<String>),
    PaneChanged(bool),
    WindowResized(WindowSize),
    SettingsTabSelected(&'static str),
    OpenSettings(&'static str),
    ProviderEnabled(&'static str, bool),
    ProviderUrl(&'static str, String),
    SetSearchDelay(u64),
    SetTheme(&'static str),
    SetAccent(Color),
    OpenColorPicker,
    /// The color picker was closed, with a color if one was applied.
    ColorPicked(Option<Color>),
    SetFont(&'static str),
    SetIconLibrary(&'static str),
    SetIconType(&'static str),
    /// Instructions of the service with this name.
    ShowHelp(Option<&'static str>),
    AppearanceTick(Option<Color>),
    SetCloseToTray(bool),
    SetMinimizeToTray(bool),
    SetStartWithWindows(bool),
    SetStartMinimized(bool),
    SetTrayIcon(&'static str),
    InitializeTray,
    OpenDataFolder,
    ResetPreferences,
    ResetDialogClosed(ContentDialogResult),
    ClearCache,
    ExportData,
    SetCheckUpdates(bool),
    SetAutoUpdate(bool),
    CheckUpdates,
    /// Whether it was asked from Settings, and what GitHub has.
    UpdateChecked(bool, Result<Option<ltf_mediabox::update::Release>, String>),
    /// Whether it was asked for by hand.
    InstallUpdate(bool),
    UpdateReady(bool, Result<PathBuf, String>),
    DataPassword(String),
    DataPasswordConfirm(String),
    ExportDialogClosed(ContentDialogResult),
    ExportDone(Result<Option<PathBuf>, String>),
    ImportData,
    ImportPicked(Option<PathBuf>),
    ImportDialogClosed(ContentDialogResult),
    ImportOpened(Result<std::sync::Arc<ltf_mediabox::backup::Bundle>, String>),
    DeleteBehavior(&'static str),
    StepSyncInterval(i64),
    StepConcurrency(i64),
    ColorScheme(bool),
    FilterKind(Option<usize>),
    FilterGenre(Option<usize>),
    FilterYear(Option<usize>),
    ResetFilters,
    SyncInterval(String),
    CloudTick,
    LiveTick,
    DubsDone(ltf_mediabox::dubs::Dubs),
    SeasonsDone(Vec<Season>),
    ShowAllSeasons(bool),
    CloudChecked(u64, Result<torbox::CloudCheck, String>),
    Query(String),
    SearchDue(u64, String),
    SearchPoll(u64),
    SearchDone(u64, discover::CatalogBatch),
    LoadPopular,
    PopularDone(u64, &'static str, Result<discover::Page, String>),
    OpenTitlePage(Title),
    SelectMedia(Title),
    TorrentPoll(u64),
    SeaDexDone(u64, Option<ltf_mediabox::seadex::Entry>),
    TorrentDone(u64, Result<torrents::SearchBatch, String>),
    SortTorrents(torrents::SortColumn),
    ShowMoreTorrents,
    OpenMagnet(Torrent),
    CopyMagnet(Torrent),
    /// Page of a release on one source.
    OpenSourcePage(String),
    AddTorrent(Torrent),
    TorrentText(String),
    ToggleTag(torrents::Tag),
    ShowTorrentFilters(bool),
    FadeInFilterButtons,
    ApplyTorrentTags(u64),
    ClearTorrentFilter,
    SearchTorrents(String),
    SetCheckCached(bool),
    ExcludedWords(String),
    SetResumeOnLaunch(bool),
    /// Ask before removing a title from AniList or Refract.
    AskRemove(Title),
    RemoveDialogClosed(ContentDialogResult),
    /// Whether it was an anime, the key of the title, the title as it was, and
    /// the answer.
    ListRemoved(bool, String, Title, Result<(), String>),
    CachedChecked(
        Vec<String>,
        Result<std::collections::HashMap<String, u64>, String>,
    ),
    RefreshTorrents,
    TorrentMultiSelect(bool),
    ClickTorrent(String),
    SelectAllTorrents,
    ToggleAllTorrents,
    DeselectAllTorrents,
    CopySelectedTorrents,
    AddSelectedTorrents,
    ActionDone(&'static str, Result<String, String>),
    LoadCloud,
    CloudQuery(String),
    ShowAddDownload,
    AddLink(String),
    AddPassword(String),
    PickTorrentFiles,
    TorrentFilesPicked(Vec<PathBuf>),
    AddDrag(bool),
    AddDropped(DroppedData),
    RemoveTorrentFile(PathBuf),
    AddClosed(ContentDialogResult),
    Added(u64, Result<String, String>),
    SitesLoaded(Vec<torbox::Site>),
    CloudDone(Result<torbox::CloudListing, String>),
    SelectCloud(CloudTarget),
    CheckCloud(CloudTarget, bool),
    MultiSelect(bool),
    SelectAllCloud,
    ToggleAllCloud,
    DeselectAllCloud,
    DownloadSelectedCloud,
    DeleteSelectedCloud,
    DeleteSelectedDialogClosed(ContentDialogResult),
    BulkDeleteDone(u64, Vec<String>),
    DownloadPack(CloudTarget),
    DeleteCloud(CloudTarget),
    DeleteDialogClosed(ContentDialogResult),
    CloudDeleted(u64, CloudKey, Result<(), String>),
    DownloadFile(CloudTarget, u64),
    DownloadReady(u64, Result<Vec<QueueRecord>, String>),
    LoadLibrary,
    LoadRefract,
    RefractDone(u64, Result<Vec<refract::Entry>, String>),
    RefractFilter(&'static str),
    /// Title key and the Refract id it got, or why it failed.
    RefractSaved(String, Result<String, String>),
    /// Keys that were looked up, and what was found.
    RefractDetails(Vec<String>, Vec<(String, refract::Details)>),
    InputRefract(String),
    CheckProviders,
    ProvidersChecked(Vec<(String, Result<u64, String>)>),
    LibraryFilter(&'static str),
    DragOverTab(&'static str, bool),
    DropOnTab(&'static str, DroppedData),
    StatusSaved(String, Result<(), String>),
    SetListStatus(Title, &'static str),
    TestIntegration(&'static str),
    IntegrationTested(&'static str, String, Result<String, String>),
    LibraryDone(u64, Result<Vec<Title>, String>),
    InputKey(String),
    InputTmdb(String),
    InputAnilist(String),
    InputAnilistUsername(String),
    InputClientId(String),
    InputFolder(String),
    BrowseFolder,
    FolderSelected(Option<PathBuf>),
    InputConcurrency(String),
    /// Save the typed settings, unless they changed again since.
    SaveTyped(u64),
    OpenAniListAuth,
    OpenSite(&'static str),
    CopyAniListRedirect,
    RegisterMagnet,
    Tick,
    Pause(Control),
    Resume(Control),
    Retry(Control),
    Cancel(Control),
    OpenFolder,
    OpenDownloadFolder(Control),
    TogglePack(String),
    PausePack(Vec<Control>),
    ResumePack(Vec<Control>),
    CancelPack(Vec<Control>),
    RetryPack(Vec<Control>),
    OpenPackFolder(String),
    BindAccounts(Vec<Control>),
    RequestRebindAccounts(Vec<Control>),
    RebindDialogClosed(ContentDialogResult),
    PauseAll,
    ResumeAll,
    ClearCompleted,
    DownloadQuery(String),
    DragOverDownload(String, bool),
    DropOnDownload(String, DroppedData),
}

pub struct MediaBox {
    page: &'static str,
    query: String,
    pane_open: bool,
    filters: discover::Filters,
    filter_years: Vec<u64>,
    popular_generation: u64,
    window_width: f64,
    window_height: f64,
    settings_tab: &'static str,
    preferences: AppSettings,
    /// Last version written to disk, without values that are still being typed.
    saved_preferences: AppSettings,
    /// Keys as last saved, to tell which ones changed.
    saved_keys: Credentials,
    /// Counts edits of typed settings; only the last one is saved.
    typed_generation: u64,
    /// A typed setting that could not be saved, shown until it is fixed.
    typed_error: Option<String>,
    accent_changed: bool,
    preferences_writable: bool,
    /// Color the picker was opened with.
    color_pick: Option<(u8, u8, u8)>,
    help: Option<&'static str>,
    high_contrast_color: Option<Color>,
    generation: SearchGeneration,
    title_progress: Option<std::sync::mpsc::Receiver<discover::CatalogBatch>>,
    searching_titles: bool,
    /// Search shown on the open title page; 0 for none.
    torrent_generation: u64,
    last_torrent_generation: u64,
    torrent_progress: Option<std::sync::mpsc::Receiver<torrents::SearchBatch>>,
    /// SeaDex entry of the anime open on this page.
    seadex: Option<ltf_mediabox::seadex::Entry>,
    /// Popular titles by kind; missing while they are loading.
    popular: std::collections::BTreeMap<&'static str, Result<Vec<Title>, String>>,
    /// Kind whose popular titles fill the Discover page.
    explore: Option<&'static str>,
    /// Counts visits, so a new one starts at the top.
    explore_view: u64,
    explore_lists: std::collections::BTreeMap<&'static str, ExploreList>,
    status: String,
    page_messages: PageMessages,
    library_generation: u64,
    loading_library: bool,
    titles: Vec<Title>,
    my_titles: Vec<Title>,
    /// English dubs of anime, and when to look at them again.
    dubs: ltf_mediabox::dubs::Dubs,
    dubs_after: std::time::Instant,
    /// Series of the anime opened so far, by the id of each of their parts.
    seasons: std::collections::HashMap<String, Series>,
    /// Whether long series are shown completely.
    all_seasons: bool,
    library_filter: &'static str,
    /// Status tab under the anime being dragged.
    drag_tab: Option<&'static str>,
    pending_status: std::collections::BTreeMap<String, PendingStatus>,
    library_loaded: bool,
    /// Anime and message shown beside its status on the title page.
    list_note: Option<(String, String)>,
    /// Counts status changes that were not made.
    list_reverts: u64,
    /// Last reported scroll position of each page.
    scrolled: std::collections::HashMap<String, f64>,
    /// Neither minimized nor in the tray, as of the last `LiveTick`.
    window_shown: bool,
    start_with_windows: bool,
    /// The window still has to leave the taskbar after a minimized start.
    hide_at_start: bool,
    integration_tests: std::collections::BTreeMap<&'static str, IntegrationTest>,
    torrents: Vec<Torrent>,
    /// Whether Torbox has a torrent, by info hash, and when it was asked.
    cached: std::collections::HashMap<String, (bool, std::time::Instant)>,
    /// Real sizes Torbox gave for cached torrents, by info hash.
    cached_sizes: std::collections::HashMap<String, u64>,
    /// Hashes being checked right now.
    cached_pending: std::collections::HashSet<String>,
    /// No checks before this time, after Torbox reported its limit.
    cached_pause: Option<std::time::Instant>,
    /// What the providers were asked for last.
    torrent_query: String,
    provider_health: std::collections::BTreeMap<String, ProviderState>,
    providers_checking: bool,
    providers_checked: Option<std::time::Instant>,
    torrent_text: String,
    /// Language filters in effect. They follow the buttons after the table has
    /// faded, so rows do not change while they are fully visible.
    applied_tags: torrents::Tags,
    filter_generation: u64,
    table_faded: bool,
    /// False for a moment after the buttons appear, so they can fade in.
    filter_buttons_shown: bool,
    torrent_multi_select: bool,
    /// Info hashes of the selected torrents.
    torrent_selection: Selection<String>,
    torrent_anchor: Option<String>,
    torrent_limit: usize,
    selected: Option<Title>,
    /// Counts opened titles, to tell two visits of the same one apart.
    title_view: u64,
    last_title_view: u64,
    open_titles: std::collections::BTreeMap<&'static str, OpenTitle>,
    cloud: Vec<CloudItem>,
    cloud_refresh: torbox::RefreshCoordinator,
    /// A refresh the user asked for, the only kind shown on the button.
    cloud_refresh_manual: bool,
    cloud_checking: bool,
    cloud_check_count: u64,
    cloud_check_after: std::time::Instant,
    cloud_check_failed: bool,
    /// Deleted items and how long Torbox may still report them.
    cloud_deleted: std::collections::BTreeMap<CloudKey, std::time::Instant>,
    cloud_cache_writable: bool,
    cloud_query: String,
    add: AddForm,
    adding: bool,
    /// Websites from which Torbox can download, loaded with the dialog.
    sites: Vec<torbox::Site>,
    expanded_cloud: std::collections::BTreeSet<CloudKey>,
    cloud_account_revision: u64,
    multi_select: bool,
    cloud_selection: CloudSelection,
    /// Item clicked last in multi select, where a Shift range starts.
    selection_anchor: Option<CloudKey>,
    is_dark: bool,
    confirm_delete_selected: bool,
    confirm_reset_preferences: bool,
    /// Newer version on GitHub, once a check found one.
    update: Option<ltf_mediabox::update::Release>,
    /// A check or a download of an update is running.
    update_busy: bool,
    /// Result of the last update check, shown in Settings.
    update_note: String,
    /// Install the found update as soon as no download is running.
    install_when_idle: bool,
    /// The window still has to come forward after a restart made by hand.
    front_at_start: bool,
    /// How long the status and the note beside the list have been shown.
    status_seen: Seen,
    note_seen: Seen,
    /// Messages about something that still applies, such as a missing key or
    /// a list that could not be loaded. They stay until something replaces them.
    lasting: std::collections::BTreeSet<String>,
    /// Downloads started again with Retry, while the status says so.
    retrying: Vec<Control>,
    /// The password dialog of an export is open.
    export_dialog: bool,
    /// File chosen for an import, while its password is asked.
    import_file: Option<PathBuf>,
    data_password: String,
    data_password_confirm: String,
    /// Title waiting for the confirmation of its removal from its list.
    confirm_remove: Option<Title>,
    torbox_key: String,
    torbox_fingerprint: Option<String>,
    tmdb_key: String,
    refract_key: String,
    /// Series and movies of the Refract library.
    refract_titles: Vec<Title>,
    /// Refract's ids by `refract::key`.
    refract_ids: std::collections::HashMap<String, String>,
    /// Shown status on the Shows and the Movies page.
    show_filter: &'static str,
    movie_filter: &'static str,
    refract_loaded: bool,
    loading_refract: bool,
    refract_generation: u64,
    refract_pending: std::collections::BTreeMap<String, PendingStatus>,
    refract_details: std::collections::HashMap<String, refract::Details>,
    /// Titles TheMovieDB could not be asked about in this session.
    details_failed: std::collections::HashSet<String>,
    resolving_details: bool,
    anilist_token: String,
    anilist_client_id: String,
    folder: String,
    concurrency: String,
    sync_interval_input: String,
    /// Ordered by priority.
    downloads: Vec<Download>,
    download_query: String,
    /// Entry under the download being dragged.
    drag_download: Option<String>,
    /// Last version of the queue written to disk.
    saved_queue: std::cell::RefCell<String>,
    expanded_packs: std::collections::BTreeSet<String>,
    pending_rebind: Vec<Control>,
    pending_rebind_fingerprint: Option<String>,
    queue_tick: queue::TickScheduler,
    queue_writable: bool,
    confirm_delete: Option<CloudKey>,
}

/// The Downloads folder of the Windows user.
fn default_download_folder() -> String {
    directories::UserDirs::new()
        .and_then(|folders| {
            folders
                .download_dir()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|path| path.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

fn apply_font(id: &str) -> Result<(), String> {
    let font = ltf_mediabox::fonts::find(id);
    crate::accent::set_font(font.source()?.as_deref())?;
    ltf_mediabox::layout::set_text_scale(font.width);
    Ok(())
}

impl Component for MediaBox {
    type Input = ();
    type Message = Message;
    fn create(_: &(), ctx: &ComponentContext<Self>) -> Self {
        let loaded_preferences = settings::load();
        let preferences_writable = loaded_preferences.is_ok();
        let preferences_error = loaded_preferences.as_ref().err().cloned();
        let mut preferences = loaded_preferences.unwrap_or_default();
        let loaded_credentials = if preferences_writable {
            credentials::load(&mut preferences)
        } else {
            credentials::path()
                .and_then(|path| credentials::load_from(&path))
                .map(Option::unwrap_or_default)
        };
        let credentials_error = loaded_credentials.as_ref().err().cloned();
        let keys = loaded_credentials.unwrap_or_default();
        let saved_keys = keys.clone();
        let folder = if preferences.download_folder.is_empty() {
            default_download_folder()
        } else {
            preferences.download_folder.clone()
        };
        let key = keys.tmdb;
        let font_error = apply_font(&preferences.font).err();
        set_font_previews(ltf_mediabox::fonts::previews());
        let high_contrast_color = crate::accent::high_contrast_color();
        let accent_error = crate::accent::set_accent(
            high_contrast_color.unwrap_or_else(|| configured_accent(&preferences)),
        )
        .err();
        let loaded_sync_interval = preferences.sync_interval_seconds.to_string();
        let concurrency = preferences.max_concurrent.clamp(1, 20);
        let _ = transfer::set_max_concurrent(concurrency);
        let key_for_queue = keys.torbox;
        let torbox_fingerprint = torbox::account_fingerprint(&key_for_queue).ok();
        let loaded_cloud = if key_for_queue.trim().is_empty() {
            Ok(Vec::new())
        } else {
            torbox::account_cache_path(&key_for_queue)
                .and_then(|path| torbox::load_cache_from(&path))
        };
        let cloud_cache_writable = loaded_cloud.is_ok();
        let cloud_cache_error = loaded_cloud.as_ref().err().cloned();
        let cloud = loaded_cloud.unwrap_or_default();
        let restored = queue::path().and_then(|path| queue::load_from(&path));
        let restore_error = restored.as_ref().err().cloned();
        let mut downloads = Vec::new();
        for record in restored.unwrap_or_default() {
            let control = queue::restored_control(&record);
            downloads.push(Download {
                name: record.file.name.clone(),
                path: PathBuf::from(&record.destination),
                control,
                record,
                worker_started: false,
            });
        }
        let mut queue_tick = queue::TickScheduler::default();
        if preferences.resume_on_launch && !downloads.is_empty() {
            // Shortly after start, as "Resume all" would.
            ctx.spawn_background(|_| {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                Message::ResumeAll
            });
        }
        if !downloads.is_empty() && queue_tick.request() {
            ctx.spawn_background(|_| {
                std::thread::sleep(std::time::Duration::from_secs(1));
                Message::Tick
            });
        }
        ctx.spawn_background(|_| {
            std::thread::sleep(std::time::Duration::from_secs(3));
            Message::AppearanceTick(crate::accent::high_contrast_color())
        });
        let asked_restart = ltf_mediabox::startup::asked_restart(std::env::args());
        let minimized = preferences.start_minimized && !asked_restart;
        if minimized {
            start_minimized();
        }
        ltf_mediabox::startup::update();
        ltf_mediabox::magnet_handler::update();
        if preferences.check_updates {
            // After the start, so it never slows it down.
            ctx.spawn_background(|_| {
                std::thread::sleep(std::time::Duration::from_secs(5));
                Message::UpdateChecked(false, ltf_mediabox::update::check())
            });
        }
        let tray_delay = if minimized || asked_restart {
            300
        } else {
            1500
        };
        ctx.spawn_background(move |_| {
            std::thread::sleep(std::time::Duration::from_millis(tray_delay));
            Message::InitializeTray
        });
        if let Some(magnet) = std::env::args()
            .skip(1)
            .find(|arg| arg.starts_with("magnet:"))
        {
            let key = key_for_queue.clone();
            ctx.spawn_background(move |_| {
                Message::Added(
                    0,
                    torbox::add(&key, &magnet).map(|()| "Added to Torbox".into()),
                )
            });
        }
        let sync_interval = preferences.sync_interval_seconds.max(5);
        ctx.spawn_background(move |_| {
            std::thread::sleep(std::time::Duration::from_secs(sync_interval));
            Message::CloudTick
        });
        ctx.spawn_background(|_| {
            std::thread::sleep(LIVE_CHECK);
            Message::LiveTick
        });
        load_popular(ctx, 0, discover::Filters::default(), &key);
        if !keys.refract.trim().is_empty() {
            ctx.spawn_background(|_| {
                std::thread::sleep(std::time::Duration::from_secs(2));
                Message::LoadRefract
            });
        }
        icons::select(&preferences.icon_pack, &preferences.icon_type);
        let queue_writable = restore_error.is_none();
        Self {
            page: "Discover",
            query: String::new(),
            pane_open: false,
            filters: discover::Filters::default(),
            filter_years: discover::filter_years(),
            popular_generation: 0,
            window_width: 1150.0,
            window_height: 760.0,
            settings_tab: "General",
            saved_preferences: preferences.clone(),
            saved_keys,
            typed_generation: 0,
            typed_error: None,
            accent_changed: false,
            sync_interval_input: loaded_sync_interval,
            preferences_writable,
            color_pick: None,
            help: None,
            high_contrast_color,
            generation: SearchGeneration::default(),
            title_progress: None,
            searching_titles: false,
            torrent_generation: 0,
            last_torrent_generation: 0,
            torrent_progress: None,
            seadex: None,
            popular: Default::default(),
            explore: None,
            explore_view: 0,
            explore_lists: Default::default(),
            status: restore_error
                .or(preferences_error)
                .or(cloud_cache_error)
                .or(accent_error)
                .or(credentials_error)
                .or(font_error)
                .unwrap_or_default(),
            page_messages: PageMessages::default(),
            library_generation: 0,
            loading_library: false,
            titles: vec![],
            my_titles: vec![],
            dubs: Default::default(),
            dubs_after: std::time::Instant::now(),
            seasons: Default::default(),
            all_seasons: false,
            library_filter: "CURRENT",
            drag_tab: None,
            pending_status: Default::default(),
            library_loaded: false,
            list_note: None,
            list_reverts: 0,
            scrolled: Default::default(),
            window_shown: true,
            start_with_windows: ltf_mediabox::startup::is_enabled(),
            hide_at_start: minimized && preferences.minimize_to_tray,
            front_at_start: asked_restart,
            retrying: Vec::new(),
            status_seen: Seen::default(),
            note_seen: Seen::default(),
            lasting: Default::default(),
            integration_tests: Default::default(),
            torrents: vec![],
            torrent_query: String::new(),
            cached: Default::default(),
            cached_sizes: Default::default(),
            cached_pending: Default::default(),
            cached_pause: None,
            provider_health: Default::default(),
            providers_checking: false,
            providers_checked: None,
            torrent_text: String::new(),
            applied_tags: if preferences.torrent_filters_open {
                preferences.torrent_tags
            } else {
                Default::default()
            },
            filter_generation: 0,
            table_faded: false,
            filter_buttons_shown: true,
            preferences,
            torrent_multi_select: false,
            torrent_selection: Selection::default(),
            torrent_anchor: None,
            torrent_limit: TORRENT_PAGE,
            selected: None,
            title_view: 0,
            last_title_view: 0,
            open_titles: Default::default(),
            cloud,
            cloud_refresh: torbox::RefreshCoordinator::default(),
            cloud_refresh_manual: false,
            cloud_checking: false,
            cloud_check_count: 0,
            cloud_check_after: std::time::Instant::now(),
            cloud_check_failed: false,
            cloud_deleted: Default::default(),
            cloud_cache_writable,
            cloud_query: String::new(),
            add: AddForm::default(),
            adding: false,
            sites: Vec::new(),
            expanded_cloud: Default::default(),
            cloud_account_revision: 0,
            multi_select: false,
            cloud_selection: CloudSelection::default(),
            selection_anchor: None,
            is_dark: true,
            confirm_delete_selected: false,
            confirm_reset_preferences: false,
            export_dialog: false,
            update: None,
            update_busy: false,
            update_note: String::new(),
            install_when_idle: false,
            import_file: None,
            data_password: String::new(),
            data_password_confirm: String::new(),
            confirm_remove: None,
            torbox_key: key_for_queue,
            torbox_fingerprint,
            tmdb_key: key,
            refract_key: keys.refract.clone(),
            refract_titles: Vec::new(),
            refract_ids: Default::default(),
            show_filter: "in_progress",
            movie_filter: "planned",
            refract_loaded: false,
            loading_refract: false,
            refract_generation: 0,
            refract_pending: Default::default(),
            refract_details: refract::load_details(),
            details_failed: Default::default(),
            resolving_details: false,
            anilist_token: keys.anilist,
            anilist_client_id: keys.anilist_client_id,
            folder,
            concurrency: concurrency.to_string(),
            downloads,
            download_query: String::new(),
            drag_download: None,
            saved_queue: Default::default(),
            expanded_packs: Default::default(),
            pending_rebind: Vec::new(),
            pending_rebind_fingerprint: None,
            queue_tick,
            queue_writable,
            confirm_delete: None,
        }
    }
    fn update(&mut self, msg: Message, ctx: &ComponentContext<Self>) {
        // Typed settings are saved by themselves, shortly after the last edit.
        if matches!(
            msg,
            Message::ExcludedWords(_)
                | Message::ProviderUrl(..)
                | Message::StepSyncInterval(_)
                | Message::StepConcurrency(_)
                | Message::SyncInterval(_)
                | Message::InputRefract(_)
                | Message::InputKey(_)
                | Message::InputTmdb(_)
                | Message::InputAnilist(_)
                | Message::InputAnilistUsername(_)
                | Message::InputClientId(_)
                | Message::InputFolder(_)
                | Message::FolderSelected(Some(_))
                | Message::InputConcurrency(_)
        ) {
            self.typed_generation = self.typed_generation.wrapping_add(1);
            let generation = self.typed_generation;
            ctx.spawn_background(move |_| {
                std::thread::sleep(std::time::Duration::from_millis(800));
                Message::SaveTyped(generation)
            });
        }
        // Results for a title page that is open on another page.
        if let Message::TorrentPoll(generation)
        | Message::TorrentDone(generation, _)
        | Message::SeaDexDone(generation, _) = &msg
            && *generation != self.torrent_generation
        {
            let page = self
                .open_titles
                .iter()
                .find(|(_, open)| open.generation == *generation)
                .map(|(page, _)| *page);
            if let Some(page) = page {
                let current = self.page;
                self.switch_page(page);
                self.update(msg, ctx);
                self.switch_page(current);
            }
            return;
        }
        match msg {
            Message::PaneChanged(open) => self.pane_open = open,
            Message::WindowResized(size) => {
                self.window_width = size.width;
                self.window_height = size.height;
                self.fill_explore(ctx);
            }
            Message::Nothing => {}
            Message::Back => {
                if self.selected.is_some() {
                    self.update(Message::Navigate(self.page), ctx);
                } else if self.page == "Discover" {
                    self.explore = None;
                }
            }
            Message::Scrolled((key, offset)) => {
                self.scrolled.insert(key, offset);
            }
            Message::ScrollEnd(key) => {
                if self.explore.is_some()
                    && key == self.page_key()
                    && key.starts_with("Discover/Explore/")
                {
                    self.load_explore(ctx, false);
                }
            }
            Message::OpenExplore(kind) => {
                self.explore = Some(kind);
                self.explore_view += 1;
                if !self.explore_lists.contains_key(kind) {
                    self.explore_lists.insert(kind, ExploreList::default());
                }
                self.fill_explore(ctx);
            }
            Message::ExploreMore => self.load_explore(ctx, true),
            Message::ExploreDone(generation, kind, result) => {
                if generation != self.popular_generation {
                    return;
                }
                let list = self.explore_lists.entry(kind).or_default();
                list.loading = false;
                match result {
                    Ok(page) => {
                        list.add(page);
                        self.fill_explore(ctx);
                    }
                    Err(error) => list.error = Some(error),
                }
            }
            Message::SettingsTabSelected(tab) => {
                if self.settings_tab != tab {
                    self.settings_tab = tab;
                    self.status.clear();
                }
                if tab == "Search" && self.providers_stale() {
                    self.check_providers(ctx);
                }
            }
            Message::CheckProviders => self.check_providers(ctx),
            Message::ProvidersChecked(results) => {
                self.providers_checking = false;
                self.providers_checked = Some(std::time::Instant::now());
                for (id, result) in results {
                    let (error, millis) = match result {
                        Ok(millis) => (None, Some(millis)),
                        Err(error) => (Some(error), None),
                    };
                    self.provider_health
                        .insert(id, ProviderState { error, millis });
                }
            }
            Message::OpenSettings(tab) => {
                self.switch_page("Settings");
                self.settings_tab = tab;
                if tab == "Search" && self.providers_stale() {
                    self.check_providers(ctx);
                }
            }
            Message::ColorScheme(dark) => self.is_dark = dark,
            Message::SetIconLibrary(library) => {
                if self.preferences.icon_pack != library {
                    self.preferences.icon_pack = library.into();
                    icons::select(library, &self.preferences.icon_type);
                    self.autosave();
                }
            }
            Message::SetIconType(kind) => {
                if self.preferences.icon_type != kind
                    && icons::has_both_types(&self.preferences.icon_pack)
                {
                    self.preferences.icon_type = kind.into();
                    icons::select(&self.preferences.icon_pack, kind);
                    self.autosave();
                }
            }
            Message::SetFont(font) => {
                if self.preferences.font != font {
                    match apply_font(font) {
                        Ok(()) => {
                            self.preferences.font = font.into();
                            self.autosave();
                        }
                        Err(error) => self.status = error,
                    }
                }
            }
            Message::ShowHelp(service) => {
                self.help = service;
                self.status.clear();
            }
            Message::FilterKind(index) => {
                let mut filters = self.filters.clone();
                filters.kind = index.and_then(|index| index.checked_sub(1));
                self.apply_filters(ctx, filters);
            }
            Message::FilterGenre(index) => {
                let mut filters = self.filters.clone();
                filters.genre = index.and_then(|index| index.checked_sub(1));
                self.apply_filters(ctx, filters);
            }
            Message::FilterYear(index) => {
                let mut filters = self.filters.clone();
                filters.year = index
                    .and_then(|index| index.checked_sub(1))
                    .and_then(|index| self.filter_years.get(index).copied());
                self.apply_filters(ctx, filters);
            }
            Message::ResetFilters => self.apply_filters(ctx, discover::Filters::default()),
            Message::SetTheme(theme) => {
                if AppSettings::is_valid_theme(theme) {
                    self.preferences.theme = theme.into();
                    self.autosave();
                }
            }
            Message::SetAccent(color) => {
                let value = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
                if self.preferences.accent_color != value {
                    self.preferences.accent_color = value;
                    self.accent_changed = true;
                    if let Err(error) = crate::accent::set_accent(
                        self.high_contrast_color
                            .unwrap_or(Color::rgb(color.r, color.g, color.b)),
                    ) {
                        self.status = error;
                    }
                }
            }
            Message::OpenColorPicker => {
                let color = AppSettings::parse_accent(&self.preferences.accent_color)
                    .unwrap_or((59, 130, 246));
                self.color_pick = Some(color);
            }
            Message::ColorPicked(color) => {
                self.color_pick = None;
                if let Some(color) = color {
                    self.update(Message::SetAccent(color), ctx);
                }
            }
            Message::AppearanceTick(high_contrast) => {
                // Dragging in the color picker sends many values; store the last.
                if std::mem::take(&mut self.accent_changed) {
                    self.autosave();
                }
                // The taskbar may have changed between light and dark.
                ltf_mediabox::tray::set_icon(&self.preferences.tray_icon);
                // Magnet links opened while the app is already running.
                let magnets = ltf_mediabox::instance::inbox()
                    .map(|folder| ltf_mediabox::instance::receive_from(&folder))
                    .unwrap_or_default();
                if !magnets.is_empty() {
                    // The page stays where it is; the status says what happens.
                    self.status = "Adding magnet to Torbox…".into();
                }
                for magnet in magnets {
                    let key = self.torbox_key.clone();
                    let revision = self.cloud_account_revision;
                    self.adding = true;
                    ctx.spawn_background(move |_| {
                        Message::Added(
                            revision,
                            torbox::add(&key, &magnet).map(|()| "Added to Torbox".into()),
                        )
                    });
                }
                if high_contrast != self.high_contrast_color {
                    self.high_contrast_color = high_contrast;
                    if let Err(error) = crate::accent::set_accent(
                        high_contrast.unwrap_or_else(|| configured_accent(&self.preferences)),
                    ) {
                        self.status = error;
                    }
                }
                ctx.spawn_background(|_| {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    Message::AppearanceTick(crate::accent::high_contrast_color())
                });
            }
            Message::SetCloseToTray(value) => {
                if self.preferences.close_to_tray != value {
                    self.preferences.close_to_tray = value;
                    self.apply_tray();
                }
            }
            Message::SetMinimizeToTray(value) => {
                if self.preferences.minimize_to_tray != value {
                    self.preferences.minimize_to_tray = value;
                    self.apply_tray();
                }
            }
            Message::SetStartWithWindows(value) => {
                if self.start_with_windows != value {
                    match ltf_mediabox::startup::set(value) {
                        Ok(()) => self.start_with_windows = value,
                        Err(error) => self.status = error,
                    }
                }
            }
            Message::SetStartMinimized(value) => {
                if self.preferences.start_minimized != value {
                    self.preferences.start_minimized = value;
                    self.autosave();
                }
            }
            Message::SetTrayIcon(icon) => {
                if self.preferences.tray_icon != icon {
                    self.preferences.tray_icon = icon.into();
                    ltf_mediabox::tray::set_icon(icon);
                    self.autosave();
                }
            }
            Message::InitializeTray => {
                ltf_mediabox::window_state::watch();
                if std::mem::take(&mut self.front_at_start) {
                    ltf_mediabox::instance::show_running();
                }
                ltf_mediabox::tray::set_icon(&self.preferences.tray_icon);
                if !self.preferences.close_to_tray && !self.preferences.minimize_to_tray {
                    return;
                }
                match ltf_mediabox::tray::configure(
                    self.preferences.close_to_tray,
                    self.preferences.minimize_to_tray,
                ) {
                    Ok(()) => {
                        // An earlier attempt may have failed.
                        if self.status.contains("tray") {
                            self.status.clear();
                        }
                        if std::mem::take(&mut self.hide_at_start) {
                            ltf_mediabox::tray::hide_minimized();
                        }
                    }
                    Err(error) => {
                        self.lasting.insert(error.clone());
                        self.status = error;
                        // The taskbar may not be ready yet right after signing in.
                        ctx.spawn_background(|_| {
                            std::thread::sleep(std::time::Duration::from_secs(5));
                            Message::InitializeTray
                        });
                    }
                }
            }
            Message::OpenDataFolder => {
                self.status = match settings::config_path()
                    .and_then(|path| {
                        path.parent()
                            .map(std::path::Path::to_path_buf)
                            .ok_or_else(|| "Invalid settings directory".into())
                    })
                    .and_then(|path| {
                        std::fs::create_dir_all(&path)
                            .map_err(|_| "Cannot create settings folder".to_owned())?;
                        open::that(path).map_err(|_| "Cannot open settings folder".to_owned())
                    }) {
                    Ok(()) => "Settings folder opened".into(),
                    Err(error) => error,
                };
            }
            Message::ResetPreferences => self.confirm_reset_preferences = true,
            Message::ResetDialogClosed(result) => {
                self.confirm_reset_preferences = false;
                if result != ContentDialogResult::Primary {
                    return;
                }
                self.preferences = AppSettings::default();
                icons::select(&self.preferences.icon_pack, &self.preferences.icon_type);
                self.applied_tags = self.current_tags();
                self.folder = default_download_folder();
                self.concurrency = self.preferences.max_concurrent.to_string();
                if let Err(error) = apply_font(&self.preferences.font).and_then(|()| {
                    transfer::set_max_concurrent(self.preferences.max_concurrent)
                        .map_err(str::to_owned)
                }) {
                    self.status = error;
                    return;
                }
                if let Err(error) = crate::accent::set_accent(
                    self.high_contrast_color
                        .unwrap_or_else(|| configured_accent(&self.preferences)),
                ) {
                    self.status = error;
                    return;
                }
                self.sync_interval_input = self.preferences.sync_interval_seconds.to_string();
                ltf_mediabox::tray::set_icon(&self.preferences.tray_icon);
                if let Err(error) = ltf_mediabox::startup::set(false) {
                    self.status = error;
                    return;
                }
                self.start_with_windows = false;
                if let Err(error) = ltf_mediabox::tray::configure(false, false) {
                    self.status = error;
                    return;
                }
                self.status = match settings::save(&self.preferences) {
                    Ok(()) => {
                        self.preferences_writable = true;
                        self.saved_preferences = self.preferences.clone();
                        "Preferences restored to defaults".into()
                    }
                    Err(error) => error,
                };
            }
            Message::ProviderEnabled(id, enabled) => {
                self.preferences
                    .providers
                    .entry(id.into())
                    .or_insert(ProviderSettings {
                        enabled: true,
                        base_url: None,
                    })
                    .enabled = enabled;
                self.autosave();
                if enabled {
                    self.check_providers(ctx);
                }
            }
            Message::ClearCache => {
                self.titles.clear();
                self.torrents.clear();
                self.provider_health.clear();
                self.refract_details.clear();
                self.details_failed.clear();
                if let Ok(path) = refract::details_path() {
                    let _ = std::fs::remove_file(path);
                }
                let result = torbox::cache_path()
                    .and_then(|path| {
                        path.parent()
                            .map(std::path::Path::to_path_buf)
                            .ok_or_else(|| "Cannot locate cloud cache".into())
                    })
                    .and_then(|folder| torbox::clear_cache_in(&folder));
                self.status = match result {
                    Ok(_) => {
                        // A damaged cache file no longer blocks new ones.
                        self.cloud_cache_writable = true;
                        "Cache cleared".into()
                    }
                    Err(error) => error,
                };
            }
            Message::SetCheckUpdates(value) => {
                if self.preferences.check_updates != value {
                    self.preferences.check_updates = value;
                    self.autosave();
                }
            }
            Message::SetAutoUpdate(value) => {
                if self.preferences.auto_update != value {
                    self.preferences.auto_update = value;
                    self.autosave();
                }
            }
            Message::CheckUpdates => {
                if self.update_busy {
                    return;
                }
                self.update_busy = true;
                self.update_note = "Checking for updates…".into();
                ctx.spawn_background(|_| {
                    Message::UpdateChecked(true, ltf_mediabox::update::check())
                });
            }
            Message::UpdateChecked(asked, result) => {
                self.update_busy = false;
                match result {
                    Ok(Some(release)) => {
                        self.update_note = format!("Version {} is available", release.version);
                        let version = release.version.clone();
                        self.update = Some(release);
                        if !asked && self.preferences.auto_update {
                            self.install_when_idle = true;
                            self.install_if_idle(ctx);
                        } else if !asked {
                            self.status = format!(
                                "LTF MediaBox {version} is available: install it in Settings, General"
                            );
                        }
                    }
                    Ok(None) => {
                        self.update = None;
                        self.update_note = "You have the latest version".into();
                    }
                    Err(error) => {
                        if asked {
                            self.status.clone_from(&error);
                        }
                        self.update_note = error;
                    }
                }
            }
            Message::InstallUpdate(asked) => {
                let Some(release) = self.update.clone() else {
                    return;
                };
                if self.update_busy {
                    return;
                }
                let executable = match std::env::current_exe() {
                    Ok(path) => path,
                    Err(_) => {
                        self.update_note = "Cannot locate the app to update it".into();
                        return;
                    }
                };
                self.install_when_idle = false;
                self.update_busy = true;
                self.update_note = format!("Downloading version {}…", release.version);
                self.status.clone_from(&self.update_note);
                ctx.spawn_background(move |_| {
                    Message::UpdateReady(
                        asked,
                        ltf_mediabox::update::download(&release, &executable),
                    )
                });
            }
            Message::UpdateReady(asked, result) => {
                self.update_busy = false;
                let _ = self.persist_queue();
                if let Err(error) = result.and_then(|file| restart_into_update(&file, asked)) {
                    self.status.clone_from(&error);
                    self.update_note = error;
                }
            }
            Message::ExportData => {
                self.data_password.clear();
                self.data_password_confirm.clear();
                self.export_dialog = true;
            }
            Message::DataPassword(value) => self.data_password = value,
            Message::DataPasswordConfirm(value) => self.data_password_confirm = value,
            Message::ExportDialogClosed(result) => {
                self.export_dialog = false;
                let password = std::mem::take(&mut self.data_password);
                self.data_password_confirm.clear();
                if result != ContentDialogResult::Primary || password.is_empty() {
                    return;
                }
                // Typed values that are not saved yet go in too.
                self.save_typed(ctx);
                self.status = "Exporting user data...".into();
                ctx.spawn_background(move |_| Message::ExportDone(export_user_data(&password)));
            }
            Message::ExportDone(result) => {
                self.status = match result {
                    Ok(Some(path)) => format!("User data exported to {}", path.display()),
                    Ok(None) => String::new(),
                    Err(error) => error,
                };
            }
            Message::ImportData => {
                ctx.spawn_background(|_| {
                    Message::ImportPicked(
                        rfd::FileDialog::new()
                            .set_title("Import user data")
                            .add_filter(
                                "LTF MediaBox export",
                                &[
                                    ltf_mediabox::backup::EXTENSION,
                                    ltf_mediabox::backup::OLD_EXTENSION,
                                ],
                            )
                            .pick_file(),
                    )
                });
            }
            Message::ImportPicked(file) => {
                if file.is_some() {
                    self.data_password.clear();
                    self.import_file = file;
                }
            }
            Message::ImportDialogClosed(result) => {
                let file = self.import_file.take();
                let password = std::mem::take(&mut self.data_password);
                let Some(file) = file.filter(|_| result == ContentDialogResult::Primary) else {
                    return;
                };
                self.status = "Opening the export...".into();
                ctx.spawn_background(move |_| {
                    Message::ImportOpened(
                        std::fs::read(&file)
                            .map_err(|_| "Cannot read the file".to_owned())
                            .and_then(|data| ltf_mediabox::backup::open(&data, &password))
                            .map(std::sync::Arc::new),
                    )
                });
            }
            Message::ImportOpened(result) => {
                if let Err(error) = result.and_then(|bundle| finish_import(&bundle)) {
                    self.status = error;
                }
            }
            Message::ExcludedWords(value) => self.preferences.excluded_words = value,
            Message::SetResumeOnLaunch(value) => {
                if self.preferences.resume_on_launch != value {
                    self.preferences.resume_on_launch = value;
                    self.autosave();
                }
            }
            Message::ProviderUrl(id, value) => {
                self.preferences
                    .providers
                    .entry(id.into())
                    .or_insert(ProviderSettings {
                        enabled: true,
                        base_url: None,
                    })
                    .base_url = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
            }
            Message::SetSearchDelay(value) => {
                if self.preferences.search_delay_ms != value {
                    self.preferences.search_delay_ms = value;
                    self.autosave();
                }
            }
            Message::DeleteBehavior(value) => {
                if self.preferences.delete_behavior != value {
                    self.preferences.delete_behavior = value.into();
                    self.autosave();
                }
            }
            Message::StepSyncInterval(step) => {
                self.sync_interval_input = settings::step(&self.sync_interval_input, step, 5, 3600);
            }
            Message::StepConcurrency(step) => {
                self.concurrency = settings::step(&self.concurrency, step, 1, 20);
            }
            Message::SyncInterval(value) => {
                self.sync_interval_input = value;
            }
            Message::CloudTick => {
                let seconds = self.preferences.sync_interval_seconds.max(5);
                ctx.spawn_background(move |_| {
                    std::thread::sleep(std::time::Duration::from_secs(seconds));
                    Message::CloudTick
                });
                // The list must not change while items are being selected.
                if !self.torbox_key.trim().is_empty() && !self.multi_select {
                    self.request_cloud_refresh(ctx, false);
                }
            }
            Message::LiveTick => {
                ctx.spawn_background(|_| {
                    std::thread::sleep(LIVE_CHECK);
                    Message::LiveTick
                });
                // The covers are given up as soon as the window is hidden.
                let shown = ltf_mediabox::tray::is_window_shown();
                if !shown && self.window_shown {
                    ltf_mediabox::memory::trim();
                }
                self.window_shown = shown;
                if shown {
                    self.expire_messages();
                    if std::time::Instant::now() >= self.dubs_after {
                        self.dubs_after = std::time::Instant::now() + DUBS_INTERVAL;
                        ctx.spawn_background(|_| Message::DubsDone(ltf_mediabox::dubs::load()));
                    }
                }
                if self.page != "Torbox"
                    || self.selected.is_some()
                    || self.multi_select
                    || self.cloud_checking
                    || self.cloud_refresh.is_active()
                    || self.torbox_key.trim().is_empty()
                    || std::time::Instant::now() < self.cloud_check_after
                    || !shown
                {
                    return;
                }
                // Leaving the queue already shows up in the list itself, so
                // the three queues are looked at less often.
                let with_queues = self.cloud_check_count.is_multiple_of(2);
                self.cloud_check_count = self.cloud_check_count.wrapping_add(1);
                self.cloud_checking = true;
                let key = self.torbox_key.clone();
                let revision = self.cloud_account_revision;
                ctx.spawn_background(move |_| {
                    Message::CloudChecked(revision, torbox::check(&key, with_queues))
                });
            }
            Message::SeasonsDone(seasons) => {
                let series = (std::time::Instant::now(), std::rc::Rc::new(seasons));
                for season in series.1.iter() {
                    self.seasons.insert(season.title.id.clone(), series.clone());
                }
            }
            Message::ShowAllSeasons(all) => self.all_seasons = all,
            Message::DubsDone(dubs) => {
                if !dubs.is_complete() {
                    self.dubs_after = std::time::Instant::now() + DUBS_RETRY;
                }
                // Finished dubs change as often as the rest. The list being
                // looked at stays as it is.
                if self.dubs.is_complete() && self.explore != Some(discover::DUBBED) {
                    self.explore_lists.remove(discover::DUBBED);
                    let generation = self.popular_generation;
                    let filters = self.filters.clone();
                    if filters.includes_kind(discover::DUBBED) {
                        ctx.spawn_background(move |_| {
                            let kind = discover::DUBBED;
                            Message::PopularDone(
                                generation,
                                kind,
                                discover::popular(kind, &filters, "", 1),
                            )
                        });
                    }
                }
                self.dubs.update(dubs);
            }
            Message::CloudChecked(revision, result) => {
                self.cloud_checking = false;
                if revision != self.cloud_account_revision {
                    return;
                }
                match result {
                    Ok(check) => {
                        let recovered = std::mem::take(&mut self.cloud_check_failed);
                        let changed = !check.matches(&self.cloud, |key| self.recently_deleted(key));
                        if (changed || recovered) && !self.multi_select {
                            self.request_cloud_refresh(ctx, false);
                        }
                    }
                    Err(error) => {
                        self.cloud_check_failed = true;
                        self.cloud_check_after =
                            std::time::Instant::now() + torbox::retry_delay(&error);
                        self.set_lasting_status("Torbox", error);
                    }
                }
            }
            Message::LoadPopular => self.reload_popular(ctx),
            Message::PopularDone(generation, kind, result)
                if generation == self.popular_generation =>
            {
                match result {
                    Ok(page) => {
                        self.popular.insert(kind, Ok(page.titles.clone()));
                        // Also the start of the full list, unless that one is
                        // already being loaded.
                        let list = self.explore_lists.entry(kind).or_default();
                        if list.next_page == 1 && !list.loading {
                            list.add(page);
                        }
                        self.fill_explore(ctx);
                    }
                    // A list that could not be renewed keeps its titles.
                    Err(_) if matches!(self.popular.get(kind), Some(Ok(_))) => {}
                    Err(error) => {
                        self.popular.insert(kind, Err(error));
                    }
                }
            }
            Message::PopularDone(..) => {}
            Message::NavSelection(tag) => {
                let page = match tag.as_deref() {
                    Some("Discover") => Some("Discover"),
                    Some("Torbox") => Some("Torbox"),
                    Some("My") => Some("My"),
                    Some("Shows") => Some("Shows"),
                    Some("Movies") => Some("Movies"),
                    Some("Downloads") => Some("Downloads"),
                    Some("Settings") => Some("Settings"),
                    _ => None,
                };
                if let Some(page) = page {
                    self.switch_page(page);
                    self.confirm_delete = None;
                    if page == "Torbox" && !self.torbox_key.trim().is_empty() {
                        self.request_cloud_refresh(ctx, false);
                    }
                    if page == "My" && !self.library_loaded {
                        self.request_library(ctx);
                    }
                    if matches!(page, "Shows" | "Movies")
                        && !self.refract_loaded
                        && !self.loading_refract
                    {
                        self.request_refract(ctx);
                    }
                    if page == "Downloads" {
                        self.schedule_queue_tick(ctx);
                    }
                }
            }
            Message::Navigate(page) => {
                let returning_from_title = self.page == page && self.selected.is_some();
                if returning_from_title {
                    self.leave_title();
                }
                self.switch_page(page);
                self.confirm_delete = None;
                if returning_from_title {
                    self.status = if page == "Discover" && !self.query.trim().is_empty() {
                        self.titles_found()
                    } else {
                        String::new()
                    };
                }
                if page == "Downloads" {
                    self.schedule_queue_tick(ctx);
                }
            }
            Message::Query(s) => {
                if self.query == s {
                    return;
                }
                self.query = s.clone();
                self.title_progress = None;
                self.titles.clear();
                self.leave_title();
                let generation = self.generation.advance();
                self.searching_titles = !s.trim().is_empty();
                if s.trim().is_empty() {
                    self.status.clear();
                } else {
                    self.status = "Searching titles...".into();
                    let delay = self.preferences.search_delay_ms;
                    ctx.spawn_background(move |_| {
                        std::thread::sleep(std::time::Duration::from_millis(delay));
                        Message::SearchDue(generation, s)
                    });
                }
            }
            Message::SearchDue(generation, query) => {
                if !self.generation.is_current(generation) {
                    return;
                }
                let key = self.tmdb_key.clone();
                let (sender, receiver) = std::sync::mpsc::channel();
                self.title_progress = Some(receiver);
                ctx.spawn_background(move |_| {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    Message::SearchPoll(generation)
                });
                ctx.spawn_background(move |_| {
                    let result = discover::search_with_progress(&query, &key, |batch| {
                        let _ = sender.send(batch);
                    });
                    Message::SearchDone(generation, result)
                });
            }
            Message::SearchPoll(generation) if self.generation.is_current(generation) => {
                if let Some(receiver) = &self.title_progress {
                    if let Some(batch) = receiver.try_iter().last() {
                        self.titles.clone_from(&batch.titles);
                        let message = catalog_status(&batch, self.titles_found(), true);
                        self.set_page_status("Discover", message);
                    }
                    ctx.spawn_background(move |_| {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        Message::SearchPoll(generation)
                    });
                }
            }
            Message::SearchPoll(_) => {}
            Message::SearchDone(generation, batch) if self.generation.is_current(generation) => {
                self.title_progress = None;
                self.searching_titles = false;
                self.titles.clone_from(&batch.titles);
                let message = catalog_status(&batch, self.titles_found(), false);
                self.set_page_status("Discover", message);
            }
            Message::SearchDone(_, _) => {}
            Message::SelectMedia(title) => {
                self.generation.advance();
                self.title_progress = None;
                self.searching_titles = false;
                let query = discover::torrent_query(&title);
                self.list_note = None;
                // The title page shows whether the title is in a library.
                if title.kind == "Anime" && !self.library_loaded && !self.loading_library {
                    self.request_library(ctx);
                }
                if title.kind == "Anime"
                    && self
                        .seasons
                        .get(&title.id)
                        .is_none_or(|(since, _)| since.elapsed() > SEASONS_INTERVAL)
                {
                    let id = title.id.clone();
                    ctx.spawn_background(move |_| {
                        ltf_mediabox::seasons::load(&id)
                            .map_or(Message::Nothing, Message::SeasonsDone)
                    });
                }
                if matches!(title.kind.as_str(), "Series" | "Movie")
                    && !self.refract_key.trim().is_empty()
                    && !self.refract_loaded
                    && !self.loading_refract
                {
                    self.request_refract(ctx);
                }
                self.selected = Some(title);
                self.last_title_view += 1;
                self.title_view = self.last_title_view;
                self.torrent_text.clear();
                self.start_torrent_search(ctx, query);
            }
            Message::SearchTorrents(query) => {
                self.torrent_text.clear();
                self.start_torrent_search(ctx, query);
            }
            Message::AskRemove(title) => {
                // The list shows the status again if the removal is cancelled.
                self.list_reverts += 1;
                self.confirm_remove = Some(title);
            }
            Message::RemoveDialogClosed(result) => {
                let Some(title) = self.confirm_remove.take() else {
                    return;
                };
                if result == ContentDialogResult::Primary {
                    self.remove_from_list(ctx, title);
                }
            }
            Message::ListRemoved(anime, key, title, result) => {
                let service = if anime { "AniList" } else { "Refract" };
                if anime {
                    self.pending_status.remove(&key);
                } else {
                    self.refract_pending.remove(&key);
                }
                let message = match result {
                    Ok(()) => {
                        if !anime {
                            self.refract_ids.remove(&key);
                        }
                        // A status chosen during the removal was not saved.
                        let list = if anime {
                            &mut self.my_titles
                        } else {
                            &mut self.refract_titles
                        };
                        list.retain(|known| {
                            !(known.kind == title.kind
                                && known.id == title.id
                                && known.list_status.is_none())
                        });
                        self.list_note =
                            Some((title.id.clone(), format!("Removed from {service}")));
                        format!("{} removed from {service}", title.title)
                    }
                    Err(error) => {
                        self.list_reverts += 1;
                        self.set_known_status(&title, title.list_status.clone());
                        let list = if anime {
                            &mut self.my_titles
                        } else {
                            &mut self.refract_titles
                        };
                        if !list
                            .iter()
                            .any(|known| known.kind == title.kind && known.id == title.id)
                        {
                            list.insert(0, title.clone());
                        }
                        self.list_note = Some((title.id.clone(), error.clone()));
                        error
                    }
                };
                if anime {
                    self.set_library_status(message);
                } else {
                    self.set_page_status(refract::page(&title.kind), message);
                }
            }
            Message::SetCheckCached(value) => {
                if self.preferences.check_cached != value {
                    self.preferences.check_cached = value;
                    self.autosave();
                    self.check_cached(ctx);
                }
            }
            Message::CachedChecked(hashes, result) => {
                for hash in &hashes {
                    self.cached_pending.remove(hash);
                }
                match result {
                    Ok(found) => {
                        let now = std::time::Instant::now();
                        for hash in hashes {
                            let cached = found.contains_key(&hash);
                            self.cached.insert(hash, (cached, now));
                        }
                        self.cached_sizes
                            .extend(found.into_iter().filter(|(_, size)| *size > 0));
                        self.apply_cached_sizes();
                        // Results may have arrived in the meantime.
                        self.check_cached(ctx);
                    }
                    // Rows simply stay without a mark.
                    Err(error) => {
                        if torbox::is_rate_limited(&error) {
                            self.cached_pause = Some(
                                std::time::Instant::now() + std::time::Duration::from_secs(60),
                            );
                        }
                    }
                }
            }
            Message::RefreshTorrents => {
                let query = self.torrent_query.clone();
                self.start_torrent_search(ctx, query);
            }
            Message::TorrentText(text) => {
                self.torrent_text = text;
                self.torrent_limit = TORRENT_PAGE;
            }
            Message::ToggleTag(tag) => {
                self.preferences.torrent_tags.toggle(tag);
                self.autosave();
                self.fade_to_current_tags(ctx);
            }
            Message::ShowTorrentFilters(open) => {
                self.preferences.torrent_filters_open = open;
                self.autosave();
                if open {
                    self.filter_buttons_shown = false;
                    ctx.spawn_background(|_| {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        Message::FadeInFilterButtons
                    });
                }
                self.fade_to_current_tags(ctx);
            }
            Message::FadeInFilterButtons => self.filter_buttons_shown = true,
            Message::ApplyTorrentTags(generation) => {
                if generation == self.filter_generation {
                    self.applied_tags = self.current_tags();
                    self.torrent_limit = TORRENT_PAGE;
                    self.table_faded = false;
                }
            }
            Message::ClearTorrentFilter => {
                self.torrent_text.clear();
                self.preferences.torrent_filters_open = false;
                self.autosave();
                self.fade_to_current_tags(ctx);
                self.torrent_limit = TORRENT_PAGE;
            }
            Message::TorrentMultiSelect(enabled) => {
                self.exit_torrent_selection();
                self.torrent_multi_select = enabled;
            }
            Message::ClickTorrent(hash) => {
                // A click on a row also starts multi select.
                self.torrent_multi_select = true;
                let range = shift_pressed()
                    && self.torrent_anchor.clone().is_some_and(|anchor| {
                        let visible = self.visible_hashes();
                        self.torrent_selection
                            .toggle_range(&visible, &anchor, &hash)
                    });
                if !range {
                    self.torrent_selection.toggle(&hash);
                    self.torrent_anchor = Some(hash);
                }
                self.leave_empty_selection();
            }
            Message::SelectAllTorrents => {
                self.torrent_selection.set(&self.visible_hashes(), true);
            }
            Message::ToggleAllTorrents => {
                self.torrent_selection.toggle_all(&self.visible_hashes());
                self.leave_empty_selection();
            }
            Message::DeselectAllTorrents => self.exit_torrent_selection(),
            Message::CopySelectedTorrents => {
                let magnets = self.selected_magnets();
                let count = magnets.len();
                self.status = match arboard::Clipboard::new()
                    .and_then(|mut clipboard| clipboard.set_text(magnets.join("\r\n")))
                {
                    Ok(()) => format!("{count} magnet links copied"),
                    Err(_) => "Could not copy the magnet links".into(),
                };
            }
            Message::AddSelectedTorrents => {
                let magnets = self.selected_magnets();
                if magnets.is_empty() {
                    return;
                }
                let key = self.torbox_key.clone();
                let page = self.page;
                self.exit_torrent_selection();
                self.status = format!("Adding {} torrents to Torbox…", magnets.len());
                ctx.spawn_background(move |_| {
                    Message::ActionDone(page, torbox::add_many(&key, &magnets))
                });
            }
            Message::TorrentPoll(generation) if generation == self.torrent_generation => {
                if let Some(receiver) = &self.torrent_progress {
                    if let Some(batch) = receiver.try_iter().last() {
                        let failures = batch
                            .health
                            .values()
                            .filter(|error| error.is_some())
                            .count();
                        self.status = format!(
                            "{} providers checked{}",
                            batch.health.len(),
                            if failures > 0 {
                                format!(" · {failures} unavailable")
                            } else {
                                String::new()
                            },
                        );
                        // Sources that were not asked keep their last state.
                        self.note_health(batch.health);
                        self.torrents = batch.results;
                        self.sort_torrents();
                        self.apply_cached_sizes();
                        self.check_cached(ctx);
                    }
                    ctx.spawn_background(move |_| {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        Message::TorrentPoll(generation)
                    });
                }
            }
            Message::TorrentPoll(_) => {}
            Message::TorrentDone(generation, result) if generation == self.torrent_generation => {
                self.torrent_progress = None;
                match result {
                    Ok(batch) => {
                        let unavailable = settings::PROVIDERS
                            .iter()
                            .filter(|(id, _, _)| batch.health.get(*id).is_some_and(Option::is_some))
                            .map(|(_, name, _)| *name)
                            .collect::<Vec<_>>();
                        self.status = if unavailable.is_empty() {
                            String::new()
                        } else {
                            format!("Unavailable: {}", unavailable.join(", "))
                        };
                        // Sources that were not asked keep their last state.
                        self.note_health(batch.health);
                        self.torrents = batch.results;
                        self.sort_torrents();
                        self.apply_cached_sizes();
                        self.check_cached(ctx);
                    }
                    Err(e) => self.status = e,
                }
            }
            Message::TorrentDone(_, _) => {}
            Message::SeaDexDone(generation, entry) if generation == self.torrent_generation => {
                self.seadex = entry;
                self.sort_torrents();
            }
            Message::SeaDexDone(_, _) => {}
            Message::SortTorrents(column) => {
                let descending = match self.preferences.torrent_sort {
                    Some((active, descending)) if active == column => !descending,
                    // The largest files come first, names start at A.
                    _ => column == torrents::SortColumn::Size,
                };
                self.preferences.torrent_sort = Some((column, descending));
                self.sort_torrents();
                self.autosave();
            }
            Message::ShowMoreTorrents => self.torrent_limit += TORRENT_PAGE,
            Message::OpenMagnet(torrent) => {
                self.status = match open::that(&torrent.magnet) {
                    Ok(()) => "Magnet opened with the default client".into(),
                    Err(_) => "No application is set up to open magnet links".into(),
                };
            }
            Message::OpenTitlePage(title) => {
                let kind = match title.kind.as_str() {
                    "Anime" => "https://anilist.co/anime",
                    "Series" => "https://www.themoviedb.org/tv",
                    "Game" => "https://store.steampowered.com/app",
                    _ => "https://www.themoviedb.org/movie",
                };
                if open::that(format!("{kind}/{}", title.id)).is_err() {
                    self.status = "Could not open the browser".into();
                }
            }
            Message::CopyMagnet(torrent) => {
                self.status = match arboard::Clipboard::new()
                    .and_then(|mut clipboard| clipboard.set_text(&torrent.magnet))
                {
                    Ok(()) => "Magnet copied".into(),
                    Err(_) => "Could not copy magnet".into(),
                };
            }
            Message::OpenSourcePage(url) => {
                if url::Url::parse(&url)
                    .is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https"))
                    && open::that(&url).is_err()
                {
                    self.status = "Could not open torrent page".into();
                }
            }
            Message::AddTorrent(torrent) => {
                let magnet = torrent.magnet.clone();
                let key = self.torbox_key.clone();
                let page = self.page;
                self.status = "Adding torrent to Torbox…".into();
                ctx.spawn_background(move |_| {
                    Message::ActionDone(
                        page,
                        torbox::add(&key, &magnet).map(|_| "Added to Torbox".into()),
                    )
                });
            }
            Message::ActionDone(page, result) => {
                let added = result.is_ok();
                self.set_page_status(page, result.unwrap_or_else(|error| error));
                if added {
                    self.request_cloud_refresh(ctx, true);
                }
            }
            Message::LoadCloud => {
                self.cloud_refresh_manual = true;
                self.request_cloud_refresh(ctx, true);
            }
            Message::CloudQuery(value) => self.cloud_query = value,
            Message::ShowAddDownload => {
                self.add = AddForm {
                    open: true,
                    ..Default::default()
                };
                if self.sites.is_empty() {
                    ctx.spawn_background(|_| {
                        Message::SitesLoaded(torbox::sites().unwrap_or_default())
                    });
                }
            }
            Message::SitesLoaded(sites) => self.sites = sites,
            Message::AddLink(value) => self.add.link = value,
            Message::AddPassword(value) => self.add.password = value,
            Message::PickTorrentFiles => {
                ctx.spawn_background(|_| {
                    Message::TorrentFilesPicked(
                        rfd::FileDialog::new()
                            .set_title("Select torrent files")
                            .add_filter("Torrent files", &["torrent"])
                            .pick_files()
                            .unwrap_or_default(),
                    )
                });
            }
            Message::TorrentFilesPicked(paths) => self.add.take_files(paths),
            Message::AddDrag(over) => self.add.drag = over,
            Message::AddDropped(data) => {
                self.add.drag = false;
                if let DroppedData::StorageItems(items) = data {
                    self.add
                        .take_files(items.into_iter().map(|item| item.path.into()).collect());
                }
            }
            Message::RemoveTorrentFile(path) => {
                self.add.files.retain(|file| *file != path);
                self.add.error.clear();
            }
            Message::AddClosed(result) => {
                // Also reported after one of the buttons closed the dialog.
                if !std::mem::take(&mut self.add.open)
                    || result != ContentDialogResult::Primary
                    || !self.add.is_ready()
                {
                    return;
                }
                let download = match self.add.download() {
                    Ok(download) => download,
                    Err(error) => {
                        self.status = error;
                        return;
                    }
                };
                let key = self.torbox_key.clone();
                let revision = self.cloud_account_revision;
                self.adding = true;
                self.status = "Adding to Torbox…".into();
                ctx.spawn_background(move |_| {
                    Message::Added(revision, torbox::add_download(&key, &download))
                });
            }
            Message::Added(revision, result) => {
                self.adding = false;
                if revision != self.cloud_account_revision {
                    return;
                }
                let added = result.is_ok();
                self.set_page_status("Torbox", result.unwrap_or_else(|error| error));
                if added {
                    self.request_cloud_refresh(ctx, true);
                }
            }
            Message::CloudDone(r) => {
                let (accept, restart) = self.cloud_refresh.finish();
                self.cloud_refresh_manual &= restart;
                if accept {
                    match r {
                        Ok(listing) => {
                            let (mut v, failed) = listing.merge_with_cached(&self.cloud);
                            let now = std::time::Instant::now();
                            self.cloud_deleted.retain(|_, until| *until > now);
                            v.retain(|item| !self.recently_deleted(&item.key()));
                            let mut message = if failed.is_empty() {
                                format!("{} cloud items", v.len())
                            } else {
                                let groups = failed
                                    .iter()
                                    .map(|(kind, queued)| {
                                        format!("{}{}", kind, if *queued { " queue" } else { "" })
                                    })
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                format!(
                                    "{} cloud items · Could not refresh {groups}; cached items retained",
                                    v.len()
                                )
                            };
                            self.cloud = v;
                            let selected_count = self.cloud_selection.len();
                            self.cloud_selection.retain_present(&self.cloud);
                            if self.cloud_selection.len() != selected_count {
                                self.confirm_delete_selected = false;
                            }
                            if self.cloud_cache_writable
                                && let Err(error) = torbox::account_cache_path(&self.torbox_key)
                                    .and_then(|path| torbox::save_cache_to(&path, &self.cloud))
                            {
                                message = error;
                            }
                            let cloud = &self.cloud;
                            self.expanded_cloud
                                .retain(|key| torbox::find_item(cloud, key).is_some());
                            if self
                                .confirm_delete
                                .as_ref()
                                .is_some_and(|key| torbox::find_item(cloud, key).is_none())
                            {
                                self.confirm_delete = None;
                            }
                            self.set_page_status("Torbox", message);
                        }
                        Err(e) => self.set_lasting_status("Torbox", e),
                    }
                }
                if restart && !self.torbox_key.trim().is_empty() {
                    self.request_cloud_refresh(ctx, false);
                }
            }
            Message::SelectCloud(target) => {
                if target.account_revision != self.cloud_account_revision {
                    return;
                }
                if self.multi_select {
                    self.confirm_delete_selected = false;
                    if shift_pressed()
                        && let Some(anchor) = &self.selection_anchor
                    {
                        let visible = visible_cloud(&self.cloud, &self.cloud_query);
                        // The anchor stays, so the range can be extended again.
                        if self
                            .cloud_selection
                            .toggle_range(&visible, anchor, &target.key)
                        {
                            return;
                        }
                    }
                    if let Some(item) = torbox::find_item(&self.cloud, &target.key) {
                        self.cloud_selection.toggle(item);
                        self.selection_anchor = Some(target.key);
                    }
                    return;
                }
                if torbox::find_item(&self.cloud, &target.key).is_some()
                    && !self.expanded_cloud.remove(&target.key)
                {
                    self.expanded_cloud.insert(target.key);
                }
            }
            Message::CheckCloud(target, checked) => {
                if target.account_revision == self.cloud_account_revision
                    && self.multi_select
                    && let Some(item) = torbox::find_item(&self.cloud, &target.key)
                    && self.cloud_selection.contains(item) != checked
                {
                    self.cloud_selection.toggle(item);
                }
            }
            Message::MultiSelect(enabled) => {
                self.exit_multi_select();
                self.multi_select = enabled;
            }
            Message::SelectAllCloud => {
                self.confirm_delete_selected = false;
                for item in &self.cloud {
                    if torbox::matches_cloud_filter(&item.name, &self.cloud_query) {
                        self.cloud_selection.select(item);
                    }
                }
            }
            Message::ToggleAllCloud => {
                self.confirm_delete_selected = false;
                let visible = visible_cloud(&self.cloud, &self.cloud_query);
                self.cloud_selection.toggle_all(&visible);
            }
            Message::DeselectAllCloud => {
                self.cloud_selection.clear();
                self.confirm_delete_selected = false;
            }
            Message::DownloadSelectedCloud => {
                let Some(account) = self.torbox_fingerprint.clone() else {
                    self.status = "Set your Torbox API key in Settings".into();
                    return;
                };
                let items = self
                    .cloud
                    .iter()
                    .filter(|item| {
                        self.cloud_selection.contains(item)
                            && item.ready
                            && !item.queued
                            && !item.files.is_empty()
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                let root = PathBuf::from(&self.folder);
                let revision = self.cloud_account_revision;
                self.exit_multi_select();
                self.status = "Preparing selected downloads…".into();
                ctx.spawn_background(move |_| {
                    let mut files = Vec::new();
                    for item in items {
                        match queue::prepare_pack(&item, &root, &account) {
                            Ok(pack) => files.extend(pack),
                            Err(error) => return Message::DownloadReady(revision, Err(error)),
                        }
                    }
                    Message::DownloadReady(revision, Ok(files))
                });
            }
            Message::DeleteSelectedCloud => {
                if !self.cloud_selection.is_empty() {
                    if torbox::should_confirm_deletion(&self.preferences.delete_behavior) {
                        self.confirm_delete_selected = true;
                    } else {
                        self.delete_selected_cloud(ctx);
                    }
                }
            }
            Message::DeleteSelectedDialogClosed(result) => {
                let confirmed = std::mem::take(&mut self.confirm_delete_selected)
                    && result == ContentDialogResult::Primary;
                if confirmed {
                    self.delete_selected_cloud(ctx);
                }
            }
            Message::BulkDeleteDone(revision, errors) => {
                if revision != self.cloud_account_revision {
                    return;
                }
                // After a failure every item still on Torbox must come back.
                if errors.is_empty() {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
                    self.cloud_deleted.values_mut().for_each(|end| *end = until);
                } else {
                    self.cloud_deleted.clear();
                }
                let message = if errors.is_empty() {
                    "Selected items deleted".into()
                } else {
                    format!("Some items could not be deleted: {}", errors.join(" · "))
                };
                self.set_page_status("Torbox", message);
                self.request_cloud_refresh(ctx, true);
            }
            Message::DeleteCloud(target) => {
                if target.account_revision != self.cloud_account_revision {
                    return;
                }
                let Some(item) = torbox::find_item(&self.cloud, &target.key).cloned() else {
                    self.status = "The cloud item is no longer available".into();
                    return;
                };
                if torbox::should_confirm_deletion(&self.preferences.delete_behavior) {
                    self.confirm_delete = Some(target.key);
                } else {
                    self.delete_cloud_item(ctx, item);
                }
            }
            Message::DeleteDialogClosed(result) => {
                let Some(key) = self.confirm_delete.take() else {
                    return;
                };
                if result != ContentDialogResult::Primary {
                    return;
                }
                match torbox::find_item(&self.cloud, &key).cloned() {
                    Some(item) => self.delete_cloud_item(ctx, item),
                    None => self.status = "The cloud item is no longer available".into(),
                }
            }
            Message::CloudDeleted(revision, key, result)
                if revision == self.cloud_account_revision =>
            {
                match result {
                    Ok(()) => {
                        // Torbox may list it for a while longer.
                        self.hide_deleted(key, 60);
                        self.set_page_status("Torbox", "Deleted from Torbox");
                        self.request_cloud_refresh(ctx, true);
                    }
                    Err(error) => {
                        // The next list brings it back.
                        self.cloud_deleted.remove(&key);
                        self.set_page_status("Torbox", error);
                        self.request_cloud_refresh(ctx, true);
                    }
                }
            }
            Message::CloudDeleted(..) => {}
            Message::DownloadFile(target, file_id) => {
                if target.account_revision != self.cloud_account_revision {
                    return;
                }
                if let Some((item, file)) = torbox::find_file(&self.cloud, &target.key, file_id)
                    && item.ready
                {
                    let Some(account) = self.torbox_fingerprint.clone() else {
                        self.status = "Set your Torbox API key in Settings".into();
                        return;
                    };
                    let item = item.clone();
                    let file = file.clone();
                    let destination = PathBuf::from(&self.folder)
                        .join(transfer::safe_filename(&file.name))
                        .to_string_lossy()
                        .into_owned();
                    self.status = "Preparing download...".into();
                    let _ = ctx.sender().send(Message::DownloadReady(
                        target.account_revision,
                        Ok(vec![QueueRecord {
                            item,
                            file,
                            destination,
                            failed: false,
                            pack: None,
                            account: Some(account),
                        }]),
                    ));
                } else {
                    self.status = "The cloud file is no longer available for download".into();
                }
            }
            Message::DownloadPack(target) => {
                if target.account_revision != self.cloud_account_revision {
                    return;
                }
                if let Some(item) = torbox::find_item(&self.cloud, &target.key).cloned()
                    && item.ready
                    && !item.files.is_empty()
                {
                    let Some(account) = self.torbox_fingerprint.clone() else {
                        self.status = "Set your Torbox API key in Settings".into();
                        return;
                    };
                    let root = PathBuf::from(&self.folder);
                    let revision = target.account_revision;
                    self.status = "Preparing pack...".into();
                    ctx.spawn_background(move |_| {
                        Message::DownloadReady(
                            revision,
                            queue::prepare_pack(&item, &root, &account),
                        )
                    });
                } else {
                    self.status = "The cloud item is no longer available for download".into();
                }
            }
            Message::DownloadReady(revision, r) => {
                if revision != self.cloud_account_revision {
                    self.status =
                        "Download preparation cancelled because the Torbox account changed".into();
                    return;
                }
                match r {
                    Ok(files) => {
                        if files.is_empty() {
                            self.status = "No selected files are ready to download".into();
                            return;
                        }
                        let mut destinations = self
                            .downloads
                            .iter()
                            .filter(|download| {
                                !matches!(
                                    download.control.state(),
                                    State::Completed | State::Cancelled | State::Failed
                                )
                            })
                            .map(|download| download.path.to_string_lossy().to_lowercase())
                            .collect::<std::collections::HashSet<_>>();
                        if files
                            .iter()
                            .any(|record| !destinations.insert(record.destination.to_lowercase()))
                        {
                            self.status = "A download already uses the same destination. No files were queued.".into();
                            return;
                        }
                        let start = self.downloads.len();
                        let mut workers = Vec::new();
                        for record in files {
                            let path = PathBuf::from(&record.destination);
                            if let Some(parent) = path.parent()
                                && let Err(error) = std::fs::create_dir_all(parent)
                            {
                                self.downloads.truncate(start);
                                self.status = format!("Cannot create download folder: {error}");
                                return;
                            }
                            let control = Control::default();
                            let task_control = control.clone();
                            let task_path = path.clone();
                            self.downloads.push(Download {
                                name: record.file.name.clone(),
                                path,
                                control,
                                record: record.clone(),
                                worker_started: true,
                            });
                            workers.push((record, task_path, task_control));
                        }
                        // The page stays where it is; the status says what was added.
                        if let Err(error) = self.persist_queue() {
                            for download in &self.downloads[start..] {
                                download.control.fail(&error);
                            }
                            self.status = error;
                            return;
                        }
                        self.status = match workers.len() {
                            1 => "Added 1 file to Downloads".into(),
                            count => format!("Added {count} files to Downloads"),
                        };
                        for (record, _task_path, task_control) in workers {
                            start_download_worker(record, self.torbox_key.clone(), task_control);
                        }
                        self.schedule_queue_tick(ctx);
                    }
                    Err(e) => self.status = e,
                }
            }
            Message::LibraryFilter(filter) => {
                self.library_filter = filter;
                self.selected = None;
            }
            Message::DragOverTab(tab, over) => {
                if over {
                    self.drag_tab = Some(tab);
                } else if self.drag_tab == Some(tab) {
                    self.drag_tab = None;
                }
            }
            Message::DropOnTab(tab, data) => {
                self.drag_tab = None;
                let DroppedData::Text(text) = data else {
                    return;
                };
                let Some(dragged) = text.strip_prefix(DRAGGED_TITLE) else {
                    return;
                };
                if matches!(self.page, "Shows" | "Movies") {
                    self.change_refract_status(ctx, dragged, tab);
                } else if let Some(id) = dragged.strip_prefix("Anime/") {
                    self.change_list_status(ctx, id, tab);
                }
            }
            Message::StatusSaved(id, result) => {
                let Some(change) = self.pending_status.remove(&id) else {
                    return;
                };
                self.list_note = Some((
                    id.clone(),
                    match &result {
                        Ok(()) => "Saved on AniList".into(),
                        Err(error) => error.clone(),
                    },
                ));
                let title = self.my_titles.iter_mut().find(|title| title.id == id);
                let message = match (title, result) {
                    (Some(title), Ok(())) => format!(
                        "{} moved to {}",
                        title.title,
                        widgets::list_status(change.status)
                    ),
                    (Some(title), Err(error)) => {
                        self.list_reverts += 1;
                        if change.previous.is_some() {
                            title.list_status = change.previous;
                        } else {
                            // It was not in the library before.
                            self.my_titles.retain(|title| title.id != id);
                        }
                        error
                    }
                    (None, result) => result.err().unwrap_or_default(),
                };
                self.set_library_status(message);
                // A list requested before the change may still have the old status.
                if self.loading_library {
                    self.request_library(ctx);
                }
            }
            Message::SetListStatus(title, status) if title.kind != "Anime" => {
                if self.status_of(&title) == Some(status) {
                    return;
                }
                let key = refract::key(&title.kind, &title.id);
                let connected = !self.refract_key.trim().is_empty();
                if connected
                    && !self
                        .refract_titles
                        .iter()
                        .any(|known| known.kind == title.kind && known.id == title.id)
                {
                    let mut title = Title {
                        list_status: None,
                        ..title.clone()
                    };
                    self.apply_details(&mut title);
                    self.refract_titles.insert(0, title);
                }
                self.change_refract_status(ctx, &key, status);
                let note = if !connected {
                    self.list_reverts += 1;
                    "Connect Refract in Settings first"
                } else if self
                    .refract_pending
                    .get(&key)
                    .is_some_and(|change| change.status == status)
                {
                    "Saving…"
                } else {
                    self.list_reverts += 1;
                    "Still saving the last change"
                };
                self.list_note = Some((title.id, note.into()));
            }
            Message::SetListStatus(title, status) => {
                if self.status_of(&title) == Some(status) {
                    return;
                }
                let id = title.id.clone();
                let connected = !self.anilist_token.trim().is_empty();
                if connected && !self.my_titles.iter().any(|known| known.id == id) {
                    self.my_titles.push(Title {
                        list_status: None,
                        ..title
                    });
                }
                self.change_list_status(ctx, &id, status);
                let note = if !connected {
                    self.list_reverts += 1;
                    "Connect AniList in Settings first"
                } else if self
                    .pending_status
                    .get(&id)
                    .is_some_and(|change| change.status == status)
                {
                    "Saving…"
                } else {
                    self.list_reverts += 1;
                    "Still saving the last change"
                };
                self.list_note = Some((id, note.into()));
            }
            Message::TestIntegration(id) => {
                let tested = self.integration_values(id);
                // The button stays usable, so it keeps the focus; a second
                // click only waits for the same answer.
                if self
                    .integration_tests
                    .get(id)
                    .is_some_and(|test| test.result.is_none() && test.tested == tested)
                {
                    return;
                }
                self.integration_tests.insert(
                    id,
                    IntegrationTest {
                        tested: tested.clone(),
                        result: None,
                    },
                );
                let (torbox, tmdb) = (self.torbox_key.clone(), self.tmdb_key.clone());
                let token = self.anilist_token.clone();
                let username = self.preferences.anilist_username.clone();
                let refract_key = self.refract_key.clone();
                ctx.spawn_background(move |_| {
                    let result = match id {
                        "Refract" => refract::check_account(&refract_key),
                        "AniList" => anilist::check_account(&token, &username),
                        "Torbox" => torbox::check_account(&torbox),
                        _ => catalog::check_tmdb(&tmdb),
                    };
                    Message::IntegrationTested(id, tested, result)
                });
            }
            Message::IntegrationTested(id, tested, result) => {
                if let Some(test) = self.integration_tests.get_mut(id)
                    && test.tested == tested
                {
                    test.result = Some(result);
                }
            }
            Message::LoadLibrary => {
                self.request_library(ctx);
            }
            Message::LoadRefract => self.request_refract(ctx),
            Message::RefractFilter(filter) => {
                if self.page == "Movies" {
                    self.movie_filter = filter;
                } else {
                    self.show_filter = filter;
                }
                self.resolve_details(ctx);
                self.selected = None;
            }
            Message::RefractDone(generation, result) if generation == self.refract_generation => {
                self.loading_refract = false;
                let message = match result {
                    Ok(entries) => {
                        let mut titles = Vec::with_capacity(entries.len());
                        self.refract_ids.clear();
                        for entry in entries {
                            let mut title = entry.title;
                            let key = refract::key(&title.kind, &title.id);
                            self.refract_ids.insert(key.clone(), entry.refract_id);
                            if let Some(change) = self.refract_pending.get(&key) {
                                // An empty status is a removal.
                                if change.status.is_empty() {
                                    continue;
                                }
                                title.list_status = Some(change.status.into());
                            }
                            self.apply_details(&mut title);
                            titles.push(title);
                        }
                        // Titles being added are not in the list yet.
                        let added = std::mem::take(&mut self.refract_titles)
                            .into_iter()
                            .filter(|title| {
                                self.refract_pending
                                    .contains_key(&refract::key(&title.kind, &title.id))
                                    && !titles.iter().any(|known| {
                                        known.kind == title.kind && known.id == title.id
                                    })
                            })
                            .collect::<Vec<_>>();
                        titles.splice(0..0, added);
                        self.refract_titles = titles;
                        self.refract_loaded = true;
                        self.resolve_details(ctx);
                        if self.tmdb_key.trim().is_empty() {
                            "Posters need a TheMovieDB API key".into()
                        } else {
                            String::new()
                        }
                    }
                    Err(error) => error,
                };
                self.lasting.insert(message.clone());
                self.set_page_status("Shows", message.clone());
                self.set_page_status("Movies", message);
            }
            Message::RefractDone(..) => {}
            Message::RefractDetails(asked, found) => {
                self.resolving_details = false;
                for (key, details) in found {
                    self.refract_details.insert(key, details);
                }
                for key in asked {
                    if !self.refract_details.contains_key(&key) {
                        self.details_failed.insert(key);
                    }
                }
                let details = &self.refract_details;
                for title in &mut self.refract_titles {
                    if title.poster.is_none()
                        && let Some(found) = details.get(&refract::key(&title.kind, &title.id))
                    {
                        title.poster.clone_from(&found.poster);
                        title.description.clone_from(&found.description);
                    }
                }
                let _ = refract::save_details(&self.refract_details);
                self.resolve_details(ctx);
            }
            Message::RefractSaved(key, result) => {
                let Some(change) = self.refract_pending.remove(&key) else {
                    return;
                };
                let position = self
                    .refract_titles
                    .iter()
                    .position(|title| refract::key(&title.kind, &title.id) == key);
                let Some(position) = position else {
                    return;
                };
                let title = &mut self.refract_titles[position];
                let id = title.id.clone();
                let message = match result {
                    Ok(refract_id) => {
                        self.refract_ids.insert(key.clone(), refract_id);
                        let message = format!(
                            "{} moved to {}",
                            title.title,
                            widgets::list_status(change.status)
                        );
                        self.list_note = Some((id, "Saved on Refract".into()));
                        message
                    }
                    Err(error) => {
                        self.list_reverts += 1;
                        if change.previous.is_some() {
                            title.list_status = change.previous;
                        } else {
                            self.refract_titles.remove(position);
                        }
                        self.list_note = Some((id, error.clone()));
                        error
                    }
                };
                self.set_page_status(refract::page(&kind_of_key(&key)), message);
            }
            Message::InputRefract(value) => {
                if self.refract_key != value {
                    self.refract_key = value;
                    self.refract_generation = self.refract_generation.wrapping_add(1);
                    self.refract_titles.clear();
                    self.refract_ids.clear();
                    self.refract_pending.clear();
                    self.refract_loaded = false;
                    self.loading_refract = false;
                    for page in ["Shows", "Movies"] {
                        self.page_messages
                            .set(page, "Refresh to load the selected Refract account");
                    }
                }
            }
            Message::LibraryDone(generation, r) if generation == self.library_generation => {
                self.loading_library = false;
                let message = match r {
                    Ok(mut titles) => {
                        // An empty status is a removal.
                        titles.retain(|title| {
                            self.pending_status
                                .get(&title.id)
                                .is_none_or(|change| !change.status.is_empty())
                        });
                        for title in &mut titles {
                            if let Some(change) = self.pending_status.get(&title.id) {
                                title.list_status = Some(change.status.into());
                            }
                        }
                        // Anime being added are not in the list yet.
                        let added = std::mem::take(&mut self.my_titles)
                            .into_iter()
                            .filter(|title| {
                                self.pending_status.contains_key(&title.id)
                                    && !titles.iter().any(|known| known.id == title.id)
                            })
                            .collect::<Vec<_>>();
                        titles.extend(added);
                        self.my_titles = titles;
                        self.library_loaded = true;
                        String::new()
                    }
                    Err(error) => error,
                };
                self.lasting.insert(message.clone());
                self.set_library_status(message);
            }
            Message::LibraryDone(_, _) => {}
            Message::InputKey(v) => {
                if self.torbox_key != v {
                    self.cloud_account_revision = self.cloud_account_revision.wrapping_add(1);
                    self.cloud_refresh.invalidate();
                    self.torbox_key = v;
                    self.torbox_fingerprint = torbox::account_fingerprint(&self.torbox_key).ok();
                    self.pending_rebind.clear();
                    self.pending_rebind_fingerprint = None;
                    self.expanded_cloud.clear();
                    self.cloud_deleted.clear();
                    self.cloud_check_after = std::time::Instant::now();
                    self.exit_multi_select();
                    self.confirm_delete = None;
                    let loaded = if self.torbox_key.trim().is_empty() {
                        Ok(Vec::new())
                    } else {
                        torbox::account_cache_path(&self.torbox_key)
                            .and_then(|path| torbox::load_cache_from(&path))
                    };
                    self.cloud_cache_writable = loaded.is_ok();
                    self.cloud = loaded.unwrap_or_default();
                }
            }
            Message::InputTmdb(v) => self.tmdb_key = v,
            Message::InputAnilist(v) => {
                if self.anilist_token != v {
                    self.anilist_token = v;
                    self.library_generation = self.library_generation.wrapping_add(1);
                    self.my_titles.clear();
                    self.library_loaded = false;
                    self.pending_status.clear();
                    let message = "Refresh AniList to load the selected account";
                    self.lasting.insert(message.into());
                    self.page_messages.set("My", message);
                }
            }
            Message::InputAnilistUsername(v) => {
                if self.preferences.anilist_username != v {
                    self.preferences.anilist_username = v;
                    self.library_generation = self.library_generation.wrapping_add(1);
                    self.my_titles.clear();
                    self.library_loaded = false;
                    self.pending_status.clear();
                    let message = "Refresh AniList to load the selected account";
                    self.lasting.insert(message.into());
                    self.page_messages.set("My", message);
                }
            }
            Message::InputClientId(v) => self.anilist_client_id = v,
            Message::InputFolder(v) => self.folder = v,
            Message::BrowseFolder => {
                let folder = self.folder.clone();
                ctx.spawn_background(move |_| {
                    let mut dialog = rfd::FileDialog::new().set_title("Select download folder");
                    if std::path::Path::new(&folder).is_dir() {
                        dialog = dialog.set_directory(folder);
                    }
                    Message::FolderSelected(dialog.pick_folder())
                });
            }
            Message::FolderSelected(path) => {
                if let Some(path) = path {
                    self.folder = path.to_string_lossy().into_owned();
                }
            }
            Message::InputConcurrency(v) => self.concurrency = v,
            Message::SaveTyped(generation) => {
                if generation == self.typed_generation {
                    self.save_typed(ctx);
                }
            }
            Message::OpenSite(address) => {
                if open::that(address).is_err() {
                    self.status = "Could not open the browser".into()
                }
            }
            Message::CopyAniListRedirect => {
                self.status = match arboard::Clipboard::new()
                    .and_then(|mut clipboard| clipboard.set_text(ANILIST_REDIRECT))
                {
                    Ok(()) => "Redirect URL copied".into(),
                    Err(_) => "Could not copy the redirect URL".into(),
                };
            }
            Message::RegisterMagnet => {
                self.status = ltf_mediabox::magnet_handler::register()
                    .map(|_| "Magnet handler registered for this Windows user".to_owned())
                    .unwrap_or_else(|error| error);
            }
            Message::OpenAniListAuth => {
                if self
                    .anilist_client_id
                    .trim()
                    .chars()
                    .all(|c| c.is_ascii_digit())
                    && !self.anilist_client_id.trim().is_empty()
                {
                    let url = format!(
                        "https://anilist.co/api/v2/oauth/authorize?client_id={}&response_type=token",
                        self.anilist_client_id.trim()
                    );
                    if open::that(url).is_err() {
                        self.status = "Could not open the browser".into()
                    }
                } else {
                    self.status = "Enter your AniList client ID first".into()
                }
            }
            Message::Tick => {
                self.queue_tick.received();
                self.end_retry_message();
                self.install_if_idle(ctx);
                if let Err(error) = self.persist_queue() {
                    self.set_page_status("Downloads", error);
                }
                if self.page == "Downloads"
                    || self.downloads.iter().any(|download| {
                        matches!(
                            download.control.state(),
                            State::Queued | State::Running | State::Paused
                        )
                    })
                {
                    self.schedule_queue_tick(ctx);
                }
            }
            Message::Pause(control) => {
                if let Some(i) = find_download_index(&self.downloads, &control)
                    && let Some(d) = self.downloads.get(i)
                    && matches!(d.control.state(), State::Running | State::Queued)
                {
                    d.control.set(State::Paused)
                }
            }
            Message::Resume(control) => {
                if let Err(error) = self.resume_download(&control) {
                    self.status = error.into();
                }
            }
            Message::Retry(control) => match self.retry_download(&control) {
                Ok(()) => {
                    self.status = RETRYING_ONE.into();
                    self.schedule_queue_tick(ctx);
                }
                Err(error) => self.status = error,
            },
            Message::RetryPack(controls) => {
                let mut failure = None;
                for control in controls {
                    if control.state() == State::Failed
                        && let Err(error) = self.retry_download(&control)
                    {
                        failure = Some(error);
                    }
                }
                self.status = failure.unwrap_or_else(|| RETRYING_PACK.into());
                self.schedule_queue_tick(ctx);
            }
            Message::Cancel(control) => self.remove_downloads(&[control]),
            Message::OpenFolder => {
                if open::that(&self.folder).is_err() {
                    self.status = "Cannot open the download folder".into();
                }
            }
            Message::OpenDownloadFolder(control) => {
                if let Some(index) = find_download_index(&self.downloads, &control)
                    && let Some(download) = self.downloads.get(index)
                    && let Some(folder) = download.path.parent()
                    && open::that(folder).is_err()
                {
                    self.status = "Cannot open the download folder".into();
                }
            }
            Message::TogglePack(id) => {
                if !self.expanded_packs.remove(&id) {
                    self.expanded_packs.insert(id);
                }
            }
            Message::PausePack(controls) => {
                for control in controls {
                    if find_download_index(&self.downloads, &control).is_some()
                        && matches!(control.state(), State::Queued | State::Running)
                    {
                        control.set(State::Paused);
                    }
                }
            }
            Message::ResumePack(controls) => {
                let mut error = None;
                for control in controls {
                    if let Err(reason) = self.resume_download(&control) {
                        error = Some(reason);
                    }
                }
                if let Some(reason) = error {
                    self.status = format!("Some downloads remain paused: {reason}");
                }
                self.schedule_queue_tick(ctx);
            }
            Message::BindAccounts(controls) => {
                let Some(account) = self.torbox_fingerprint.clone() else {
                    self.status = "Set your Torbox API key in Settings".into();
                    return;
                };
                let mut changed = Vec::new();
                for control in controls {
                    if let Some(index) = find_download_index(&self.downloads, &control)
                        && self.downloads[index].record.account.is_none()
                        && matches!(control.state(), State::Paused | State::Failed)
                    {
                        self.downloads[index].record.account = Some(account.clone());
                        changed.push(control);
                    }
                }
                if changed.is_empty() {
                    return;
                }
                if let Err(error) = self.persist_queue() {
                    for control in changed {
                        if let Some(index) = find_download_index(&self.downloads, &control) {
                            self.downloads[index].record.account = None;
                        }
                    }
                    self.status = error;
                } else {
                    self.status = "Legacy downloads associated with the current account".into();
                }
            }
            Message::RequestRebindAccounts(controls) => {
                let Some(account) = self.torbox_fingerprint.clone() else {
                    self.status = "Set your Torbox API key in Settings".into();
                    return;
                };
                self.pending_rebind = controls
                    .into_iter()
                    .filter(|control| {
                        find_download_index(&self.downloads, control).is_some_and(|index| {
                            matches!(control.state(), State::Paused | State::Failed)
                                && queue::account_status(
                                    &self.downloads[index].record,
                                    Some(&account),
                                ) == queue::AccountStatus::Different
                        })
                    })
                    .collect();
                self.pending_rebind_fingerprint =
                    (!self.pending_rebind.is_empty()).then_some(account);
            }
            Message::RebindDialogClosed(result) => {
                if result != ContentDialogResult::Primary {
                    self.pending_rebind.clear();
                    self.pending_rebind_fingerprint = None;
                    return;
                }
                let Some(account) = self.pending_rebind_fingerprint.take() else {
                    return;
                };
                let controls = std::mem::take(&mut self.pending_rebind);
                if self.torbox_fingerprint.as_deref() != Some(&account) {
                    self.status = "The Torbox account changed; review the action again".into();
                    return;
                }
                let mut changed = Vec::new();
                for control in controls {
                    if let Some(index) = find_download_index(&self.downloads, &control)
                        && matches!(control.state(), State::Paused | State::Failed)
                        && queue::account_status(&self.downloads[index].record, Some(&account))
                            == queue::AccountStatus::Different
                    {
                        let previous = self.downloads[index]
                            .record
                            .account
                            .replace(account.clone());
                        changed.push((control, previous));
                    }
                }
                if changed.is_empty() {
                    return;
                }
                if let Err(error) = self.persist_queue() {
                    for (control, previous) in changed {
                        if let Some(index) = find_download_index(&self.downloads, &control) {
                            self.downloads[index].record.account = previous;
                        }
                    }
                    self.status = error;
                } else {
                    self.status = "Downloads associated with the current account".into();
                }
            }
            Message::CancelPack(controls) => self.remove_downloads(&controls),
            Message::OpenPackFolder(folder) => {
                if open::that(folder).is_err() {
                    self.status = "Cannot open the download folder".into();
                }
            }
            Message::PauseAll => {
                for download in &self.downloads {
                    if matches!(download.control.state(), State::Running | State::Queued) {
                        download.control.set(State::Paused)
                    }
                }
            }
            Message::ResumeAll => {
                let controls = self
                    .downloads
                    .iter()
                    .filter(|download| download.control.state() == State::Paused)
                    .map(|download| download.control.clone())
                    .collect::<Vec<_>>();
                let mut error = None;
                for control in controls {
                    if let Err(reason) = self.resume_download(&control) {
                        error = Some(reason);
                    }
                }
                if let Some(reason) = error {
                    self.status = format!("Some downloads remain paused: {reason}");
                }
            }
            Message::DownloadQuery(value) => self.download_query = value,
            Message::DragOverDownload(id, over) => {
                if over {
                    self.drag_download = Some(id);
                } else if self.drag_download.as_ref() == Some(&id) {
                    self.drag_download = None;
                }
            }
            Message::DropOnDownload(target, data) => {
                self.drag_download = None;
                if let DroppedData::Text(text) = data
                    && let Some(moved) = text.strip_prefix(DRAGGED_DOWNLOAD)
                    && move_download(&mut self.downloads, moved, &target)
                {
                    let controls = self
                        .downloads
                        .iter()
                        .map(|download| download.control.clone())
                        .collect::<Vec<_>>();
                    transfer::prioritize(&controls);
                    if let Err(error) = self.persist_queue() {
                        self.status = error;
                    }
                }
            }
            Message::ClearCompleted => {
                let protected: std::collections::BTreeSet<_> = self
                    .downloads
                    .iter()
                    .filter(|download| {
                        !matches!(
                            download.control.state(),
                            State::Completed | State::Cancelled
                        )
                    })
                    .filter_map(|download| {
                        download.record.pack.as_ref().map(|pack| pack.id.clone())
                    })
                    .collect();
                self.downloads.retain(|download| {
                    !matches!(
                        download.control.state(),
                        State::Completed | State::Cancelled
                    ) || download
                        .record
                        .pack
                        .as_ref()
                        .is_some_and(|pack| protected.contains(&pack.id))
                });
            }
        }
    }
    fn view(&self, _: &(), ctx: &mut ViewContext<Self>) -> View {
        ctx.window_title(ltf_mediabox::WINDOW_TITLE);
        ctx.on_window_size(ctx.callback(Message::WindowResized));
        let visuals = WindowVisuals::new()
            .client_size(1150.0, 760.0)
            .constraints(WindowConstraints {
                min_width: Some(560.0),
                min_height: Some(480.0),
                ..Default::default()
            })
            .theme(match self.preferences.theme.as_str() {
                "light" => WindowTheme::Light,
                "system" => WindowTheme::System,
                _ => WindowTheme::Dark,
            })
            .backdrop(WindowBackdrop::Mica);
        ctx.window_visuals(match crate::icon::window_icon() {
            Some(path) => visuals.icon(path),
            None => visuals,
        });
        ctx.on_color_scheme(
            ctx.callback(|scheme| Message::ColorScheme(scheme == ColorScheme::Dark)),
        );
        on_mouse_back(ctx.callback(|()| Message::Back));
        on_scroll_end(ctx.callback(Message::ScrollEnd));
        on_scrolled(ctx.callback(Message::Scrolled));
        let page = self.page_view(ctx);
        let items = [
            ("Discover", Icon::Search),
            ("My", Icon::Star),
            ("Shows", Icon::Tv),
            ("Movies", Icon::Film),
            ("Torbox", Icon::Cloud),
            ("Downloads", Icon::Download),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, icon))| {
            KeyedView::new(
                i as u64,
                NavigationViewItem::new()
                    .tag(name)
                    .is_selected(self.page == name)
                    .slots([
                        SlotView::new(NavigationViewItemSlot::Content, name),
                        SlotView::new(NavigationViewItemSlot::Icon, icon.view()),
                    ]),
            )
        });
        let key = self.page_key();
        let header = self.fixed_header(ctx);
        let top = if header.is_some() { 0.0 } else { 24.0 };
        let content = ScrollViewer::new()
            .automation_id(format!("scroll-{key}"))
            .grid_row(1)
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(
                // Transparent instead of empty, so clicks on free space register.
                Border::new()
                    .background(Color::transparent())
                    .padding(Thickness::new(32.0, top, 32.0, 28.0))
                    .content(page),
            );
        // Keyed by page, so a new page is not opened at the previous offset.
        let mut areas = vec![KeyedView::new(key, content)];
        areas.extend(header.map(|header| {
            KeyedView::new(
                "fixed-header",
                Border::new()
                    .grid_row(0)
                    .padding(Thickness::new(32.0, 24.0, 32.0, 10.0))
                    .content(header),
            )
        }));
        areas
            .extend(self.selection_bar(ctx).map(|bar| {
                KeyedView::new("selection-bar", Border::new().grid_row(2).content(bar))
            }));
        let content = Grid::new()
            .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .key_accelerators(self.select_all_shortcut().map(|message| {
                KeyAccelerators::new([KeyAccelerator::new(
                    AcceleratorKey::A,
                    AcceleratorModifiers::Control,
                    ctx.message(message),
                )])
            }))
            .keyed_children(areas);
        let settings_active = self.page == "Settings";
        let navigation = NavigationView::new()
            .pane_display_mode(NavigationViewPaneDisplayMode::Left)
            .open_pane_length(ltf_mediabox::layout::OPEN_NAVIGATION_WIDTH)
            .is_back_button_visible(NavigationViewBackButtonVisible::Collapsed)
            .is_pane_open(self.pane_open)
            .on_is_pane_open_changed(ctx.callback(Message::PaneChanged))
            .is_settings_visible(false)
            .always_show_header(false)
            .on_selected_tag_changed(ctx.callback(Message::NavSelection))
            .slots([
                SlotView::collection(NavigationViewSlot::MenuItems, items),
                SlotView::new(
                    NavigationViewSlot::PaneFooter,
                    Button::new()
                        .style(ButtonStyle::Subtle)
                        .automation_name("Settings")
                        .width(if self.pane_open {
                            ltf_mediabox::layout::OPEN_NAVIGATION_WIDTH - 8.0
                        } else {
                            ltf_mediabox::layout::CLOSED_NAVIGATION_WIDTH - 8.0
                        })
                        .height(36.0)
                        .margin(Thickness::new(4.0, 2.0, 4.0, 4.0))
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .horizontal_content_alignment(HorizontalAlignment::Left)
                        .on_click(ctx.message(Message::Navigate("Settings")))
                        .content(widgets::padded(
                            0.0,
                            StackPanel::new()
                                .orientation(Orientation::Horizontal)
                                .children((
                                    Border::new()
                                        .width(3.0)
                                        .height(16.0)
                                        .corner_radius(2.0)
                                        .background(if settings_active {
                                            Brush::Theme(ThemeBrush::Accent)
                                        } else {
                                            Brush::Solid(Color::transparent())
                                        })
                                        .content(View::empty()),
                                    Border::new()
                                        .margin(Thickness::new(
                                            8.0,
                                            0.0,
                                            if self.pane_open { 16.0 } else { 0.0 },
                                            0.0,
                                        ))
                                        .content(widgets::small_icon(Icon::Settings)),
                                    widgets::middle(if self.pane_open { "Settings" } else { "" }),
                                )),
                        )),
                ),
                SlotView::new(NavigationViewSlot::Content, content),
            ]);
        let mut layers = vec![navigation];
        layers.extend(self.dialogs(ctx));
        Grid::new().keyed_children(
            layers
                .into_iter()
                .enumerate()
                // Keyed by font, which applies to new controls only.
                .map(|(index, layer)| {
                    KeyedView::new(format!("{index}-{}", self.preferences.font), layer)
                }),
        )
    }
}

/// Cloud items that match the search, in the order shown.
fn visible_cloud<'a>(cloud: &'a [CloudItem], query: &str) -> Vec<&'a CloudItem> {
    cloud
        .iter()
        .filter(|item| torbox::matches_cloud_filter(&item.name, query))
        .collect()
}

fn shift_pressed() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    // The highest bit, the sign, is set while the key is down.
    unsafe { GetAsyncKeyState(i32::from(VK_SHIFT)) < 0 }
}

fn load_popular(
    ctx: &ComponentContext<MediaBox>,
    generation: u64,
    filters: discover::Filters,
    tmdb_key: &str,
) {
    for (kind, _) in views::POPULAR {
        if !filters.includes_kind(kind)
            || (matches!(kind, "Series" | "Movie") && tmdb_key.trim().is_empty())
        {
            continue;
        }
        let key = tmdb_key.to_owned();
        let filters = filters.clone();
        ctx.spawn_background(move |_| {
            Message::PopularDone(generation, kind, discover::popular(kind, &filters, &key, 1))
        });
    }
}

impl MediaBox {
    fn switch_page(&mut self, page: &'static str) {
        if self.page == page {
            return;
        }
        self.status = self.page_messages.switch(self.page, &self.status, page);
        let mut title = self.open_titles.remove(page).unwrap_or_default();
        self.swap_title(&mut title);
        self.open_titles.insert(self.page, title);
        self.page = page;
        self.drag_tab = None;
        self.drag_download = None;
        // The order may have been changed on another page.
        self.sort_torrents();
    }

    /// Exchange the title page on screen with one that was set aside.
    fn swap_title(&mut self, other: &mut OpenTitle) {
        use std::mem::swap;
        swap(&mut self.selected, &mut other.title);
        swap(&mut self.title_view, &mut other.view);
        swap(&mut self.torrent_generation, &mut other.generation);
        swap(&mut self.torrent_progress, &mut other.progress);
        swap(&mut self.torrents, &mut other.torrents);
        swap(&mut self.seadex, &mut other.seadex);
        swap(&mut self.torrent_query, &mut other.query);
        swap(&mut self.torrent_text, &mut other.text);
        swap(&mut self.torrent_limit, &mut other.limit);
        swap(&mut self.torrent_multi_select, &mut other.multi_select);
        swap(&mut self.torrent_selection, &mut other.selection);
        swap(&mut self.torrent_anchor, &mut other.anchor);
    }

    /// Status of a title in the library. Titles from Discover do not carry it.
    fn status_of<'a>(&'a self, title: &'a Title) -> Option<&'a str> {
        self.my_titles
            .iter()
            .chain(&self.refract_titles)
            .find(|known| known.kind == title.kind && known.id == title.id)
            .unwrap_or(title)
            .list_status
            .as_deref()
    }

    /// Everything a connection test depends on.
    fn integration_values(&self, id: &str) -> String {
        match id {
            "AniList" => format!(
                "{}\n{}",
                self.anilist_token, self.preferences.anilist_username
            ),
            "Torbox" => self.torbox_key.clone(),
            "Refract" => self.refract_key.clone(),
            _ => self.tmdb_key.clone(),
        }
    }

    /// Show a message on the library page, unless a title is open on it. The
    /// message line then belongs to that title.
    fn set_library_status(&mut self, message: String) {
        let title_open = if self.page == "My" {
            self.selected.is_some()
        } else {
            self.open_titles
                .get("My")
                .is_some_and(|open| open.title.is_some())
        };
        if !title_open {
            self.set_page_status("My", message);
        }
    }

    /// The status shown for a title on its open pages, which keep a copy of it.
    fn set_known_status(&mut self, title: &Title, status: Option<String>) {
        let same = |known: &Title| known.kind == title.kind && known.id == title.id;
        for open in self.selected.iter_mut().chain(
            self.open_titles
                .values_mut()
                .filter_map(|open| open.title.as_mut()),
        ) {
            if same(open) {
                open.list_status.clone_from(&status);
            }
        }
    }

    /// Take a title out of its list at once and remove it on AniList or Refract.
    fn remove_from_list(&mut self, ctx: &ComponentContext<Self>, title: Title) {
        let anime = title.kind == "Anime";
        let (connected, key, saving) = if anime {
            (
                !self.anilist_token.trim().is_empty(),
                title.id.clone(),
                self.pending_status.contains_key(&title.id),
            )
        } else {
            let key = refract::key(&title.kind, &title.id);
            let saving = self.refract_pending.contains_key(&key);
            (!self.refract_key.trim().is_empty(), key, saving)
        };
        let note = if !connected {
            Some("Connect your account in Settings first")
        } else if saving {
            Some("Still saving the last change")
        } else {
            None
        };
        if let Some(note) = note {
            self.list_note = Some((title.id.clone(), note.into()));
            return;
        }
        let list = if anime {
            &mut self.my_titles
        } else {
            &mut self.refract_titles
        };
        // The entry as it was, to put it back if the removal fails.
        let previous = match list
            .iter()
            .position(|known| known.kind == title.kind && known.id == title.id)
        {
            Some(position) => list.remove(position),
            None => title.clone(),
        };
        self.set_known_status(&title, None);
        let pending = PendingStatus {
            previous: previous.list_status.clone(),
            status: "",
        };
        self.list_note = Some((title.id.clone(), "Removing…".into()));
        if anime {
            self.pending_status.insert(key.clone(), pending);
            let token = self.anilist_token.clone();
            ctx.spawn_background(move |_| {
                let result = anilist::remove(&token, &key);
                Message::ListRemoved(true, key, previous, result)
            });
        } else {
            self.refract_pending.insert(key.clone(), pending);
            let api_key = self.refract_key.clone();
            let refract_id = self.refract_ids.get(&key).cloned();
            ctx.spawn_background(move |_| {
                let result = refract::remove(
                    &api_key,
                    refract_id.as_deref(),
                    &previous.kind,
                    &previous.id,
                );
                Message::ListRemoved(false, key, previous, result)
            });
        }
    }

    /// Move an anime to another list at once and save the change on AniList.
    fn change_list_status(&mut self, ctx: &ComponentContext<Self>, id: &str, status: &'static str) {
        let token = self.anilist_token.clone();
        let saving = self.pending_status.contains_key(id);
        let Some(title) = self.my_titles.iter_mut().find(|title| title.id == id) else {
            return;
        };
        if title.list_status.as_deref() == Some(status) {
            return;
        }
        let message = if token.trim().is_empty() {
            "Connect your AniList account in Settings to change a status".to_owned()
        } else if saving {
            format!("Still saving the last change of {}", title.title)
        } else {
            let previous = title.list_status.replace(status.into());
            let message = format!(
                "Moving {} to {}…",
                title.title,
                widgets::list_status(status)
            );
            let id = id.to_owned();
            self.pending_status
                .insert(id.clone(), PendingStatus { previous, status });
            ctx.spawn_background(move |_| {
                let result = anilist::set_status(&token, &id, status);
                Message::StatusSaved(id, result)
            });
            message
        };
        self.set_library_status(message);
    }

    fn reload_popular(&mut self, ctx: &ComponentContext<Self>) {
        self.popular_generation = self.popular_generation.wrapping_add(1);
        self.popular.clear();
        self.explore_lists.clear();
        if let Some(kind) = self.explore
            && self.filters.includes_kind(kind)
        {
            self.explore_lists.insert(kind, ExploreList::default());
        }
        load_popular(
            ctx,
            self.popular_generation,
            self.filters.clone(),
            &self.tmdb_key,
        );
    }

    /// Load the next part of the list on the explore page. After an error this
    /// only happens when the user asks for it.
    fn load_explore(&mut self, ctx: &ComponentContext<Self>, retry: bool) {
        let Some(kind) = self.explore else {
            return;
        };
        let Some(list) = self.explore_lists.get_mut(kind) else {
            return;
        };
        if list.loading || !list.more || (list.error.is_some() && !retry) {
            return;
        }
        list.error = None;
        list.loading = true;
        let page = list.next_page;
        let generation = self.popular_generation;
        let filters = self.filters.clone();
        let key = self.tmdb_key.clone();
        ctx.spawn_background(move |_| {
            Message::ExploreDone(
                generation,
                kind,
                discover::popular(kind, &filters, &key, page),
            )
        });
    }

    /// Load until the page can be scrolled; from then on scrolling does it.
    fn fill_explore(&mut self, ctx: &ComponentContext<Self>) {
        let Some(list) = self.explore.and_then(|kind| self.explore_lists.get(kind)) else {
            return;
        };
        let layout = ltf_mediabox::layout::poster_layout(self.content_width());
        let rows = list.titles.len() / layout.columns;
        // Covers are half as high again as they are wide, plus the title.
        let height = rows as f64 * (layout.cell_width * 1.46 + 60.0);
        if height < self.window_height + 600.0 {
            self.load_explore(ctx, false);
        }
    }

    fn apply_filters(&mut self, ctx: &ComponentContext<Self>, filters: discover::Filters) {
        if self.filters != filters {
            self.filters = filters;
            self.reload_popular(ctx);
            if !self.query.trim().is_empty() && !self.searching_titles {
                self.status = self.titles_found();
            }
        }
    }

    fn titles_found(&self) -> String {
        let count = self
            .titles
            .iter()
            .filter(|title| self.filters.matches(title))
            .count();
        format!("{count} titles found")
    }

    /// Close the title page and drop results that are still arriving for it.
    fn leave_title(&mut self) {
        self.torrent_generation = 0;
        self.torrent_progress = None;
        self.selected = None;
        self.exit_torrent_selection();
    }

    /// Multi select ends with the last selected torrent.
    fn leave_empty_selection(&mut self) {
        if self.torrent_selection.is_empty() {
            self.exit_torrent_selection();
        }
    }

    fn exit_torrent_selection(&mut self) {
        self.torrent_multi_select = false;
        self.torrent_selection.clear();
        self.torrent_anchor = None;
    }

    fn torrent_filter(&self) -> torrents::TorrentFilter {
        torrents::TorrentFilter {
            text: self.torrent_text.clone(),
            tags: self.applied_tags,
        }
    }

    /// Filters that the buttons currently ask for.
    fn current_tags(&self) -> torrents::Tags {
        if self.preferences.torrent_filters_open {
            self.preferences.torrent_tags
        } else {
            Default::default()
        }
    }

    /// Fade the table out, change its rows, and fade it in again.
    fn fade_to_current_tags(&mut self, ctx: &ComponentContext<Self>) {
        self.filter_generation = self.filter_generation.wrapping_add(1);
        self.table_faded = self.current_tags() != self.applied_tags;
        if self.table_faded {
            let generation = self.filter_generation;
            ctx.spawn_background(move |_| {
                std::thread::sleep(views::FADE);
                Message::ApplyTorrentTags(generation)
            });
        }
    }

    /// Loaded torrents that match the filter, in the order shown.
    fn visible_torrents(&self) -> Vec<&Torrent> {
        let filter = self.torrent_filter();
        let cached_only = filter.tags.contains(torrents::Tag::Cached) && self.shows_cached();
        let excluded = &self.preferences.excluded_words;
        self.torrents
            .iter()
            .filter(|torrent| filter.matches(&torrent.all_names()))
            .filter(|torrent| !torrents::has_excluded_word(&torrent.all_names(), excluded))
            .filter(|torrent| !cached_only || self.is_cached(&torrent.magnet) == Some(true))
            .collect()
    }

    fn visible_hashes(&self) -> Vec<String> {
        self.visible_torrents()
            .into_iter()
            .filter_map(|torrent| torrents::magnet_info_hash(&torrent.magnet))
            .collect()
    }

    fn selected_magnets(&self) -> Vec<String> {
        self.torrents
            .iter()
            .filter(|torrent| {
                torrents::magnet_info_hash(&torrent.magnet)
                    .is_some_and(|hash| self.torrent_selection.contains(&hash))
            })
            .map(|torrent| torrent.magnet.clone())
            .collect()
    }

    /// Ask every provider for `query` and show the results of the open title.
    fn start_torrent_search(&mut self, ctx: &ComponentContext<Self>, query: String) {
        self.last_torrent_generation += 1;
        let generation = self.last_torrent_generation;
        self.torrent_generation = generation;
        self.torrent_query.clone_from(&query);
        let preferences = self.preferences.clone();
        let series = self
            .selected
            .as_ref()
            .filter(|title| title.kind == "Series")
            .map(|title| title.id.clone());
        let kind = self
            .selected
            .as_ref()
            .map_or_else(String::new, |title| title.kind.clone());
        let tmdb_key = self.tmdb_key.clone();
        let open = self
            .selected
            .as_ref()
            .map(|title| (title.kind.clone(), title.id.clone()));
        self.exit_torrent_selection();
        self.torrents.clear();
        self.seadex = None;
        // SeaDex says which anime releases are the best.
        if let Some((_, id)) = open.as_ref().filter(|(kind, _)| kind == "Anime") {
            let id = id.clone();
            ctx.spawn_background(move |_| {
                Message::SeaDexDone(generation, ltf_mediabox::seadex::lookup(&id).ok().flatten())
            });
        }
        self.torrent_limit = TORRENT_PAGE;
        self.status = "Searching torrents…".into();
        let (sender, receiver) = std::sync::mpsc::channel();
        self.torrent_progress = Some(receiver);
        ctx.spawn_background(move |_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            Message::TorrentPoll(generation)
        });
        ctx.spawn_background(move |_| {
            let result = torrents::search_title_with_progress(
                &query,
                &kind,
                || {
                    series
                        .as_deref()
                        .and_then(|id| catalog::series_imdb_id(id, &tmdb_key))
                },
                || {
                    open.as_ref()
                        .and_then(|(kind, id)| ltf_mediabox::stremio::target(kind, id, &tmdb_key))
                },
                || {
                    open.as_ref()
                        .filter(|(kind, _)| kind == "Anime")
                        .map(|(_, id)| ltf_mediabox::anilist::other_titles(id))
                        .unwrap_or_default()
                },
                &preferences,
                |batch| {
                    let _ = sender.send(batch);
                },
            );
            Message::TorrentDone(generation, result)
        });
    }

    fn sort_torrents(&mut self) {
        if let Some((column, descending)) = self.preferences.torrent_sort {
            torrents::sort_by(&mut self.torrents, column, descending);
        }
        // SeaDex picks come first, best before alternatives; the chosen
        // order stays within each group.
        if let Some(entry) = &self.seadex {
            self.torrents.sort_by_key(|torrent| {
                torrents::magnet_info_hash(&torrent.magnet)
                    .and_then(|hash| entry.mark(&hash))
                    .map_or(2, |mark| mark as u8)
            });
        }
    }

    /// The SeaDex entry of the open anime and its release for a torrent.
    fn seadex_release(
        &self,
        torrent: &Torrent,
    ) -> Option<(&ltf_mediabox::seadex::Entry, &ltf_mediabox::seadex::Release)> {
        let hash = torrents::magnet_info_hash(&torrent.magnet)?;
        let entry = self.seadex.as_ref()?;
        Some((entry, entry.release(&hash)?))
    }

    /// What Ctrl+A does on the current page.
    fn select_all_shortcut(&self) -> Option<Message> {
        if self.selected.is_some() {
            self.torrent_multi_select
                .then_some(Message::ToggleAllTorrents)
        } else {
            (self.page == "Torbox" && self.multi_select).then_some(Message::ToggleAllCloud)
        }
    }

    fn exit_multi_select(&mut self) {
        self.multi_select = false;
        self.selection_anchor = None;
        self.cloud_selection.clear();
        self.confirm_delete_selected = false;
    }

    /// Store a switch or list choice at once. Text fields keep their saved
    /// value until "Save settings" validates them.
    /// Check and save the typed settings. A value that cannot be used is
    /// reported and nothing is saved until it is fixed.
    fn save_typed(&mut self, ctx: &ComponentContext<Self>) {
        let report = |this: &mut Self, error: String| {
            this.status.clone_from(&error);
            this.typed_error = Some(error);
        };

        if !self.preferences_writable {
            report(
                self,
                "Settings could not be loaded; the existing file was not overwritten.".into(),
            );
            return;
        }
        let limit = self.concurrency.parse::<usize>().ok();
        if !limit.is_some_and(|value| (1..=20).contains(&value)) {
            report(self, "Concurrent downloads must be between 1 and 20".into());
            return;
        }
        let limit = limit.unwrap_or(3);
        let sync_interval = match settings::validate_intervals(
            &self.preferences.search_delay_ms.to_string(),
            &self.sync_interval_input,
        ) {
            Ok((_, sync_interval)) => sync_interval,
            Err(error) => {
                report(self, error.into());
                return;
            }
        };
        if let Err(error) = settings::validate_download_folder(&self.folder) {
            report(self, error.into());
            return;
        }
        self.preferences.sync_interval_seconds = sync_interval;
        if let Err(error) = ltf_mediabox::tray::configure(
            self.preferences.close_to_tray,
            self.preferences.minimize_to_tray,
        ) {
            report(self, error);
            return;
        }
        for (id, name, _) in settings::PROVIDERS {
            if let Err(error) = self.preferences.provider_base(id) {
                report(self, format!("{name}: {error}"));
                return;
            }
        }
        self.preferences.download_folder.clone_from(&self.folder);
        self.preferences.max_concurrent = limit;
        let keys = Credentials {
            torbox: self.torbox_key.trim().into(),
            tmdb: self.tmdb_key.trim().into(),
            anilist: self.anilist_token.trim().into(),
            anilist_client_id: self.anilist_client_id.trim().into(),
            refract: self.refract_key.trim().into(),
        };
        let providers_changed = self.preferences.providers != self.saved_preferences.providers;
        let saved = credentials::path()
            .and_then(|path| credentials::save_to(&path, &keys))
            .and_then(|_| transfer::set_max_concurrent(limit).map_err(str::to_owned))
            .and_then(|_| settings::save(&self.preferences));
        if let Err(error) = saved {
            report(self, error);
            return;
        }
        self.saved_preferences = self.preferences.clone();
        // A message about an earlier value that could not be saved is gone.
        if let Some(error) = self.typed_error.take()
            && self.status == error
        {
            self.status.clear();
        }
        let previous = std::mem::replace(&mut self.saved_keys, keys);
        // Only what the changed values affect is loaded again.
        if previous.tmdb != self.saved_keys.tmdb || previous.anilist != self.saved_keys.anilist {
            self.reload_popular(ctx);
        }
        if previous.torbox != self.saved_keys.torbox && !self.torbox_key.trim().is_empty() {
            self.request_cloud_refresh(ctx, true);
        }
        if providers_changed && self.settings_tab == "Search" {
            self.check_providers(ctx);
        }
    }

    /// Install a found update once nothing is downloading, so no transfer
    /// is cut short by the restart.
    fn install_if_idle(&mut self, ctx: &ComponentContext<Self>) {
        if !self.install_when_idle || self.update_busy {
            return;
        }
        let downloading = self
            .downloads
            .iter()
            .any(|download| matches!(download.control.state(), State::Queued | State::Running));
        if downloading {
            if let Some(release) = &self.update {
                self.update_note = format!(
                    "Version {} installs when the downloads finish",
                    release.version
                );
            }
            return;
        }
        self.update(Message::InstallUpdate(false), ctx);
    }

    fn autosave(&mut self) {
        if !self.preferences_writable {
            self.status =
                "Settings could not be loaded; the existing file was not overwritten.".into();
            return;
        }
        let next = self
            .preferences
            .with_typed_values_from(&self.saved_preferences);
        match settings::save(&next) {
            Ok(()) => self.saved_preferences = next,
            Err(error) => self.status = error,
        }
    }

    fn apply_tray(&mut self) {
        match ltf_mediabox::tray::configure(
            self.preferences.close_to_tray,
            self.preferences.minimize_to_tray,
        ) {
            Ok(()) => self.autosave(),
            Err(error) => self.status = error,
        }
    }

    fn delete_cloud_item(&mut self, ctx: &ComponentContext<Self>, item: CloudItem) {
        let key = self.torbox_key.clone();
        let revision = self.cloud_account_revision;
        // Gone from the list at once; it returns if Torbox refuses.
        let removed = item.key();
        self.cloud.retain(|item| item.key() != removed);
        self.expanded_cloud.remove(&removed);
        self.hide_deleted(removed, 300);
        self.status = format!("Deleting {}…", item.name);
        ctx.spawn_background(move |_| {
            let result = torbox::delete(&key, &item);
            Message::CloudDeleted(revision, item.key(), result)
        });
    }

    fn retry_download(&mut self, control: &Control) -> Result<(), String> {
        let Some(index) = find_download_index(&self.downloads, control) else {
            return Ok(());
        };
        if let Some(error) = queue::account_error(
            &self.downloads[index].record,
            self.torbox_fingerprint.as_deref(),
        ) {
            return Err(error.into());
        }
        if has_destination_conflict(&self.downloads, control) {
            return Err("Another download already uses this destination".into());
        }
        let download = &mut self.downloads[index];
        if download.control.state() != State::Failed {
            return Ok(());
        }
        download.control = download.control.successor();
        download.record.failed = false;
        download.worker_started = true;
        let record = download.record.clone();
        let control = download.control.clone();
        if let Err(error) = self.persist_queue() {
            control.fail(&error);
            return Err(error);
        }
        self.retrying.push(control.clone());
        start_download_worker(record, self.torbox_key.clone(), control);
        Ok(())
    }

    /// Take messages away a few seconds after they appeared.
    fn expire_messages(&mut self) {
        let now = std::time::Instant::now();
        let working = self.torrent_progress.is_some()
            || self.status == RETRYING_ONE
            || self.status == RETRYING_PACK
            || self.lasting.contains(&self.status);
        if !working && self.status_seen.is_over(self.page, &self.status, now) {
            self.status.clear();
        }
        if let Some((id, note)) = &self.list_note
            && self.note_seen.is_over(id, note, now)
        {
            self.list_note = None;
        }
    }

    /// Show a message that stays as long as nothing replaces it.
    fn set_lasting_status(&mut self, page: &'static str, message: impl Into<String>) {
        let message = message.into();
        self.lasting.insert(message.clone());
        self.set_page_status(page, message);
    }

    /// Take the retry message away once none of those downloads is running.
    fn end_retry_message(&mut self) {
        self.retrying
            .retain(|control| matches!(control.state(), State::Queued | State::Running));
        if !self.retrying.is_empty() {
            return;
        }
        let shown = if self.page == "Downloads" {
            self.status.clone()
        } else {
            self.page_messages.get("Downloads")
        };
        // Another message may have taken its place meanwhile.
        if shown == RETRYING_ONE || shown == RETRYING_PACK {
            self.set_page_status("Downloads", "");
        }
    }

    /// Stop transfers and take them off the list. Finished files are kept;
    /// partial data is deleted.
    fn remove_downloads(&mut self, controls: &[Control]) {
        for control in controls {
            let Some(index) = find_download_index(&self.downloads, control) else {
                continue;
            };
            let download = self.downloads.remove(index);
            let state = control.state();
            // An active worker deletes its own partial file when it stops.
            let active = download.worker_started
                && matches!(state, State::Queued | State::Running | State::Paused);
            control.set(State::Cancelled);
            if state != State::Completed && !active {
                let _ = std::fs::remove_file(transfer::partial_path(&download.path));
            }
        }
        if let Err(error) = self.persist_queue() {
            self.status = error;
        }
    }

    fn set_page_status(&mut self, page: &'static str, message: impl Into<String>) {
        self.page_messages
            .publish(self.page, &mut self.status, page, message.into());
    }

    fn providers_stale(&self) -> bool {
        !self.providers_checking
            && self
                .providers_checked
                .is_none_or(|time| time.elapsed() > std::time::Duration::from_secs(120))
    }

    /// Ask every enabled torrent source at once.
    fn check_providers(&mut self, ctx: &ComponentContext<Self>) {
        if self.providers_checking {
            return;
        }
        self.providers_checking = true;
        let settings = self.preferences.clone();
        ctx.spawn_background(move |_| {
            Message::ProvidersChecked(torrents::check_providers(&settings))
        });
    }

    /// Downloads of the files of a Torbox item.
    fn downloads_of<'a>(&'a self, item: &'a CloudItem) -> impl Iterator<Item = &'a Download> {
        self.downloads.iter().filter(move |download| {
            download.record.item.kind == item.kind && download.record.item.id == item.id
        })
    }

    /// Replace estimated sizes with the real ones Torbox gave.
    fn apply_cached_sizes(&mut self) {
        let mut changed = false;
        for torrent in &mut self.torrents {
            if torrent.estimate.is_some()
                && let Some(size) = torrents::magnet_info_hash(&torrent.magnet)
                    .and_then(|hash| self.cached_sizes.get(&hash))
            {
                torrent.size = *size;
                torrent.estimate = None;
                changed = true;
            }
        }
        if changed {
            self.sort_torrents();
        }
    }

    /// Whether Torbox has the torrent of a magnet; `None` while unknown.
    fn is_cached(&self, magnet: &str) -> Option<bool> {
        if !self.shows_cached() {
            return None;
        }
        let hash = torrents::magnet_info_hash(magnet)?;
        self.cached.get(&hash).map(|(cached, _)| *cached)
    }

    fn shows_cached(&self) -> bool {
        self.preferences.check_cached && !self.torbox_key.trim().is_empty()
    }

    /// Ask Torbox about the torrents that were not checked in the last hour.
    fn check_cached(&mut self, ctx: &ComponentContext<Self>) {
        let now = std::time::Instant::now();
        if !self.shows_cached() || self.cached_pause.is_some_and(|until| until > now) {
            return;
        }
        let fresh = std::time::Duration::from_secs(3600);
        let mut hashes = self
            .torrents
            .iter()
            .filter_map(|torrent| torrents::magnet_info_hash(&torrent.magnet))
            .filter(|hash| {
                !self.cached_pending.contains(hash)
                    && self
                        .cached
                        .get(hash)
                        .is_none_or(|(_, time)| time.elapsed() > fresh)
            })
            .collect::<Vec<_>>();
        hashes.sort_unstable();
        hashes.dedup();
        if hashes.is_empty() {
            return;
        }
        self.cached_pending.extend(hashes.iter().cloned());
        let key = self.torbox_key.clone();
        ctx.spawn_background(move |_| {
            let result = torbox::check_cached(&key, &hashes);
            Message::CachedChecked(hashes, result)
        });
    }

    /// What a search learned about the sources it asked.
    fn note_health(&mut self, health: std::collections::BTreeMap<String, Option<String>>) {
        for (id, error) in health {
            self.provider_health.insert(
                id,
                ProviderState {
                    error,
                    millis: None,
                },
            );
        }
    }

    fn apply_details(&self, title: &mut Title) {
        if let Some(details) = self
            .refract_details
            .get(&refract::key(&title.kind, &title.id))
        {
            title.poster.clone_from(&details.poster);
            title.description.clone_from(&details.description);
        }
    }

    fn request_refract(&mut self, ctx: &ComponentContext<Self>) {
        self.refract_generation = self.refract_generation.wrapping_add(1);
        let key = self.refract_key.clone();
        if key.trim().is_empty() {
            self.loading_refract = false;
            self.set_page_status("Shows", "");
            self.set_page_status("Movies", "");
            return;
        }
        self.loading_refract = true;
        self.set_page_status("Shows", "Loading Refract…");
        self.set_page_status("Movies", "Loading Refract…");
        let generation = self.refract_generation;
        ctx.spawn_background(move |_| Message::RefractDone(generation, refract::library(&key)));
    }

    /// Look up the posters of some titles, those of the shown list first.
    fn resolve_details(&mut self, ctx: &ComponentContext<Self>) {
        if self.resolving_details || self.tmdb_key.trim().is_empty() {
            return;
        }
        let (kind, filter) = if self.page == "Movies" {
            ("Movie", self.movie_filter)
        } else {
            ("Series", self.show_filter)
        };
        let shown = |title: &&Title| {
            title.kind == kind
                && (filter == ALL_STATUSES || title.list_status.as_deref() == Some(filter))
        };
        let missing = |title: &&Title| {
            let key = refract::key(&title.kind, &title.id);
            !self.refract_details.contains_key(&key) && !self.details_failed.contains(&key)
        };
        // One round of requests for the covers on screen, more for the rest.
        let on_screen = self
            .refract_titles
            .iter()
            .filter(shown)
            .take(48)
            .any(|title| missing(&title));
        let size = if on_screen { 16 } else { 64 };
        let wanted = self
            .refract_titles
            .iter()
            .filter(shown)
            .chain(self.refract_titles.iter())
            .filter(missing)
            .map(|title| (title.kind.clone(), title.id.clone()))
            .fold(Vec::new(), |mut list, title| {
                if list.len() < size && !list.contains(&title) {
                    list.push(title);
                }
                list
            });
        if wanted.is_empty() {
            return;
        }
        self.resolving_details = true;
        let key = self.tmdb_key.clone();
        ctx.spawn_background(move |_| {
            let found = refract::fetch_details(&key, &wanted);
            let asked = wanted
                .iter()
                .map(|(kind, id)| refract::key(kind, id))
                .collect();
            Message::RefractDetails(asked, found)
        });
    }

    /// Move a series or movie to another status at once and save it on Refract.
    fn change_refract_status(
        &mut self,
        ctx: &ComponentContext<Self>,
        key: &str,
        status: &'static str,
    ) {
        let api_key = self.refract_key.clone();
        let saving = self.refract_pending.contains_key(key);
        let refract_id = self.refract_ids.get(key).cloned();
        let Some(title) = self
            .refract_titles
            .iter_mut()
            .find(|title| refract::key(&title.kind, &title.id) == key)
        else {
            return;
        };
        if title.list_status.as_deref() == Some(status) {
            return;
        }
        let message = if api_key.trim().is_empty() {
            "Connect Refract in Settings to change a status".to_owned()
        } else if !refract::statuses(&title.kind).contains(&status) {
            "A movie can only be planned or completed".to_owned()
        } else if saving {
            format!("Still saving the last change of {}", title.title)
        } else {
            let previous = title.list_status.replace(status.into());
            let message = format!(
                "Moving {} to {}…",
                title.title,
                widgets::list_status(status)
            );
            let (kind, id, key) = (title.kind.clone(), title.id.clone(), key.to_owned());
            self.refract_pending
                .insert(key.clone(), PendingStatus { previous, status });
            ctx.spawn_background(move |_| {
                let result =
                    refract::set_status(&api_key, refract_id.as_deref(), &kind, &id, status);
                Message::RefractSaved(key, result)
            });
            message
        };
        let page = refract::page(&kind_of_key(key));
        self.set_page_status(page, message);
    }

    fn request_library(&mut self, ctx: &ComponentContext<Self>) {
        self.library_generation = self.library_generation.wrapping_add(1);
        self.loading_library = false;
        let generation = self.library_generation;
        let token = self.anilist_token.clone();
        let username = self.preferences.anilist_username.clone();
        if token.trim().is_empty() && username.trim().is_empty() {
            self.set_page_status("My", "");
            return;
        }
        self.loading_library = true;
        self.set_page_status("My", "Loading AniList…");
        ctx.spawn_background(move |_| {
            Message::LibraryDone(
                generation,
                if token.trim().is_empty() {
                    anilist::public_library(&username)
                } else {
                    anilist::library(&token)
                },
            )
        });
    }

    fn delete_selected_cloud(&mut self, ctx: &ComponentContext<Self>) {
        let items = self
            .cloud
            .iter()
            .filter(|item| self.cloud_selection.contains(item))
            .cloned()
            .collect::<Vec<_>>();
        if items.is_empty() {
            self.status = "No selected cloud items are available".into();
            return;
        }
        let key = self.torbox_key.clone();
        let revision = self.cloud_account_revision;
        // Deleted items leave the list at once; the refresh that follows
        // brings back any that Torbox could not delete.
        let removed = std::mem::take(&mut self.cloud_selection);
        self.cloud.retain(|item| !removed.contains(item));
        for item in &items {
            self.hide_deleted(item.key(), 300);
        }
        self.exit_multi_select();
        self.status = "Deleting selected items from Torbox…".into();
        ctx.spawn_background(move |_| {
            let errors = match torbox::TorboxClient::new() {
                Ok(client) => client
                    .delete_many(&key, &items)
                    .into_iter()
                    .map(|(name, error)| format!("{name}: {error}"))
                    .collect(),
                Err(error) => vec![error],
            };
            Message::BulkDeleteDone(revision, errors)
        });
    }

    fn resume_download(&mut self, control: &Control) -> Result<(), &'static str> {
        let Some(index) = find_download_index(&self.downloads, control) else {
            return Ok(());
        };
        if control.state() != State::Paused {
            return Ok(());
        }
        if let Some(error) = queue::account_error(
            &self.downloads[index].record,
            self.torbox_fingerprint.as_deref(),
        ) {
            return Err(error);
        }
        if has_destination_conflict(&self.downloads, control) {
            return Err("Another download already uses this destination");
        }
        let download = &mut self.downloads[index];
        if download.worker_started {
            download.control.resume();
        } else {
            download.control.set(State::Queued);
            download.worker_started = true;
            start_download_worker(
                download.record.clone(),
                self.torbox_key.clone(),
                download.control.clone(),
            );
        }
        Ok(())
    }

    fn schedule_queue_tick(&mut self, ctx: &ComponentContext<Self>) {
        if self.queue_tick.request() {
            let watched = self.page == "Downloads" && self.window_shown;
            let interval = std::time::Duration::from_millis(if watched { 400 } else { 1000 });
            ctx.spawn_background(move |_| {
                std::thread::sleep(interval);
                Message::Tick
            });
        }
    }

    fn recently_deleted(&self, key: &CloudKey) -> bool {
        self.cloud_deleted
            .get(key)
            .is_some_and(|until| *until > std::time::Instant::now())
    }

    /// Torbox may report an item for a few seconds after it was deleted.
    fn hide_deleted(&mut self, key: CloudKey, seconds: u64) {
        self.cloud_deleted.insert(
            key,
            std::time::Instant::now() + std::time::Duration::from_secs(seconds),
        );
    }

    fn request_cloud_refresh(&mut self, ctx: &ComponentContext<Self>, force: bool) {
        if self.torbox_key.trim().is_empty() {
            self.set_lasting_status("Torbox", "Set your Torbox API key in Settings");
            return;
        }
        if self.cloud_refresh.request(force) {
            let key = self.torbox_key.clone();
            ctx.spawn_background(move |_| Message::CloudDone(torbox::list(&key)));
        }
    }

    fn persist_queue(&self) -> Result<(), String> {
        if !self.queue_writable {
            return Err("Download queue is invalid; it was not overwritten".into());
        }
        let records = self
            .downloads
            .iter()
            .filter(|download| {
                !matches!(
                    download.control.state(),
                    State::Completed | State::Cancelled
                )
            })
            .map(|download| {
                let mut record = download.record.clone();
                record.failed = download.control.state() == State::Failed;
                record
            })
            .collect::<Vec<_>>();
        // Written only when something changed, not at every look at the progress.
        let text = serde_json::to_string(&records).unwrap_or_default();
        if *self.saved_queue.borrow() != text {
            queue::save_to(&queue::path()?, &records)?;
            *self.saved_queue.borrow_mut() = text;
        }
        Ok(())
    }
}

/// Folder with the settings, keys, and cached lists.
fn data_folder() -> Result<PathBuf, String> {
    settings::config_path().and_then(|path| {
        path.parent()
            .map(std::path::Path::to_path_buf)
            .ok_or_else(|| "Cannot locate the app data folder".into())
    })
}

/// Ask where to save, then write everything the app keeps, encrypted.
fn export_user_data(password: &str) -> Result<Option<PathBuf>, String> {
    use ltf_mediabox::backup;
    let Some(path) = rfd::FileDialog::new()
        .set_title("Export user data")
        .add_filter("LTF MediaBox export", &[backup::EXTENSION])
        .set_file_name(format!("LTF MediaBox user data.{}", backup::EXTENSION))
        .save_file()
    else {
        return Ok(None);
    };
    let keys = credentials::path()
        .and_then(|path| credentials::load_from(&path))?
        .unwrap_or_default();
    let data = backup::seal(&backup::collect(&data_folder()?, keys)?, password)?;
    std::fs::write(&path, data).map_err(|_| "Cannot write the export file")?;
    Ok(Some(path))
}

/// Put the downloaded version in place and start it; this one ends.
fn restart_into_update(downloaded: &std::path::Path, asked: bool) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, SW_HIDE, SW_SHOW, ShowWindow,
    };
    let app = std::env::current_exe().map_err(|_| "Cannot locate the app to update it")?;
    ltf_mediabox::update::install(downloaded, &app)?;
    let window = ltf_mediabox::tray::main_window();
    unsafe {
        if asked {
            // Only the app in front can hand that place to the new copy.
            AllowSetForegroundWindow(ASFW_ANY);
        }
        ShowWindow(window, SW_HIDE);
    }
    let mut start = std::process::Command::new(&app);
    start
        .arg("--after-update")
        .arg(std::process::id().to_string());
    if !asked {
        start.arg(ltf_mediabox::startup::IN_BACKGROUND);
    }
    if start.spawn().is_err() {
        unsafe { ShowWindow(window, SW_SHOW) };
        return Err("The update is installed. Close and start the app again to use it.".into());
    }
    let _ = ltf_mediabox::tray::configure(false, false);
    std::process::exit(0);
}

/// Replace the app data with an import and start the app again, so nothing
/// of this session writes over it.
fn finish_import(bundle: &ltf_mediabox::backup::Bundle) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, SW_HIDE, SW_SHOW, ShowWindow,
    };
    let folder = data_folder()?;
    let app = std::env::current_exe().map_err(|_| "Cannot locate the app to restart it")?;
    let window = ltf_mediabox::tray::main_window();
    // Hidden first: the window would otherwise save its own placement. Only
    // the app in front can hand that place to the new copy.
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
        ShowWindow(window, SW_HIDE);
    }
    if let Err(error) = ltf_mediabox::backup::restore(bundle, &folder) {
        unsafe { ShowWindow(window, SW_SHOW) };
        return Err(format!("Import incomplete: {error}"));
    }
    let started = std::process::Command::new(app)
        .arg("--after-import")
        .arg(std::process::id().to_string())
        .spawn();
    if started.is_err() {
        unsafe { ShowWindow(window, SW_SHOW) };
        return Err("User data imported. Close and start the app again to use it.".into());
    }
    let _ = ltf_mediabox::tray::configure(false, false);
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_go_away_after_a_few_seconds() {
        let start = std::time::Instant::now();
        let at = |seconds| start + std::time::Duration::from_secs(seconds);
        let mut seen = Seen::default();
        assert!(!seen.is_over("My", "Title moved to Completed", at(0)));
        assert!(!seen.is_over("My", "Title moved to Completed", at(2)));
        assert!(seen.is_over("My", "Title moved to Completed", at(4)));
        // A new message gets its own time.
        assert!(!seen.is_over("My", "Other moved to Watching", at(4)));
        assert!(!seen.is_over("My", "Other moved to Watching", at(6)));
        // Work in progress stays.
        assert!(!seen.is_over("My", "Moving Title to Completed…", at(20)));
        assert!(!seen.is_over("My", "Moving Title to Completed…", at(90)));
        let long = "x".repeat(100);
        assert!(!seen.is_over("My", &long, at(100)));
        assert!(!seen.is_over("My", &long, at(106)));
        assert!(seen.is_over("My", &long, at(108)));
    }

    #[test]
    fn add_field_takes_one_magnet_or_link_per_line() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
        let mut form = AddForm {
            link: format!("{magnet}\n\n  https://mega.nz/file/x  \n"),
            ..Default::default()
        };
        assert_eq!(form.entries(), [magnet, "https://mega.nz/file/x"]);
        assert!(form.is_ready() && form.has_web_link());
        form.link = format!("{magnet}\rmagnet:?xt=urn:btih:abc");
        assert_eq!(form.first_problem().map(|(line, _)| line), Some(2));
        assert!(!form.is_ready() && !form.has_web_link());
        form.link = "  ".into();
        assert!(!form.is_ready());
    }
    use ltf_mediabox::torbox::CloudFile;

    fn download(name: &str) -> Download {
        let file = CloudFile {
            id: 1,
            name: name.into(),
            size: 1,
        };
        let item = CloudItem {
            id: 1,
            name: "Pack".into(),
            kind: "torrent".into(),
            state: "ready".into(),
            queued: false,
            ready: true,
            files: vec![file.clone()],
        };
        Download {
            name: name.into(),
            path: PathBuf::from(name),
            control: Control::default(),
            record: QueueRecord {
                item,
                file,
                destination: name.into(),
                failed: false,
                pack: None,
                account: None,
            },
            worker_started: false,
        }
    }

    #[test]
    fn queued_actions_follow_transfer_identity_not_row_position() {
        let first = download("first");
        let second = download("second");
        let first_action = first.control.clone();
        let second_action = second.control.clone();
        let mut rows = vec![first, second];
        rows.remove(0);
        assert_eq!(find_download_index(&rows, &first_action), None);
        assert_eq!(find_download_index(&rows, &second_action), Some(0));
        rows[0].control = Control::default();
        assert_eq!(find_download_index(&rows, &second_action), None);
    }

    #[test]
    fn restored_duplicate_destinations_cannot_resume_together() {
        let first = download("same-file");
        let second = download("same-file");
        first.control.set(State::Paused);
        second.control.set(State::Paused);
        let first_control = first.control.clone();
        let second_control = second.control.clone();
        let rows = vec![first, second];
        assert!(has_destination_conflict(&rows, &first_control));
        assert!(has_destination_conflict(&rows, &second_control));
        second_control.set(State::Cancelled);
        assert!(!has_destination_conflict(&rows, &first_control));
    }

    #[test]
    fn downloads_move_as_whole_entries() {
        let group = queue::PackGroup {
            id: "pack".into(),
            name: "Pack".into(),
            folder: "C:\\Downloads".into(),
        };
        let mut rows = ["a", "one", "b", "two", "c"].map(download).to_vec();
        for index in [1, 3] {
            rows[index].record.pack = Some(group.clone());
        }
        let names = |rows: &[Download]| {
            rows.iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let (a, c) = (rows[0].group(), rows[4].group());
        assert!(move_download(&mut rows, &c, &a));
        assert_eq!(names(&rows), "c a one b two");
        assert!(move_download(&mut rows, &c, "pack"));
        assert_eq!(names(&rows), "a one b two c");
        assert!(move_download(&mut rows, "pack", &a));
        assert_eq!(names(&rows), "one two a b c");
        assert!(!move_download(&mut rows, "pack", "pack"));
        assert!(!move_download(&mut rows, "gone", &a));
    }

    #[test]
    fn pack_members_remain_grouped_after_interleaved_transfers() {
        let group = queue::PackGroup {
            id: "group-a".into(),
            name: "Pack".into(),
            folder: "C:\\Downloads".into(),
        };
        let mut first = download("one");
        first.record.pack = Some(group.clone());
        let single = download("single");
        let mut second = download("two");
        second.record.pack = Some(group);
        let rows = vec![first, single, second];
        let groups = grouped_downloads(&rows);
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[0]
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["one", "two"]
        );
        assert_eq!(groups[1][0].name, "single");
    }

    #[test]
    fn configured_accent_uses_saved_rgb_and_falls_back_for_invalid_values() {
        let mut settings = AppSettings::default();
        settings.accent_color = "#12AB34".into();
        assert_eq!(configured_accent(&settings), Color::rgb(0x12, 0xab, 0x34));
        settings.accent_color = "invalid".into();
        assert_eq!(configured_accent(&settings), Color::rgb(59, 130, 246));
    }

    #[test]
    fn background_status_is_scoped_to_its_own_page() {
        let mut messages = PageMessages::default();
        let mut visible = "Searching titles...".to_owned();
        messages.publish("Discover", &mut visible, "Torbox", "2 cloud items".into());
        assert_eq!(visible, "Searching titles...");
        visible = messages.switch("Discover", &visible, "Torbox");
        assert_eq!(visible, "2 cloud items");
        messages.publish("Torbox", &mut visible, "My", "3 unfinished anime".into());
        assert_eq!(visible, "2 cloud items");
        visible = messages.switch("Torbox", &visible, "My");
        assert_eq!(visible, "3 unfinished anime");
    }
}
