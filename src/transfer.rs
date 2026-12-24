pub fn safe_filename(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim_matches([' ', '.']);
    let stem = safe.split('.').next().unwrap_or("").trim_end_matches(' ');
    let reserved = matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if safe.is_empty() {
        "download".into()
    } else if reserved {
        format!("_{safe}")
    } else {
        safe.into()
    }
}

/// Convert an untrusted cloud file path into safe relative Windows components.
pub fn safe_relative_path(path: &str) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.split(['/', '\\']) {
        if component.is_empty() || component == "." || component == ".." {
            continue;
        }
        result.push(safe_filename(component));
    }
    if result.as_os_str().is_empty() {
        result.push("download");
    }
    result
}

pub fn validate_length(actual: u64, expected: Option<u64>) -> Result<(), &'static str> {
    if expected.is_some_and(|expected| expected != actual) {
        Err("Download was incomplete")
    } else {
        Ok(())
    }
}

pub fn parse_content_range(value: &str) -> Option<(u64, u64, Option<u64>)> {
    let (unit, range) = value.split_once(' ')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (positions, total) = range.split_once('/')?;
    let (start, end) = positions.split_once('-')?;
    let start = start.parse::<u64>().ok()?;
    let end = end.parse::<u64>().ok()?;
    let total = if total == "*" {
        None
    } else {
        Some(total.parse::<u64>().ok()?)
    };
    if end < start || total.is_some_and(|total| end >= total) {
        return None;
    }
    Some((start, end, total))
}

