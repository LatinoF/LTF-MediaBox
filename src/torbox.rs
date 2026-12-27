use crate::catalog::http;
use serde_json::{Value, json};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CloudFile {
    pub id: u64,
    pub name: String,
    pub size: u64,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CloudItem {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub state: String,
    pub queued: bool,
    #[serde(default)]
    pub ready: bool,
    pub files: Vec<CloudFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CloudKey {
    pub kind: String,
    pub id: u64,
    pub queued: bool,
}

impl CloudItem {
    pub fn key(&self) -> CloudKey {
        CloudKey {
            kind: self.kind.clone(),
            id: self.id,
            queued: self.queued,
        }
    }
}

pub fn find_item<'a>(items: &'a [CloudItem], key: &CloudKey) -> Option<&'a CloudItem> {
    items.iter().find(|item| item.key() == *key)
}

pub fn find_file<'a>(
    items: &'a [CloudItem],
    key: &CloudKey,
    file_id: u64,
) -> Option<(&'a CloudItem, &'a CloudFile)> {
    let item = find_item(items, key)?;
    let file = item.files.iter().find(|file| file.id == file_id)?;
    Some((item, file))
}

pub fn should_confirm_deletion(preference: &str) -> bool {
    preference != "direct"
}

pub fn matches_cloud_filter(name: &str, query: &str) -> bool {
    name.to_lowercase().contains(&query.trim().to_lowercase())
}

/// Execute a bulk delete with bounded concurrency, returning failures in
/// selection order. Each item is attempted exactly once.
/// Deletions sent at the same time, well below the Torbox rate limit.
pub const DELETE_WORKERS: usize = 10;

pub fn delete_many_with<F>(
    items: &[CloudItem],
    max_workers: usize,
    delete: F,
) -> Vec<(String, String)>
where
    F: Fn(&CloudItem) -> Result<(), String> + Sync,
{
    if items.is_empty() {
        return Vec::new();
    }
    let workers = max_workers.clamp(1, DELETE_WORKERS).min(items.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut failures = std::thread::scope(|scope| {
        let (sender, receiver) = std::sync::mpsc::channel();
        for _ in 0..workers {
            let sender = sender.clone();
            let next = &next;
            let delete = &delete;
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    if let Err(error) = delete(item) {
                        let _ = sender.send((index, item.name.clone(), error));
                    }
                }
            });
        }
        drop(sender);
        receiver.into_iter().collect::<Vec<_>>()
    });
    failures.sort_by_key(|(index, _, _)| *index);
    failures
        .into_iter()
        .map(|(_, name, error)| (name, error))
        .collect()
}

