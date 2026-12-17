//! Keys and tokens, encrypted for the current Windows user.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Credentials {
    pub torbox: String,
    pub tmdb: String,
    pub anilist: String,
    pub anilist_client_id: String,
    pub refract: String,
}

pub fn path() -> Result<PathBuf, String> {
    Ok(crate::settings::config_path()?.with_file_name("credentials.dat"))
}

/// Encrypt or decrypt with the data protection key of the Windows account.
fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).map_err(|_| "Credentials are too large")?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    unsafe {
        let done = if encrypt {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if done == 0 || output.pbData.is_null() {
            return Err(if encrypt {
                "Could not encrypt the credentials".into()
            } else {
                "The saved credentials belong to another Windows account or are damaged".into()
            });
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}

/// Read the saved credentials; `None` when there are none yet.
pub fn load_from(path: &Path) -> Result<Option<Credentials>, String> {
    let data = match std::fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot read the saved credentials".into()),
    };
    serde_json::from_slice(&protect(&data, false)?)
        .map(Some)
        .map_err(|_| "The saved credentials are damaged".into())
}

pub fn save_to(path: &Path, credentials: &Credentials) -> Result<(), String> {
    let data = serde_json::to_vec(credentials).map_err(|_| "Cannot store the credentials")?;
    let data = protect(&data, true)?;
    std::fs::create_dir_all(path.parent().ok_or("Invalid credentials path")?)
        .map_err(|_| "Cannot create the settings folder")?;
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite)
        .write(|file| std::io::Write::write_all(file, &data))
        .map_err(|_| "Cannot save the credentials".into())
}

/// Service under which versions before 1.17 kept the keys.
const LEGACY_SERVICE: &str = "LTF Boxarr";

/// Entries that versions before 1.17 kept in Windows Credential Manager.
const LEGACY: [&str; 6] = [
    "torbox",
    "tmdb",
    "anilist",
    "anilist_client_id",
    "download_folder",
    "max_concurrent",
];

fn legacy_value(name: &str) -> String {
    keyring::Entry::new(LEGACY_SERVICE, name)
        .ok()
        .and_then(|entry| entry.get_password().ok())
        .unwrap_or_default()
}

fn remove_legacy_value(name: &str) {
    if let Ok(entry) = keyring::Entry::new(LEGACY_SERVICE, name) {
        let _ = entry.delete_credential();
    }
}

/// Load the credentials. The first time, they are taken over from Windows
/// Credential Manager together with the two preferences stored there. The old
/// entries are removed only after the new files have been read back.
pub fn load(settings: &mut crate::settings::AppSettings) -> Result<Credentials, String> {
    let path = path()?;
    if let Some(credentials) = load_from(&path)? {
        return Ok(credentials);
    }
    let credentials = Credentials {
        torbox: legacy_value("torbox"),
        tmdb: legacy_value("tmdb"),
        anilist: legacy_value("anilist"),
        anilist_client_id: legacy_value("anilist_client_id"),
        refract: String::new(),
    };
    let folder = legacy_value("download_folder");
    if settings.download_folder.is_empty() {
        settings.download_folder = folder;
    }
    if let Some(limit) = legacy_value("max_concurrent")
        .parse()
        .ok()
        .filter(|limit| (1..=20).contains(limit))
    {
        settings.max_concurrent = limit;
    }
    save_to(&path, &credentials)?;
    crate::settings::save(settings)?;
    let stored = load_from(&path)? == Some(credentials.clone())
        && crate::settings::load().is_ok_and(|saved| {
            saved.download_folder == settings.download_folder
                && saved.max_concurrent == settings.max_concurrent
        });
    if stored {
        LEGACY.into_iter().for_each(remove_legacy_value);
    }
    Ok(credentials)
}