use crate::{cdn, segments};
use std::{
    collections::VecDeque,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct SpeedMeter {
    samples: VecDeque<(f64, u64)>,
}
impl SpeedMeter {
    pub fn add_sample(&mut self, seconds: f64, bytes: u64) {
        self.samples.push_back((seconds, bytes));
        while self
            .samples
            .front()
            .is_some_and(|(time, _)| *time < seconds - 3.0)
        {
            self.samples.pop_front();
        }
    }
    pub fn estimate(&self, downloaded: u64, total: Option<u64>) -> (f64, Option<f64>) {
        let Some((first, _)) = self.samples.front() else {
            return (0.0, None);
        };
        let elapsed = (self.samples.back().unwrap().0 - first).max(0.01);
        // The bytes of the first sample arrived before the window.
        let speed = self
            .samples
            .iter()
            .skip(1)
            .map(|(_, bytes)| *bytes)
            .sum::<u64>() as f64
            / elapsed;
        let eta = total
            .filter(|_| speed > 0.0)
            .map(|total| total.saturating_sub(downloaded) as f64 / speed);
        (speed, eta)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Queued,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

pub fn should_start(state: State) -> bool {
    matches!(state, State::Queued | State::Running)
}

#[derive(Clone)]
pub struct Control {
    inner: Arc<Mutex<Progress>>,
    id: u64,
    /// Priority; the lowest number starts first. New transfers come last.
    order: Arc<AtomicU64>,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub state: State,
    pub bytes: u64,
    pub total: Option<u64>,
    pub error: Option<String>,
    pub bytes_per_second: f64,
    pub eta_seconds: Option<f64>,
    /// Short activity text such as a connection attempt or retry.
    pub detail: String,
}

impl Progress {
    /// Completed percentage, when the total size is known.
    pub fn percent(&self) -> Option<f64> {
        self.total
            .filter(|total| *total > 0)
            .map(|total| (self.bytes as f64 / total as f64 * 100.0).min(100.0))
    }
}

/// Remaining time such as "2h 05m", "3m 20s" or "12s".
pub fn format_eta(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 || seconds > 86_400.0 * 30.0 {
        return "–".into();
    }
    let total = seconds as u64;
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

/// One-line activity text for a transfer row.
pub fn describe(progress: &Progress) -> String {
    match progress.state {
        State::Queued if progress.detail.is_empty() => "Queued…".into(),
        State::Queued => progress.detail.clone(),
        State::Paused => progress
            .percent()
            .filter(|percent| *percent > 0.0)
            .map(|percent| format!("Paused · {percent:.0}%"))
            .unwrap_or_else(|| "Paused".into()),
        State::Completed if progress.detail.is_empty() => "Done".into(),
        State::Completed => progress.detail.clone(),
        State::Failed => "Error".into(),
        State::Cancelled => "Cancelled".into(),
        State::Running if !progress.detail.is_empty() => progress.detail.clone(),
        State::Running => {
            let speed = format!("{:.2} MB/s", progress.bytes_per_second / (1024.0 * 1024.0));
            let mut text = match progress.percent() {
                Some(percent) => format!("{percent:.0}% · {speed}"),
                None => speed,
            };
            if let Some(eta) = progress.eta_seconds.filter(|eta| *eta > 0.0) {
                text.push_str(&format!(" · {} left", format_eta(eta)));
            }
            text
        }
    }
}

static NEXT_ORDER: AtomicU64 = AtomicU64::new(0);

impl Default for Control {
    fn default() -> Self {
        let id = NEXT_ORDER.fetch_add(1, Ordering::Relaxed);
        Self {
            id,
            order: Arc::new(AtomicU64::new(id)),
            inner: Arc::new(Mutex::new(Progress {
                state: State::Queued,
                bytes: 0,
                total: None,
                error: None,
                bytes_per_second: 0.0,
                eta_seconds: None,
                detail: String::new(),
            })),
        }
    }
}
impl Control {
    /// Identify a specific transfer instance, independent of list order.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    pub fn state(&self) -> State {
        self.inner.lock().unwrap().state
    }
    pub fn set(&self, state: State) {
        let mut p = self.inner.lock().unwrap();
        if !matches!(p.state, State::Cancelled | State::Completed) {
            p.state = state;
        }
    }
    /// Show what an earlier session already received, before the transfer
    /// starts again.
    pub fn show_saved(&self, bytes: u64, total: Option<u64>) {
        let mut progress = self.inner.lock().unwrap();
        progress.bytes = bytes;
        if total.is_some() {
            progress.total = total;
        }
    }

    /// Number that no other transfer has.
    pub fn id(&self) -> u64 {
        self.id
    }

    fn rank(&self) -> (u64, u64) {
        (self.order.load(Ordering::Relaxed), self.id)
    }

    /// New transfer that takes over the priority of this one.
    pub fn successor(&self) -> Self {
        let next = Self::default();
        next.order
            .store(self.order.load(Ordering::Relaxed), Ordering::Relaxed);
        next
    }

    /// Continue a paused transfer as soon as its turn comes.
    pub fn resume(&self) {
        if self.state() == State::Paused {
            self.set(State::Queued);
            slots().1.notify_all();
        }
    }

    /// Leave the queue, unless it was paused or cancelled in the meantime.
    fn begin(&self) -> bool {
        let mut progress = self.inner.lock().unwrap();
        if progress.state == State::Queued {
            progress.state = State::Running;
        }
        progress.state == State::Running
    }

    /// Back to the queue, because a transfer with a higher priority waits.
    fn step_back(&self) {
        let mut progress = self.inner.lock().unwrap();
        progress.bytes_per_second = 0.0;
        progress.eta_seconds = None;
        progress.detail.clear();
        if progress.state == State::Running {
            progress.state = State::Queued;
        }
    }

    fn set_detail(&self, detail: impl Into<String>) {
        self.inner.lock().unwrap().detail = detail.into();
    }
    pub fn progress(&self) -> Progress {
        self.inner.lock().unwrap().clone()
    }
    pub fn fail(&self, msg: &str) {
        let mut p = self.inner.lock().unwrap();
        if matches!(p.state, State::Cancelled | State::Completed) {
            return;
        }
        p.state = State::Failed;
        p.bytes_per_second = 0.0;
        p.error = Some(msg.into());
    }
}

/// Give the transfers the priorities of their positions in the list.
pub fn prioritize(controls: &[Control]) {
    // The same numbers are dealt out again, so later transfers still come last.
    let mut orders = controls
        .iter()
        .map(|control| control.order.load(Ordering::Relaxed))
        .collect::<Vec<_>>();
    orders.sort_unstable();
    for (control, order) in controls.iter().zip(orders) {
        control.order.store(order, Ordering::Relaxed);
    }
    slots().1.notify_all();
}

pub fn download(url: &str, destination: PathBuf, control: Control) {
    run_download(|| Ok(url.to_owned()), destination, control, None, 1);
}

#[derive(Debug)]
enum DownloadError {
    Message(String),
    /// The connection broke; what was received is kept.
    Interrupted(&'static str),
    ExpiredLink,
    /// Paused, cancelled, or back in the queue.
    Stopped,
}

impl DownloadError {
    fn message(&self) -> &str {
        match self {
            Self::Message(message) => message,
            Self::Interrupted(message) => message,
            Self::Stopped => "Download stopped",
            Self::ExpiredLink => "Download link expired or was rejected",
        }
    }
}

impl From<&str> for DownloadError {
    fn from(message: &str) -> Self {
        Self::Message(message.into())
    }
}

impl From<String> for DownloadError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

/// How much of `destination` is already on disk, from its partial file.
/// Only reads: an unreadable partial file counts as nothing.
pub fn saved_bytes(destination: &Path, expected_size: Option<u64>) -> u64 {
    let path = partial_path(destination);
    let Ok(length) = std::fs::metadata(&path).map(|file| file.len()) else {
        return 0;
    };
    match expected_size {
        // Several connections wrote it: the note behind the data lists the gaps.
        Some(total) if length > total => File::open(&path)
            .ok()
            .and_then(|file| segments::read_note(&file, total))
            .map_or(0, |(missing, _)| {
                total - missing.iter().map(|(start, end)| end - start).sum::<u64>()
            }),
        Some(total) => length.min(total),
        None => length,
    }
}

/// Temporary file that holds the received part of `destination`.
pub fn partial_path(destination: &Path) -> PathBuf {
    destination.with_extension(format!(
        "{}.part",
        destination
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("download")
    ))
}

pub fn download_with_resolver(
    resolver: impl FnMut() -> Result<String, String>,
    destination: PathBuf,
    control: Control,
) {
    download_with_resolver_and_size(resolver, destination, control, None);
}

pub fn download_with_resolver_and_size(
    resolver: impl FnMut() -> Result<String, String>,
    destination: PathBuf,
    control: Control,
    expected_size: Option<u64>,
) {
    let partial = partial_path(&destination);
    run_download(resolver, destination, control.clone(), expected_size, 4);
    if control.state() == State::Cancelled {
        let _ = std::fs::remove_file(partial);
    }
}

fn run_download(
    mut resolver: impl FnMut() -> Result<String, String>,
    destination: PathBuf,
    control: Control,
    expected_size: Option<u64>,
    links: u64,
) {
    let expected_size = expected_size.filter(|size| *size > 0);
    // A file that was already downloaded completely needs no new transfer.
    if let Some(size) = expected_size
        && std::fs::metadata(&destination).is_ok_and(|file| file.is_file() && file.len() == size)
    {
        leave_queue(&control);
        let mut progress = control.inner.lock().unwrap();
        if progress.state != State::Cancelled {
            progress.bytes = size;
            progress.total = Some(size);
            progress.state = State::Completed;
            progress.detail = "Already downloaded".into();
        }
        return;
    }
    // Every turn lasts until the file is complete or the transfer has to stop.
    loop {
        // Waits while the transfer is paused.
        let slot = match Slot::acquire(&control) {
            Ok(slot) => slot,
            Err(error) => {
                if control.state() != State::Cancelled {
                    control.fail(&error);
                }
                return;
            }
        };
        match download_with_links(&mut resolver, &destination, &control, expected_size, links) {
            Ok(()) => return,
            Err(DownloadError::Stopped) => {
                control.step_back();
                if control.state() == State::Cancelled {
                    return;
                }
            }
            Err(error) => {
                if control.state() != State::Cancelled {
                    control.fail(error.message());
                }
                return;
            }
        }
        drop(slot);
    }
}

/// Wait a moment, shorter when the transfer has to stop.
fn pause_between_attempts(control: &Control, milliseconds: u64) {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    while Instant::now() < end && should_start(control.state()) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Download with a fresh link each time the old one is no longer accepted.
fn download_with_links(
    resolver: &mut impl FnMut() -> Result<String, String>,
    destination: &Path,
    control: &Control,
    expected_size: Option<u64>,
    links: u64,
) -> Result<(), DownloadError> {
    for link in 1..=links {
        let mut attempt = 0;
        let url = loop {
            if !should_start(control.state()) {
                return Err(DownloadError::Stopped);
            }
            control.set_detail(if attempt == 0 {
                "Getting link…".to_owned()
            } else {
                format!("Link retry {attempt}/3…")
            });
            match resolver() {
                Ok(url) => break url,
                Err(error) if attempt == 3 => return Err(error.into()),
                Err(_) => {
                    attempt += 1;
                    pause_between_attempts(control, 500 * attempt);
                }
            }
        };
        match download_retry(&url, destination, control, expected_size) {
            Err(DownloadError::ExpiredLink) if link < links => {
                pause_between_attempts(control, 500 * link);
            }
            result => return result,
        }
    }
    Err(DownloadError::ExpiredLink)
}

/// Continue after broken connections. The attempts are counted again whenever
/// the file got noticeably further.
fn download_retry(
    url: &str,
    destination: &Path,
    control: &Control,
    expected_size: Option<u64>,
) -> Result<(), DownloadError> {
    let sources = cdn::Sources::new(url);
    let mut attempt = 0;
    loop {
        if !control.begin() {
            return Err(DownloadError::Stopped);
        }
        control.set_detail("Connecting…");
        let before = control.progress().bytes;
        match transfer(&sources, destination, control, expected_size) {
            Err(DownloadError::Interrupted(message)) => {
                if control.progress().bytes > before + segments::LEAST {
                    attempt = 0;
                }
                if attempt == 3 {
                    return Err(message.into());
                }
                attempt += 1;
                control.set_detail(format!("Network error – retry {attempt}/3…"));
                pause_between_attempts(control, 500 * attempt);
            }
            result => return result,
        }
    }
}

/// What is already in the unfinished file.
struct Partial {
    missing: Vec<(u64, u64)>,
    /// Turn of the note, when several connections wrote the file.
    note: Option<u64>,
    /// Size of the whole file, when it is known.
    total: Option<u64>,
}

fn read_partial(path: &Path, expected_size: Option<u64>) -> Partial {
    let length = std::fs::metadata(path).map_or(0, |file| file.len());
    if let Some(total) = expected_size.filter(|total| length > *total) {
        if let Some((missing, turn)) = File::open(path)
            .ok()
            .and_then(|file| segments::read_note(&file, total))
        {
            return Partial {
                missing,
                note: Some(turn),
                total: Some(total),
            };
        }
        // Nobody knows which parts are valid.
        let _ = std::fs::remove_file(path);
        return Partial {
            missing: vec![(0, total)],
            note: None,
            total: expected_size,
        };
    }
    let end = expected_size.unwrap_or(u64::MAX);
    Partial {
        missing: if length == end {
            Vec::new()
        } else {
            vec![(length, end)]
        },
        note: None,
        total: expected_size,
    }
}

type Response = reqwest::blocking::Response;

fn request(
    client: &reqwest::blocking::Client,
    link: &str,
    position: u64,
    end: Option<u64>,
) -> reqwest::Result<Response> {
    let request = client.get(link);
    match end {
        Some(end) => request.header(
            reqwest::header::RANGE,
            format!("bytes={position}-{}", end - 1),
        ),
        None if position > 0 => {
            request.header(reqwest::header::RANGE, format!("bytes={position}-"))
        }
        None => request,
    }
    .send()
}

/// Open the first connection, with a few attempts.
fn open_first(
    client: &reqwest::blocking::Client,
    sources: &cdn::Sources,
    control: &Control,
    position: u64,
) -> Result<(Response, usize), DownloadError> {
    let mut attempt = 0;
    loop {
        if !should_start(control.state()) {
            return Err(DownloadError::Stopped);
        }
        let source = sources.first();
        let result = request(client, &sources.link(source), position, None);
        match result {
            Ok(response) if response.status().is_success() => return Ok((response, source)),
            // The server chosen by Torbox decides about the link.
            _ if source > 0 => {
                sources.disconnect(source);
                sources.reject(source);
                continue;
            }
            Ok(response) if matches!(response.status().as_u16(), 401 | 403) => {
                sources.disconnect(source);
                return Err(DownloadError::ExpiredLink);
            }
            Ok(response)
                if response.status().is_client_error() && response.status().as_u16() != 429 =>
            {
                sources.disconnect(source);
                return Err("Download request was rejected".into());
            }
            _ => sources.disconnect(source),
        }
        if attempt == 3 {
            return Err("Could not start download after retries".into());
        }
        attempt += 1;
        control.set_detail(format!("Network error – retry {attempt}/3…"));
        pause_between_attempts(control, 500 * attempt);
    }
}

/// Files from this size are worth several connections.
const SPLIT_FROM: u64 = segments::LEAST * 4;
/// Most connections for one file and for all files together.
const FILE_CONNECTIONS: usize = 16;
const ALL_CONNECTIONS: usize = 32;

fn connection_limit() -> usize {
    let running = slots()
        .0
        .lock()
        .map_or(1, |state| state.running.len())
        .max(1);
    (ALL_CONNECTIONS / running).clamp(4, FILE_CONNECTIONS)
}

/// One attempt to get everything that is missing.
fn transfer(
    sources: &cdn::Sources,
    destination: &Path,
    control: &Control,
    expected_size: Option<u64>,
) -> Result<(), DownloadError> {
    let temp = partial_path(destination);
    let mut partial = read_partial(&temp, expected_size);
    let Some((position, _)) = partial.missing.first().copied() else {
        return finalize(&temp, destination, control, partial.total);
    };
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "Cannot initialize download")?;
    let (response, source) = open_first(&client, sources, control, position)?;
    let continued = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if position == 0 && continued {
        return Err("Server returned an unexpected partial download".into());
    }
    let response_total = if continued {
        let (start, end, total) = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|header| header.to_str().ok())
            .and_then(parse_content_range)
            .ok_or("Server returned an invalid download range")?;
        if start != position
            || response
                .content_length()
                .is_some_and(|size| size != end - start + 1)
            || (total.is_none() && expected_size.is_none())
        {
            return Err("Server returned an invalid download range".into());
        }
        total
    } else {
        response.content_length()
    };
    if expected_size
        .zip(response_total)
        .is_some_and(|(expected, actual)| expected != actual)
    {
        return Err("Download size does not match Torbox metadata".into());
    }
    let total = expected_size.or(response_total);
    if position > 0 && !continued {
        // The server starts from the beginning, so the old data is replaced.
        partial.missing = vec![(0, u64::MAX)];
        partial.note = None;
    }
    if let Some(total) = total {
        for (_, end) in &mut partial.missing {
            *end = (*end).min(total);
        }
    }
    let ranges = continued
        || response
            .headers()
            .get(reqwest::header::ACCEPT_RANGES)
            .is_some_and(|value| value.as_bytes() == b"bytes");
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(
            partial.missing.first().is_some_and(|range| range.0 == 0) && partial.note.is_none(),
        )
        .open(&temp)
        .map_err(|_| "Cannot create temporary download; check the destination")?;
    let missing = partial
        .missing
        .iter()
        .map(|(from, end)| end - from)
        .sum::<u64>();
    // A file with a note already has its parts in different places.
    let split = total.filter(|_| {
        partial.note.is_some()
            || (ranges && missing >= SPLIT_FROM && segments::set_sparse(&file, true))
    });
    let received = total.map_or(partial.missing[0].0, |total| total - missing);
    {
        let mut progress = control.inner.lock().unwrap();
        progress.bytes = received;
        progress.total = total;
        progress.detail.clear();
    }
    if let Some(total) = split {
        segments::write_note(
            &file,
            total,
            partial.note.map_or(0, |turn| turn + 1),
            &partial.missing,
        )
        .map_err(|_| "Cannot write downloaded data")?;
        cdn::search(&sources.link(0), total);
    }
    let mut parts = segments::Parts::new(&partial.missing);
    let first = parts.claim().map(|part| (part, response, source));
    let job = Job {
        client: &client,
        sources,
        control,
        file: &file,
        parts: Mutex::new(parts),
        received: AtomicU64::new(received),
        limit: AtomicUsize::new(if split.is_some() { FILE_CONNECTIONS } else { 1 }),
        alive: Mutex::new(0),
        changed: Condvar::new(),
        failure: Mutex::new(None),
        stop: std::sync::atomic::AtomicBool::new(false),
    };
    job.run(first, split, partial.note.map_or(1, |turn| turn + 2));
    let missing = job.parts.lock().unwrap().missing();
    if let Some(failure) = job.failure.lock().unwrap().take() {
        return Err(failure);
    }
    if !missing.is_empty() {
        return Err(if job.stop.load(Ordering::Relaxed) {
            DownloadError::Stopped
        } else {
            DownloadError::Interrupted("Download was interrupted")
        });
    }
    let received = job.received.load(Ordering::Relaxed);
    validate_length(received, total)?;
    if let Some(total) = split {
        // Cuts off the note.
        file.set_len(total)
            .map_err(|_| "Cannot finish downloaded file")?;
        segments::set_sparse(&file, false);
    }
    drop(file);
    finalize(&temp, destination, control, Some(received))
}

/// Give the complete file its name.
fn finalize(
    temp: &Path,
    destination: &Path,
    control: &Control,
    total: Option<u64>,
) -> Result<(), DownloadError> {
    let mut progress = control.inner.lock().unwrap();
    if progress.state == State::Cancelled {
        return Err(DownloadError::Stopped);
    }
    move_without_replace(temp, destination)?;
    progress.state = State::Completed;
    progress.bytes = total.unwrap_or(progress.bytes);
    progress.total = total;
    progress.bytes_per_second = 0.0;
    progress.eta_seconds = None;
    progress.detail.clear();
    Ok(())
}

/// Received data that is written at once.
const BLOCK: usize = 256 * 1024;
/// Time after which the speed of a connection is judged.
const JUDGE: Duration = Duration::from_secs(2);

/// Everything the connections of one file share.
struct Job<'a> {
    client: &'a reqwest::blocking::Client,
    sources: &'a cdn::Sources,
    control: &'a Control,
    file: &'a File,
    parts: Mutex<segments::Parts>,
    received: AtomicU64,
    /// Connections the server seems to allow.
    limit: AtomicUsize,
    alive: Mutex<usize>,
    changed: Condvar,
    failure: Mutex<Option<DownloadError>>,
    stop: std::sync::atomic::AtomicBool,
}

/// Why a connection was given up.
enum Leave {
    /// The part is complete.
    Done,
    /// Another server is faster.
    Move,
    /// The transfer stops.
    Stop,
    Broken,
}

impl Job<'_> {
    /// Keep the connections going and report the progress until all have ended.
    fn run(&self, first: Option<(usize, Response, usize)>, split: Option<u64>, mut turn: u64) {
        let start = Instant::now();
        let mut meter = SpeedMeter::default();
        meter.add_sample(0.0, 0);
        let mut counted = self.received.load(Ordering::Relaxed);
        let mut sampled = start;
        let mut noted = start;
        std::thread::scope(|scope| {
            *self.alive.lock().unwrap() = 1;
            scope.spawn(|| self.connection(first));
            loop {
                let alive = {
                    let alive = self.alive.lock().unwrap();
                    *self
                        .changed
                        .wait_timeout(alive, Duration::from_millis(100))
                        .unwrap()
                        .0
                };
                if !self.control.begin() || must_yield(self.control) {
                    self.stop.store(true, Ordering::Relaxed);
                }
                if sampled.elapsed() >= Duration::from_millis(200) {
                    sampled = Instant::now();
                    let received = self.received.load(Ordering::Relaxed);
                    meter.add_sample(start.elapsed().as_secs_f64(), received - counted);
                    counted = received;
                    let mut progress = self.control.inner.lock().unwrap();
                    progress.bytes = received;
                    (progress.bytes_per_second, progress.eta_seconds) =
                        meter.estimate(received, progress.total);
                }
                if let Some(total) = split
                    && noted.elapsed() >= Duration::from_secs(1)
                {
                    noted = Instant::now();
                    self.note(total, &mut turn);
                }
                let stop = self.stop.load(Ordering::Relaxed);
                if split.is_some() && !stop && alive > 0 {
                    self.sources.refresh();
                    let limit = self.limit.load(Ordering::Relaxed).min(connection_limit());
                    for _ in alive..limit {
                        // Counts the parts that new connections have not taken yet.
                        if !self.parts.lock().unwrap().has_work() {
                            break;
                        }
                        *self.alive.lock().unwrap() += 1;
                        scope.spawn(|| self.connection(None));
                    }
                }
                if alive == 0 {
                    break;
                }
            }
        });
        if let Some(total) = split {
            self.note(total, &mut turn);
        }
        self.control.inner.lock().unwrap().bytes = self.received.load(Ordering::Relaxed);
    }

    fn note(&self, total: u64, turn: &mut u64) {
        let missing = self.parts.lock().unwrap().missing();
        if segments::write_note(self.file, total, *turn, &missing).is_ok() {
            *turn += 1;
        }
    }

    fn fail(&self, error: DownloadError) {
        self.failure.lock().unwrap().get_or_insert(error);
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Download parts one after another, until there are no more.
    fn connection(&self, mut first: Option<(usize, Response, usize)>) {
        let mut buffer = vec![0; BLOCK];
        let mut failures = 0;
        while !self.stop.load(Ordering::Relaxed) {
            let (part, response, source) = match first.take() {
                Some(first) => first,
                None => {
                    if *self.alive.lock().unwrap() > connection_limit() {
                        break;
                    }
                    let Some(part) = self.parts.lock().unwrap().claim() else {
                        break;
                    };
                    let source = self.sources.connect();
                    match self.open(part, source) {
                        Some(response) => (part, response, source),
                        None => {
                            self.parts.lock().unwrap().release(part);
                            self.sources.disconnect(source);
                            // Only the assigned server says how much is allowed.
                            if source == 0 {
                                failures += 1;
                                if failures == 3 {
                                    let alive = *self.alive.lock().unwrap();
                                    self.limit
                                        .store(alive.saturating_sub(1).max(1), Ordering::Relaxed);
                                    break;
                                }
                                pause_between_attempts(self.control, 400 * failures);
                            }
                            continue;
                        }
                    }
                }
            };
            let before = self.received.load(Ordering::Relaxed);
            let result = self.receive(part, response, source, &mut buffer);
            self.parts.lock().unwrap().release(part);
            self.sources.disconnect(source);
            match result {
                Leave::Done | Leave::Move => failures = 0,
                Leave::Stop => break,
                Leave::Broken => {
                    if self.received.load(Ordering::Relaxed) > before + segments::LEAST {
                        failures = 0;
                    }
                    failures += 1;
                    // A file with one connection starts over with all checks.
                    if failures == 3 || self.limit.load(Ordering::Relaxed) == 1 {
                        break;
                    }
                    pause_between_attempts(self.control, 400 * failures);
                }
            }
        }
        *self.alive.lock().unwrap() -= 1;
        self.changed.notify_all();
    }

    fn open(&self, part: usize, source: usize) -> Option<Response> {
        let (position, end) = self.parts.lock().unwrap().range(part);
        let total = self.control.progress().total?;
        let response = request(self.client, &self.sources.link(source), position, Some(end));
        let valid = response.as_ref().is_ok_and(|response| {
            response.status() == reqwest::StatusCode::PARTIAL_CONTENT
                && response
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|header| header.to_str().ok())
                    .and_then(parse_content_range)
                    .is_some_and(|(start, _, size)| {
                        start == position && size.is_none_or(|size| size == total)
                    })
        });
        if valid {
            return response.ok();
        }
        self.sources.reject(source);
        if source == 0
            && response.is_ok_and(|response| matches!(response.status().as_u16(), 401 | 403))
        {
            self.fail(DownloadError::ExpiredLink);
        }
        None
    }

    fn receive(
        &self,
        part: usize,
        mut response: Response,
        source: usize,
        buffer: &mut [u8],
    ) -> Leave {
        let mut window = Instant::now();
        let mut bytes = 0;
        loop {
            // Another connection may have taken over the end of the part. It
            // keeps more distance than fits in the buffer.
            let (position, end) = self.parts.lock().unwrap().range(part);
            if position >= end {
                return Leave::Done;
            }
            let wanted = buffer
                .len()
                .min(usize::try_from(end - position).unwrap_or(usize::MAX));
            let mut filled = 0;
            let mut ended = false;
            let mut broken = false;
            while filled < wanted && !self.stop.load(Ordering::Relaxed) {
                match response.read(&mut buffer[filled..wanted]) {
                    Ok(0) => {
                        ended = true;
                        break;
                    }
                    Ok(count) => {
                        filled += count;
                        self.received.fetch_add(count as u64, Ordering::Relaxed);
                    }
                    Err(_) => {
                        broken = true;
                        break;
                    }
                }
            }
            if segments::write_at(self.file, &buffer[..filled], position).is_err() {
                self.fail("Cannot write downloaded data; check the free space".into());
                return Leave::Stop;
            }
            {
                let mut parts = self.parts.lock().unwrap();
                parts.advance(part, filled as u64);
                if ended && end == u64::MAX {
                    parts.finish(part);
                    return Leave::Done;
                }
            }
            if broken || ended {
                let (position, end) = self.parts.lock().unwrap().range(part);
                return if position >= end {
                    Leave::Done
                } else {
                    Leave::Broken
                };
            }
            if self.stop.load(Ordering::Relaxed) {
                return Leave::Stop;
            }
            bytes += filled as u64;
            if window.elapsed() >= JUDGE {
                let speed = bytes as f64 / window.elapsed().as_secs_f64();
                window = Instant::now();
                bytes = 0;
                let (position, end) = self.parts.lock().unwrap().range(part);
                if self.limit.load(Ordering::Relaxed) > 1
                    && self.sources.measured(source, speed)
                    && end - position > segments::LEAST
                {
                    return Leave::Move;
                }
            }
        }
    }
}

/// The path in the form that Windows accepts beyond 260 characters. The
/// standard library does this by itself, direct calls to Windows do not.
#[cfg(windows)]
fn long_path(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let Ok(path) = std::path::absolute(path) else {
        return path.to_owned();
    };
    let (start, skip) = match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) => (r"\\?\", 0),
            // \\server\share becomes \\?\UNC\server\share.
            Prefix::UNC(..) => (r"\\?\UNC\", 2),
            _ => return path,
        },
        _ => return path,
    };
    let mut long = std::ffi::OsString::from(start);
    if skip == 0 {
        long.push(&path);
    } else {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let rest = path
            .as_os_str()
            .encode_wide()
            .skip(skip)
            .collect::<Vec<_>>();
        long.push(std::ffi::OsString::from_wide(&rest));
    }
    long.into()
}