#[derive(Default)]
pub struct CloudSelection(crate::selection::Selection<CloudKey>);
impl CloudSelection {
    pub fn contains(&self, item: &CloudItem) -> bool {
        self.0.contains(&item.key())
    }
    pub fn toggle(&mut self, item: &CloudItem) {
        self.0.toggle(&item.key());
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn select(&mut self, item: &CloudItem) {
        self.0.insert(item.key());
    }
    pub fn toggle_range(&mut self, visible: &[&CloudItem], from: &CloudKey, to: &CloudKey) -> bool {
        self.0.toggle_range(&keys(visible), from, to)
    }
    pub fn toggle_all(&mut self, visible: &[&CloudItem]) {
        self.0.toggle_all(&keys(visible));
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn retain_present(&mut self, items: &[CloudItem]) {
        let keys: std::collections::BTreeSet<_> = items.iter().map(CloudItem::key).collect();
        self.0.retain(|key| keys.contains(key));
    }
}

fn keys(items: &[&CloudItem]) -> Vec<CloudKey> {
    items.iter().map(|item| item.key()).collect()
}

pub fn cache_path() -> Result<std::path::PathBuf, String> {
    directories::ProjectDirs::from("", "LTF", "LTF MediaBox")
        .map(|d| d.data_dir().join("cloud_cache.json"))
        .ok_or_else(|| "Cannot locate cloud cache".into())
}
/// Store cached cloud data separately for each credential without writing the
/// credential itself to disk. Legacy unscoped cache files are left untouched.
pub fn account_cache_path(key: &str) -> Result<std::path::PathBuf, String> {
    let fingerprint = account_fingerprint(key)?;
    let base = cache_path()?;
    Ok(base.with_file_name(format!("cloud_cache-{fingerprint}.json")))
}

pub fn account_fingerprint(key: &str) -> Result<String, String> {
    if key.trim().is_empty() {
        return Err("Set your Torbox API key in Settings".into());
    }
    let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
    let fingerprint: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    Ok(fingerprint)
}

/// Coalesce refreshes and discard results made obsolete by a mutation or key change.
#[derive(Default)]
pub struct RefreshCoordinator {
    active: bool,
    pending: bool,
    invalid: bool,
}

impl RefreshCoordinator {
    pub fn request(&mut self, force: bool) -> bool {
        if self.active {
            if force {
                self.pending = true;
                self.invalid = true;
            }
            false
        } else {
            self.active = true;
            self.invalid = false;
            true
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn invalidate(&mut self) {
        if self.active {
            self.invalid = true;
        }
    }

    /// Returns whether the completed result may be displayed and whether a
    /// requested follow-up needs to be started.
    pub fn finish(&mut self) -> (bool, bool) {
        if !self.active {
            return (false, false);
        }
        let accept = !self.invalid;
        let restart = self.pending;
        self.active = false;
        self.pending = false;
        self.invalid = false;
        (accept, restart)
    }
}
pub fn load_cache_from(path: &std::path::Path) -> Result<Vec<CloudItem>, String> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let data = std::fs::read(path).map_err(|_| "Cannot read cloud cache")?;
    serde_json::from_slice(&data).map_err(|_| "Invalid cloud cache".into())
}
pub fn save_cache_to(path: &std::path::Path, items: &[CloudItem]) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid cloud cache path")?;
    std::fs::create_dir_all(parent).map_err(|_| "Cannot create cloud cache directory")?;
    let data = serde_json::to_vec(items).map_err(|_| "Cannot serialize cloud cache")?;
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite)
        .write(|file| std::io::Write::write_all(file, &data))
        .map_err(|_| "Cannot save cloud cache".into())
}

/// Name of an item. A magnet without a name keeps its info hash as the name
/// on Torbox, so the name then comes from its files.
fn readable_name(item: &Value) -> String {
    let is_hash = |name: &str| {
        matches!(name.len(), 32 | 40)
            && name.chars().all(|c| c.is_ascii_alphanumeric())
            && name.chars().any(|c| c.is_ascii_digit())
    };
    let name = item["name"].as_str().unwrap_or("Unnamed item");
    if !is_hash(name.trim()) {
        return name.into();
    }
    let files = item["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let path = file["name"]
                .as_str()
                .or_else(|| file["short_name"].as_str())?;
            Some((path, file["size"].as_u64().unwrap_or(0)))
        })
        .collect::<Vec<_>>();
    // The folder of the torrent, else its largest file.
    let folder = files
        .first()
        .and_then(|(path, _)| path.split_once('/'))
        .map(|(folder, _)| folder.trim())
        .filter(|folder| !folder.is_empty() && !is_hash(folder));
    let largest = || {
        let (path, _) = files.iter().max_by_key(|(_, size)| *size)?;
        let file = path.rsplit('/').next()?;
        Some(file.rsplit_once('.').map_or(file, |(stem, _)| stem))
    };
    folder
        .or_else(largest)
        .filter(|found| !found.is_empty())
        .unwrap_or(name)
        .to_owned()
}

