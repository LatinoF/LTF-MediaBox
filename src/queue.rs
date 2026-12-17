use crate::torbox::{CloudFile, CloudItem};
use crate::transfer::{Control, Progress, State};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueueRecord {
    pub item: CloudItem,
    pub file: CloudFile,
    pub destination: String,
    #[serde(default)]
    pub failed: bool,
    #[serde(default)]
    pub pack: Option<PackGroup>,
    #[serde(default)]
    pub account: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountStatus {
    Matches,
    Unbound,
    Different,
    NoKey,
}

pub fn account_status(record: &QueueRecord, current_fingerprint: Option<&str>) -> AccountStatus {
    let Some(current) = current_fingerprint else {
        return AccountStatus::NoKey;
    };
    match record.account.as_deref() {
        None => AccountStatus::Unbound,
        Some(saved) if saved == current => AccountStatus::Matches,
        Some(_) => AccountStatus::Different,
    }
}

pub fn account_error(
    record: &QueueRecord,
    current_fingerprint: Option<&str>,
) -> Option<&'static str> {
    match account_status(record, current_fingerprint) {
        AccountStatus::Matches => None,
        AccountStatus::Unbound => {
            Some("Confirm that this legacy download belongs to the current Torbox account")
        }
        AccountStatus::Different => Some("This download belongs to a different Torbox account"),
        AccountStatus::NoKey => Some("Set your Torbox API key in Settings"),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackGroup {
    pub id: String,
    pub name: String,
    pub folder: String,
}

impl PackGroup {
    pub fn new(name: String, folder: String) -> Result<Self, String> {
        use ring::rand::SecureRandom;
        let mut bytes = [0u8; 16];
        ring::rand::SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| "Cannot create a download group".to_owned())?;
        let id = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self { id, name, folder })
    }
}

#[derive(Debug)]
pub struct PackProgress {
    pub bytes: u64,
    pub total: Option<u64>,
    pub bytes_per_second: f64,
    pub completed: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub active: usize,
    pub paused: usize,
    pub queued: usize,
}

impl PackProgress {
    /// Overall state: active work first, then anything that needs attention.
    pub fn state(&self) -> State {
        if self.active > 0 {
            State::Running
        } else if self.queued > 0 {
            State::Queued
        } else if self.paused > 0 {
            State::Paused
        } else if self.failed > 0 {
            State::Failed
        } else if self.completed > 0 {
            State::Completed
        } else {
            State::Cancelled
        }
    }
}

pub fn aggregate_pack<'a>(members: impl IntoIterator<Item = (&'a Progress, u64)>) -> PackProgress {
    let mut result = PackProgress {
        bytes: 0,
        total: Some(0),
        bytes_per_second: 0.0,
        completed: 0,
        failed: 0,
        cancelled: 0,
        active: 0,
        paused: 0,
        queued: 0,
    };
    for (progress, known_size) in members {
        result.bytes = result.bytes.saturating_add(progress.bytes);
        let size = progress.total.or((known_size > 0).then_some(known_size));
        result.total = result
            .total
            .zip(size)
            .and_then(|(total, size)| total.checked_add(size));
        match progress.state {
            State::Running => {
                result.active += 1;
                result.bytes_per_second += progress.bytes_per_second.max(0.0);
            }
            State::Queued => result.queued += 1,
            State::Paused => result.paused += 1,
            State::Completed => result.completed += 1,
            State::Failed => result.failed += 1,
            State::Cancelled => result.cancelled += 1,
        }
    }
    result
}

pub fn prepare_pack(
    item: &CloudItem,
    root: &Path,
    account: &str,
) -> Result<Vec<QueueRecord>, String> {
    if !item.ready || item.queued || item.files.is_empty() {
        return Err("The cloud item is not ready for download".into());
    }
    // A pack with a single file is saved directly in the download folder.
    if let [file] = item.files.as_slice() {
        let mut metadata = item.clone();
        metadata.files.clear();
        return Ok(vec![QueueRecord {
            item: metadata,
            file: file.clone(),
            destination: root
                .join(crate::transfer::safe_filename(&file.name))
                .to_string_lossy()
                .into_owned(),
            failed: false,
            pack: None,
            account: Some(account.to_owned()),
        }]);
    }
    let folder = root.join(crate::transfer::safe_filename(&item.name));
    let group = PackGroup::new(item.name.clone(), folder.to_string_lossy().into_owned())?;
    let mut item_metadata = item.clone();
    item_metadata.files.clear();
    Ok(item
        .files
        .iter()
        .map(|file| QueueRecord {
            item: item_metadata.clone(),
            file: file.clone(),
            destination: folder
                .join(crate::transfer::safe_relative_path(&file.name))
                .to_string_lossy()
                .into_owned(),
            failed: false,
            pack: Some(group.clone()),
            account: Some(account.to_owned()),
        })
        .collect())
}

#[derive(Default)]
pub struct TickScheduler {
    pending: bool,
}

impl TickScheduler {
    pub fn request(&mut self) -> bool {
        if self.pending {
            false
        } else {
            self.pending = true;
            true
        }
    }

    pub fn received(&mut self) {
        self.pending = false;
    }
}

pub fn restored_control(record: &QueueRecord) -> Control {
    let control = Control::default();
    if record.failed {
        control.fail("Previous transfer failed. Select Retry to try again.");
    } else {
        control.set(State::Paused);
    }
    // What was received before is shown at once, not only once it starts.
    let size = Some(record.file.size).filter(|size| *size > 0);
    let saved = crate::transfer::saved_bytes(std::path::Path::new(&record.destination), size);
    control.show_saved(saved, size);
    control
}

pub fn path() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("", "LTF", "LTF MediaBox")
        .map(|d| d.data_dir().join("queue.json"))
        .ok_or_else(|| "Cannot locate download queue".into())
}
pub fn load_from(path: &Path) -> Result<Vec<QueueRecord>, String> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let data = std::fs::read(path).map_err(|_| "Cannot read download queue")?;
    serde_json::from_slice(&data).map_err(|_| "Invalid download queue".into())
}
pub fn save_to(path: &Path, records: &[QueueRecord]) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(records).map_err(|_| "Cannot serialize download queue")?;
    std::fs::create_dir_all(path.parent().ok_or("Invalid download queue path")?)
        .map_err(|_| "Cannot create download queue directory")?;
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite)
        .write(|file| std::io::Write::write_all(file, &data))
        .map_err(|_| "Cannot save download queue".into())
}