#[cfg(windows)]
fn move_without_replace(source: &Path, destination: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |path: &Path| -> Vec<u16> {
        long_path(path)
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect()
    };
    let (source, target) = (wide(source), wide(destination));
    if source[..source.len() - 1].contains(&0) || target[..target.len() - 1].contains(&0) {
        return Err("Invalid download destination".into());
    }
    let moved = unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(source.as_ptr(), target.as_ptr(), 0)
    };
    if moved != 0 {
        Ok(())
    } else {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            Err("Destination file already exists".into())
        } else {
            Err("Cannot finalize downloaded file".into())
        }
    }
}

#[cfg(not(windows))]
fn move_without_replace(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::hard_link(source, destination).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            "Destination file already exists"
        } else {
            "Cannot finalize downloaded file"
        }
        .to_string()
    })?;
    std::fs::remove_file(source).map_err(|_| "Cannot remove temporary download".into())
}

#[derive(Default)]
struct SlotState {
    /// Transfers that have a slot.
    running: Vec<Control>,
    /// Transfers that are ready and wait for a slot.
    waiting: Vec<Control>,
}

impl SlotState {
    fn wait(&mut self, control: &Control) {
        if !self.waiting.iter().any(|other| other.id == control.id) {
            self.waiting.push(control.clone());
        }
    }