pub fn parse_items(value: &Value, kind: &str, queued: bool) -> Result<Vec<CloudItem>, String> {
    if value["success"].as_bool() != Some(true) {
        return Err("Torbox rejected the request".into());
    }
    let data = &value["data"];
    if data.is_null() {
        return Ok(vec![]);
    }
    if !data.is_array() && !data.is_object() {
        return Err("Invalid Torbox item list".into());
    }
    let items = data
        .as_array()
        .cloned()
        .unwrap_or_else(|| vec![data.clone()]);
    if items.iter().any(|item| item["id"].as_u64().is_none()) {
        return Err("Invalid Torbox item identifier".into());
    }
    Ok(items
        .iter()
        .filter_map(|item| {
            Some(CloudItem {
                id: item["id"].as_u64()?,
                name: readable_name(item),
                kind: kind.into(),
                queued,
                ready: !queued
                    && (item["cached"].as_bool() == Some(true)
                        || item["download_finished"].as_bool() == Some(true)),
                state: item["download_state"]
                    .as_str()
                    .unwrap_or(if queued { "queued" } else { "unknown" })
                    .into(),
                files: item["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| {
                        Some(CloudFile {
                            id: f["id"].as_u64()?,
                            name: f["name"]
                                .as_str()
                                .or_else(|| f["short_name"].as_str())?
                                .into(),
                            size: f["size"].as_u64().unwrap_or(0),
                        })
                    })
                    .collect(),
            })
        })
        .collect())
}

/// Parse a page of the combined list, where every item names its own kind.
/// Kinds this version does not know are left out.
pub fn parse_downloads(value: &Value) -> Result<Vec<CloudItem>, String> {
    let mut items = Vec::new();
    for entry in value["data"].as_array().ok_or("Invalid Torbox item list")? {
        let kind = entry["download_type"]
            .as_str()
            .ok_or("Invalid Torbox item type")?;
        if KINDS.contains(&kind) {
            let single = json!({"success": value["success"], "data": entry});
            items.extend(parse_items(&single, kind, false)?);
        }
    }
    Ok(items)
}

const KINDS: [&str; 3] = ["torrent", "usenet", "webdl"];
const INVALID_KEY: &str = "Torbox API key is invalid or missing";
const RATE_LIMITED: &str = "Torbox rate limit reached; try again later";

/// Reasons that help the user, from the codes in the Torbox API.
fn explain(code: &str) -> Option<&'static str> {
    Some(match code {
        "UNSUPPORTED_SITE" => "Torbox does not support this site",
        "BOZO_TORRENT" => "Torbox could not read this torrent",
        "DOWNLOAD_TOO_LARGE" => "This download is too large for your Torbox plan",
        "PLAN_RESTRICTED_FEATURE" => "Your Torbox plan does not include this",
        "ACTIVE_LIMIT" => "Your Torbox plan allows no more active downloads right now",
        "MONTHLY_LIMIT" => "The monthly limit of your Torbox plan is reached",
        "COOLDOWN_LIMIT" => "Torbox asks you to wait before adding more",
        "DOWNLOAD_LIMIT_REACHED" => "The daily Torbox limit for this site is reached",
        "TEMPORARILY_DISABLED" => "Torbox has switched this off for the moment",
        _ => return None,
    })
}

fn read(req: reqwest::blocking::RequestBuilder) -> Result<Value, String> {
    let response = req
        .send()
        .map_err(|_| "Torbox request failed; check your connection")?;
    let status = response.status();
    if !status.is_success() {
        // Only known codes are shown, never the text sent by the server.
        let code = response
            .json::<Value>()
            .ok()
            .and_then(|value| value["error"].as_str().map(str::to_owned));
        if let Some(message) = code.as_deref().and_then(explain) {
            return Err(message.into());
        }
        return Err(match status.as_u16() {
            401 => INVALID_KEY,
            403 => "Torbox denied access; check your account and plan",
            409 => "Torbox reported a conflict or duplicate item",
            429 => RATE_LIMITED,
            500..=599 => "Torbox service is temporarily unavailable",
            _ => "Torbox rejected the request",
        }
        .into());
    }
    let value: Value = response.json().map_err(|_| "Invalid Torbox response")?;
    if value["success"].as_bool() != Some(true) {
        return Err("Torbox rejected the request".into());
    }
    Ok(value)
}

#[derive(Clone)]
pub struct TorboxClient {
    client: reqwest::blocking::Client,
    base: url::Url,
}

