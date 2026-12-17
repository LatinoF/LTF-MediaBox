//! Versions before 1.28 were called LTF Boxarr and kept their data under that
//! name. The first start of LTF MediaBox moves it to the new name.

use std::path::{Path, PathBuf};

const OLD_NAME: &str = "LTF Boxarr";

/// Each folder of the old name with the folder it moves to: settings, keys,
/// queue, and lists in Roaming, the cache in Local.
fn folders() -> Vec<(PathBuf, PathBuf)> {
    let (Some(old), Some(new)) = (
        directories::ProjectDirs::from("", "LTF", OLD_NAME),
        directories::ProjectDirs::from("", "LTF", crate::APP_NAME),
    ) else {
        return Vec::new();
    };
    [
        (old.config_dir(), new.config_dir()),
        (old.cache_dir(), new.cache_dir()),
    ]
    .into_iter()
    .filter_map(|(old, new)| Some((old.parent()?.to_path_buf(), new.parent()?.to_path_buf())))
    .collect()
}

/// Data of the old name is still waiting to be moved.
pub fn pending() -> bool {
    folders()
        .iter()
        .any(|(old, new)| old.is_dir() && !new.exists())
}

/// Move every folder of the old name that has no new folder yet.
pub fn run() -> Result<(), String> {
    for (old, new) in folders() {
        move_folder(&old, &new)?;
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Every file of `from` is in `to` with the same content.
fn same_tree(from: &Path, to: &Path) -> std::io::Result<bool> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let same = if entry.file_type()?.is_dir() {
            target.is_dir() && same_tree(&entry.path(), &target)?
        } else {
            std::fs::read(entry.path())? == std::fs::read(&target).unwrap_or_default()
                && target.is_file()
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Copy `old` to `new` through a temporary folder, check the copy, and only
/// then remove `old`. Nothing happens when `new` already exists.
pub fn move_folder(old: &Path, new: &Path) -> Result<(), String> {
    if !old.is_dir() || new.exists() {
        return Ok(());
    }
    let failed = |_| format!("Cannot copy {}", old.display());
    // A copy cut short by an earlier start is ours and incomplete.
    let temporary = new.with_extension("moving");
    if temporary.exists() {
        std::fs::remove_dir_all(&temporary).map_err(failed)?;
    }
    copy_tree(old, &temporary).map_err(failed)?;
    if !same_tree(old, &temporary).map_err(failed)? {
        let _ = std::fs::remove_dir_all(&temporary);
        return Err(format!("The copy of {} does not match", old.display()));
    }
    std::fs::rename(&temporary, new).map_err(|_| format!("Cannot create {}", new.display()))?;
    // The new folder is complete; a file still in use stays behind harmlessly.
    let _ = std::fs::remove_dir_all(old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_moves_whole_and_only_once() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("LTF Boxarr");
        let new = root.path().join("LTF MediaBox");
        std::fs::create_dir_all(old.join("data/inbox")).unwrap();
        std::fs::write(old.join("settings.json"), b"{}").unwrap();
        std::fs::write(old.join("credentials.dat"), b"keys").unwrap();
        std::fs::write(old.join("data/queue.json"), b"[]").unwrap();
        // Left by a copy cut short.
        std::fs::create_dir_all(root.path().join("LTF MediaBox.moving")).unwrap();
        std::fs::write(root.path().join("LTF MediaBox.moving/stale"), b"x").unwrap();
        move_folder(&old, &new).unwrap();
        assert!(!old.exists());
        assert!(!root.path().join("LTF MediaBox.moving").exists());
        assert_eq!(std::fs::read(new.join("credentials.dat")).unwrap(), b"keys");
        assert_eq!(std::fs::read(new.join("data/queue.json")).unwrap(), b"[]");
        assert!(new.join("data/inbox").is_dir() && !new.join("stale").exists());
        // An existing new folder is never replaced.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), b"old").unwrap();
        move_folder(&old, &new).unwrap();
        assert_eq!(std::fs::read(new.join("settings.json")).unwrap(), b"{}");
        assert!(old.exists());
    }
}