    /// Whether the transfer was waiting.
    fn leave(&mut self, control: &Control) -> bool {
        let count = self.waiting.len();
        self.waiting.retain(|other| other.id != control.id);
        self.waiting.len() != count
    }

    fn first_waiting(&self) -> Option<(u64, u64)> {
        self.waiting
            .iter()
            .filter(|control| control.state() != State::Paused)
            .map(Control::rank)
            .min()
    }
}

/// Whether a running transfer has to make room for one with a higher priority.
fn must_yield(control: &Control) -> bool {
    slots().0.lock().is_ok_and(|state| {
        state.running.len() >= max_concurrent()
            && state.running.iter().map(Control::rank).max() == Some(control.rank())
            && state
                .first_waiting()
                .is_some_and(|first| first < control.rank())
    })
}

static SLOTS: std::sync::OnceLock<(Mutex<SlotState>, std::sync::Condvar)> =
    std::sync::OnceLock::new();
static MAX_CONCURRENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(3);

fn slots() -> &'static (Mutex<SlotState>, std::sync::Condvar) {
    SLOTS.get_or_init(Default::default)
}

/// Reserve a transfer's place in the queue before its worker thread starts, so
/// the start order does not depend on thread scheduling.
pub fn enqueue(control: &Control) {
    if let Ok(mut state) = slots().0.lock() {
        state.wait(control);
    }
}