impl TorboxClient {
    /// Client for the Torbox service. Clones share one connection pool, so
    /// repeated refreshes do not have to connect again.
    pub fn new() -> Result<Self, String> {
        static SHARED: std::sync::OnceLock<Result<TorboxClient, String>> =
            std::sync::OnceLock::new();
        SHARED
            .get_or_init(|| Self::with_base_url("https://api.torbox.app/v1/api/"))
            .clone()
    }

    /// Alternate HTTP endpoints are limited to literal loopback addresses,
    /// allowing isolated tests without sending credentials to an insecure host.
    pub fn with_base_url(base: &str) -> Result<Self, String> {
        let mut base = url::Url::parse(base).map_err(|_| "Invalid Torbox API URL")?;
        let loopback = match base.host() {
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        };
        if (base.scheme() != "https" && !(base.scheme() == "http" && loopback))
            || base.host().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err("Invalid Torbox API URL".into());
        }
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        Ok(Self {
            client: http()?,
            base,
        })
    }

    fn endpoint(&self, path: &str) -> url::Url {
        self.base.join(path).expect("static Torbox endpoint path")
    }

    fn request(&self, key: &str, path: &str) -> reqwest::blocking::RequestBuilder {
        self.client.get(self.endpoint(path)).bearer_auth(key)
    }
}
#[derive(Clone, Debug)]
pub struct CloudListing {
    pub items: Vec<CloudItem>,
    pub failed: Vec<(String, bool)>,
}

impl CloudListing {
    /// Keep cached groups when a service failed, but replace successful groups,
    /// including when the server correctly reports that a group is empty.
    pub fn merge_with_cached(self, cached: &[CloudItem]) -> (Vec<CloudItem>, Vec<(String, bool)>) {
        let mut items = self.items;
        items.extend(
            cached
                .iter()
                .filter(|item| {
                    self.failed
                        .iter()
                        .any(|(kind, queued)| item.kind == *kind && item.queued == *queued)
                })
                .cloned(),
        );
        (items, self.failed)
    }
}

pub fn list(key: &str) -> Result<CloudListing, String> {
    TorboxClient::new()?.list(key)
}

impl TorboxClient {
    /// Load all downloads and the three queues at the same time. If the
    /// combined list is not usable, each kind is requested on its own.
    pub fn list(&self, key: &str) -> Result<CloudListing, String> {
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        let (active, queues) = std::thread::scope(|scope| {
            let queues = KINDS.map(|kind| {
                scope.spawn(move || {
                    self.pages(key, "queued/getqueued", &[("type", kind)], |value| {
                        parse_items(value, kind, true)
                    })
                })
            });
            let active = self.pages(
                key,
                "downloads/mylist",
                &[("files", "true")],
                parse_downloads,
            );
            (active, queues.map(join))
        });
        let mut lists = match active {
            Ok(items) => KINDS.map(|kind| {
                Ok(items
                    .iter()
                    .filter(|item| item.kind == kind)
                    .cloned()
                    .collect())
            }),
            // Other requests would be refused for the same reason.
            Err(error) if error == INVALID_KEY || error == RATE_LIMITED => return Err(error),
            Err(_) => std::thread::scope(|scope| {
                KINDS
                    .map(|kind| {
                        scope.spawn(move || {
                            self.pages(key, list_path(kind), &[], |value| {
                                parse_items(value, kind, false)
                            })
                        })
                    })
                    .map(join)
            }),
        }
        .into_iter();
        let mut items: Vec<CloudItem> = Vec::new();
        let mut failed = Vec::new();
        let mut reason = String::new();
        for (kind, queue) in KINDS.into_iter().zip(queues) {
            let active = lists.next().unwrap_or_else(|| Ok(Vec::new()));
            for (result, queued) in [(active, false), (queue, true)] {
                match result {
                    Ok(list) => items.extend(list),
                    Err(error) => {
                        failed.push((kind.to_owned(), queued));
                        reason = error;
                    }
                }
            }
        }
        if failed.len() == KINDS.len() * 2 {
            return Err(reason);
        }
        // An item can be on two pages when the list changes in between.
        let mut seen = std::collections::BTreeSet::new();
        items.retain(|item| seen.insert(item.key()));
        Ok(CloudListing { items, failed })
    }

    /// Read every page of a list.
    fn pages(
        &self,
        key: &str,
        path: &str,
        filter: &[(&str, &str)],
        parse: impl Fn(&Value) -> Result<Vec<CloudItem>, String>,
    ) -> Result<Vec<CloudItem>, String> {
        let mut items = Vec::new();
        let mut offset = 0usize;
        loop {
            let value = read(
                self.request(key, path)
                    .query(&[
                        ("bypass_cache", "true"),
                        ("limit", "1000"),
                        ("offset", &offset.to_string()),
                    ])
                    .query(filter),
            )?;
            let count = match &value["data"] {
                Value::Array(items) => items.len(),
                Value::Object(_) => 1,
                Value::Null => 0,
                _ => return Err("Invalid Torbox item list".into()),
            };
            items.extend(parse(&value)?);
            if count < 1000 {
                return Ok(items);
            }
            offset = offset.checked_add(count).ok_or("Too many cloud items")?;
            if offset > 1_000_000 {
                return Err("Too many cloud items".into());
            }
        }
    }
}

fn list_path(kind: &str) -> &'static str {
    match kind {
        "usenet" => "usenet/mylist",
        "webdl" => "webdl/mylist",
        _ => "torrents/mylist",
    }
}

type ListResult = Result<Vec<CloudItem>, String>;

fn join(task: std::thread::ScopedJoinHandle<'_, ListResult>) -> ListResult {
    task.join()
        .unwrap_or_else(|_| Err("Could not load Torbox items".into()))
}

/// What the list shows about an item, apart from its files.
type Shown = (CloudKey, bool, String);

fn shown(item: &CloudItem) -> Shown {
    (item.key(), item.ready, item.name.clone())
}

/// Small snapshot used to notice changes without loading every file.
#[derive(Clone, Debug)]
pub struct CloudCheck {
    active: std::collections::BTreeSet<Shown>,
    /// Absent when the queues were not checked or could not be read.
    queued: Option<std::collections::BTreeSet<Shown>>,
}

impl CloudCheck {
    /// Whether the displayed items are still up to date. Items for which
    /// `ignore` is true were just deleted and may linger in the snapshot.
    pub fn matches(&self, items: &[CloudItem], ignore: impl Fn(&CloudKey) -> bool) -> bool {
        let same = |snapshot: &std::collections::BTreeSet<Shown>, queued: bool| {
            let displayed = items
                .iter()
                .filter(|item| item.queued == queued)
                .map(shown)
                .collect::<std::collections::BTreeSet<_>>();
            snapshot
                .iter()
                .filter(|(key, _, _)| !ignore(key))
                .eq(displayed.iter().filter(|(key, _, _)| !ignore(key)))
        };
        same(&self.active, false) && self.queued.as_ref().is_none_or(|queue| same(queue, true))
    }
}

pub fn check(key: &str, with_queues: bool) -> Result<CloudCheck, String> {
    TorboxClient::new()?.check(key, with_queues)
}

impl TorboxClient {
    pub fn check(&self, key: &str, with_queues: bool) -> Result<CloudCheck, String> {
        std::thread::scope(|scope| {
            let queues = with_queues.then(|| {
                KINDS.map(|kind| {
                    scope.spawn(move || {
                        self.pages(key, "queued/getqueued", &[("type", kind)], |value| {
                            parse_items(value, kind, true)
                        })
                    })
                })
            });
            let active = self.pages(
                key,
                "downloads/mylist",
                &[("files", "false")],
                parse_downloads,
            );
            let queued = queues.and_then(|tasks| {
                let mut all = std::collections::BTreeSet::new();
                for result in tasks.map(join) {
                    all.extend(result.ok()?.iter().map(shown));
                }
                Some(all)
            });
            Ok(CloudCheck {
                active: active?.iter().map(shown).collect(),
                queued,
            })
        })
    }
}