fn leave_queue(control: &Control) {
    let (lock, changed) = slots();
    if let Ok(mut state) = lock.lock() {
        state.leave(control);
        changed.notify_all();
    }
}

pub fn max_concurrent() -> usize {
    MAX_CONCURRENT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_max_concurrent(value: usize) -> Result<(), &'static str> {
    if !(1..=20).contains(&value) {
        return Err("Concurrent downloads must be between 1 and 20");
    }
    MAX_CONCURRENT.store(value, std::sync::atomic::Ordering::Relaxed);
    slots().1.notify_all();
    Ok(())
}

struct Slot {
    id: u64,
}
impl Slot {
    fn acquire(control: &Control) -> Result<Self, String> {
        let (lock, changed) = slots();
        let mut state = lock.lock().map_err(|_| "Download queue unavailable")?;
        loop {
            match control.state() {
                State::Cancelled => {
                    state.leave(control);
                    changed.notify_all();
                    return Err("Download cancelled".into());
                }
                // A paused transfer must not block the ones behind it.
                State::Paused => {
                    if state.leave(control) {
                        changed.notify_all();
                    }
                }
                _ => {
                    state.wait(control);
                    if state.running.len() < max_concurrent()
                        && state.first_waiting() == Some(control.rank())
                    {
                        state.leave(control);
                        state.running.push(control.clone());
                        // Another slot may be free for the next in line.
                        changed.notify_all();
                        return Ok(Self { id: control.id });
                    }
                }
            }
            state = changed
                .wait_timeout(state, Duration::from_millis(200))
                .map_err(|_| "Download queue unavailable")?
                .0;
        }
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        let (lock, changed) = slots();
        if let Ok(mut state) = lock.lock() {
            state.running.retain(|control| control.id != self.id);
            changed.notify_all();
        }
    }
}

#[cfg(all(test, windows))]
mod long_path_tests {
    use super::long_path;
    use std::path::Path;

    #[test]
    fn local_and_network_paths_get_their_long_form() {
        let long = |path: &str| long_path(Path::new(path)).to_string_lossy().into_owned();
        assert_eq!(long(r"D:\a\b.mkv"), r"\\?\D:\a\b.mkv");
        assert_eq!(long(r"\\nas\media\b.mkv"), r"\\?\UNC\nas\media\b.mkv");
        assert_eq!(long(r"\\?\D:\a\b.mkv"), r"\\?\D:\a\b.mkv");
    }
}