/// Pause after a failed check, longer when Torbox asks for it.
/// Whether Torbox refused because of its request limit.
pub fn is_rate_limited(error: &str) -> bool {
    error == RATE_LIMITED
}

pub fn retry_delay(error: &str) -> std::time::Duration {
    std::time::Duration::from_secs(if error == RATE_LIMITED || error == INVALID_KEY {
        60
    } else {
        10
    })
}

pub fn add(key: &str, magnet: &str) -> Result<(), String> {
    TorboxClient::new()?.add(key, magnet)
}

pub fn add_named(key: &str, magnet: &str, name: &str) -> Result<(), String> {
    TorboxClient::new()?.add_named(key, magnet, name)
}

/// Submit several magnets one after another and summarize the outcome. Stops
/// early when Torbox would reject the remaining ones as well.
pub fn add_many(key: &str, magnets: &[String]) -> Result<String, String> {
    let client = TorboxClient::new()?;
    add_many_with(magnets, |magnet| client.add(key, magnet))
}

pub fn add_many_with(
    magnets: &[String],
    mut add: impl FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    add_each(magnets, |magnet| add(magnet))
}

fn add_each<T>(
    magnets: &[T],
    mut add: impl FnMut(&T) -> Result<(), String>,
) -> Result<String, String> {
    let mut added = 0;
    let mut failed = 0;
    let mut reason = String::new();
    for (index, magnet) in magnets.iter().enumerate() {
        match add(magnet) {
            Ok(()) => added += 1,
            Err(error) => {
                let hopeless = error.contains("rate limit") || error.contains("API key");
                reason = error;
                if hopeless {
                    failed += magnets.len() - index;
                    break;
                }
                failed += 1;
            }
        }
    }
    match (added, failed) {
        (0, _) => Err(reason),
        (_, 0) => Ok(format!("{added} added to Torbox")),
        _ => Ok(format!(
            "{added} added to Torbox · {failed} failed: {reason}"
        )),
    }
}

/// What the user wants to add in the dialog.
#[derive(Clone, Debug)]
pub enum NewDownload {
    /// Torrent files with their contents.
    Torrents(Vec<(String, Vec<u8>)>),
    /// Magnets and web links; the password is for the web links.
    Links {
        entries: Vec<String>,
        password: String,
    },
}

/// One line of the add field is a magnet rather than a web link.
pub fn is_magnet_entry(entry: &str) -> bool {
    entry.trim().starts_with("magnet:")
}

/// Add a download. The name is optional and not used for several files.
pub fn add_download(key: &str, download: &NewDownload) -> Result<String, String> {
    let client = TorboxClient::new()?;
    let (result, count) = match download {
        NewDownload::Torrents(files) => (
            add_each(files, |(file, data)| {
                client.add_torrent(key, file, data, "")
            }),
            files.len(),
        ),
        NewDownload::Links { entries, password } => (
            add_each(entries, |entry| {
                if is_magnet_entry(entry) {
                    client.add_named(key, entry, "")
                } else {
                    client.add_link(key, entry, password, "").map(|_| ())
                }
            }),
            entries.len(),
        ),
    };
    if count == 1 {
        result.map(|_| "Added to Torbox".into())
    } else {
        result
    }
}

/// Website from which Torbox can download.
#[derive(Clone, Debug)]
pub struct Site {
    pub name: String,
    pub domains: Vec<String>,
    pub available: bool,
}

pub fn parse_sites(value: &Value) -> Vec<Site> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|site| {
            Some(Site {
                name: site["name"].as_str()?.to_owned(),
                domains: site["domains"]
                    .as_array()?
                    .iter()
                    .filter_map(|domain| Some(domain.as_str()?.to_lowercase()))
                    .collect(),
                available: site["status"].as_bool() == Some(true),
            })
        })
        .collect()
}

/// The site a link belongs to.
pub fn find_site<'a>(sites: &'a [Site], link: &str) -> Option<&'a Site> {
    let address = url::Url::parse(link.trim()).ok()?;
    let host = address.host_str()?.to_lowercase();
    sites.iter().find(|site| {
        site.domains.iter().any(|domain| {
            host.strip_suffix(domain.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
    })
}

pub fn sites() -> Result<Vec<Site>, String> {
    let client = TorboxClient::new()?;
    read(client.client.get(client.endpoint("webdl/hosters"))).map(|value| parse_sites(&value))
}

/// Whether the text is a web address with a host.
pub fn valid_link(link: &str) -> bool {
    url::Url::parse(link.trim()).is_ok_and(|address| {
        matches!(address.scheme(), "http" | "https") && address.host_str().is_some()
    })
}

/// Answer of Torbox about cached torrents: their info hashes and sizes, 0
/// when not given.
pub fn parse_cached(value: &Value) -> std::collections::HashMap<String, u64> {
    let entries: Vec<&Value> = match &value["data"] {
        Value::Array(items) => items.iter().collect(),
        // The object format names each hash.
        Value::Object(items) => items.values().collect(),
        _ => Vec::new(),
    };
    entries
        .into_iter()
        .filter_map(|item| {
            let hash = item["hash"].as_str()?.to_ascii_lowercase();
            Some((hash, item["size"].as_u64().unwrap_or(0)))
        })
        .collect()
}

/// Which of these info hashes Torbox already has, so they are ready at once.
/// Only reads; nothing is added to the account.
pub fn check_cached(
    key: &str,
    hashes: &[String],
) -> Result<std::collections::HashMap<String, u64>, String> {
    TorboxClient::new()?.check_cached(key, hashes)
}

/// Remove the cached listings of every account. Returns how many were deleted.
pub fn clear_cache_in(folder: &std::path::Path) -> Result<usize, String> {
    if !folder.exists() {
        return Ok(0);
    }
    let mut removed = 0;
    for entry in std::fs::read_dir(folder).map_err(|_| "Cannot read the cache folder")? {
        let path = entry.map_err(|_| "Cannot read the cache folder")?.path();
        let cache = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("cloud_cache") && name.ends_with(".json"));
        if cache {
            std::fs::remove_file(path).map_err(|_| "Cannot delete cached data")?;
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn delete(key: &str, item: &CloudItem) -> Result<(), String> {
    TorboxClient::new()?.delete(key, item)
}

pub fn download_url(key: &str, item: &CloudItem, file: &CloudFile) -> Result<String, String> {
    TorboxClient::new()?.download_url(key, item, file)
}

impl TorboxClient {
    pub fn add(&self, key: &str, magnet: &str) -> Result<(), String> {
        self.add_named(key, magnet, "")
    }

    /// Submit a magnet. An empty name keeps the torrent's own name.
    pub fn add_named(&self, key: &str, magnet: &str, name: &str) -> Result<(), String> {
        if !crate::torrents::valid_magnet(magnet) {
            return Err("Invalid magnet".into());
        }
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        // Torbox queues automatically when no slot is free. Forcing the queue
        // would also hold back torrents that are cached and ready at once.
        let mut form = reqwest::blocking::multipart::Form::new()
            .text("magnet", magnet.to_owned())
            .text("as_queued", "false");
        if !name.trim().is_empty() {
            form = form.text("name", name.trim().to_owned());
        }
        read(
            self.client
                .post(self.endpoint("torrents/createtorrent"))
                .bearer_auth(key)
                .multipart(form),
        )?;
        Ok(())
    }

    pub fn check_cached(
        &self,
        key: &str,
        hashes: &[String],
    ) -> Result<std::collections::HashMap<String, u64>, String> {
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        let mut cached = std::collections::HashMap::new();
        for part in hashes.chunks(500) {
            let value = read(
                self.client
                    .post(self.endpoint("torrents/checkcached"))
                    .query(&[("format", "list"), ("list_files", "false")])
                    .bearer_auth(key)
                    .json(&json!({ "hashes": part })),
            )?;
            cached.extend(parse_cached(&value));
        }
        Ok(cached)
    }

    /// Send a torrent file. An empty name keeps the torrent's own name.
    pub fn add_torrent(
        &self,
        key: &str,
        file: &str,
        data: &[u8],
        name: &str,
    ) -> Result<(), String> {
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        let part = reqwest::blocking::multipart::Part::bytes(data.to_vec())
            .file_name(file.to_owned())
            .mime_str("application/x-bittorrent")
            .map_err(|_| "Cannot send the torrent file")?;
        let mut form = reqwest::blocking::multipart::Form::new()
            .part("file", part)
            .text("as_queued", "false");
        if !name.trim().is_empty() {
            form = form.text("name", name.trim().to_owned());
        }
        read(
            self.client
                .post(self.endpoint("torrents/createtorrent"))
                .bearer_auth(key)
                .multipart(form),
        )?;
        Ok(())
    }

    /// Let Torbox download a file from another site.
    pub fn add_link(
        &self,
        key: &str,
        link: &str,
        password: &str,
        name: &str,
    ) -> Result<(), String> {
        if !valid_link(link) {
            return Err("Enter a link that starts with https://".into());
        }
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        let mut form = vec![("link", link.trim())];
        for (field, value) in [("password", password), ("name", name.trim())] {
            if !value.is_empty() {
                form.push((field, value));
            }
        }
        read(
            self.client
                .post(self.endpoint("webdl/createwebdownload"))
                .bearer_auth(key)
                .form(&form),
        )?;
        Ok(())
    }

    pub fn delete(&self, key: &str, item: &CloudItem) -> Result<(), String> {
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        let (path, field) = if item.queued {
            ("queued/controlqueued", "queued_id")
        } else {
            match item.kind.as_str() {
                "torrent" => ("torrents/controltorrent", "torrent_id"),
                "usenet" => ("usenet/controlusenetdownload", "usenet_id"),
                "webdl" => ("webdl/controlwebdownload", "webdl_id"),
                _ => return Err("Unknown item type".into()),
            }
        };
        let mut body = json!({"operation":"delete"});
        body[field] = json!(item.id);
        read(
            self.client
                .post(self.endpoint(path))
                .bearer_auth(key)
                .json(&body),
        )?;
        Ok(())
    }

    pub fn delete_many(&self, key: &str, items: &[CloudItem]) -> Vec<(String, String)> {
        delete_many_with(items, DELETE_WORKERS, |item| self.delete(key, item))
    }
    pub fn download_url(
        &self,
        key: &str,
        item: &CloudItem,
        file: &CloudFile,
    ) -> Result<String, String> {
        if key.trim().is_empty() {
            return Err("Set your Torbox API key in Settings".into());
        }
        let (path, field) = match item.kind.as_str() {
            "torrent" => ("torrents/requestdl", "torrent_id"),
            "usenet" => ("usenet/requestdl", "usenet_id"),
            "webdl" => ("webdl/requestdl", "web_id"),
            _ => return Err("Unknown item type".into()),
        };
        let value = read(self.request(key, path).query(&[
            ("token", key),
            (field, &item.id.to_string()),
            ("file_id", &file.id.to_string()),
            ("redirect", "false"),
        ]))?;
        let link = value["data"].as_str().ok_or("Missing download link")?;
        let parsed = url::Url::parse(link).map_err(|_| "Invalid download link")?;
        if parsed.scheme() != "https" {
            return Err("Insecure download link rejected".into());
        }
        Ok(link.into())
    }
}

/// Check an API key.
pub fn check_account(key: &str) -> Result<String, String> {
    TorboxClient::new()?.check_account(key)
}

impl TorboxClient {
    pub fn check_account(&self, key: &str) -> Result<String, String> {
        if key.trim().is_empty() {
            return Err("Enter an API key first".into());
        }
        let value = read(self.request(key, "user/me"))?;
        let plan = match value["data"]["plan"].as_u64() {
            Some(0) => "Free",
            Some(1) => "Essential",
            Some(2) => "Pro",
            Some(3) => "Standard",
            _ => return Ok("Connected".into()),
        };
        Ok(format!("Connected, {plan} plan"))
    }
}
