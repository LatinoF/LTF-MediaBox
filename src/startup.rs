//! Starting together with Windows, through the list of the current user.

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows notes programs switched off in Task Manager.
/// Added to `--after-update` when nobody asked for the restart.
pub const IN_BACKGROUND: &str = "--in-background";

/// Whether this start follows an update or import made by hand. The window
/// then opens in front, also when the app is set to start minimized.
pub fn asked_restart(args: impl IntoIterator<Item = String>) -> bool {
    let args = args.into_iter().collect::<Vec<_>>();
    args.iter()
        .any(|arg| arg == "--after-update" || arg == "--after-import")
        && !args.iter().any(|arg| arg == IN_BACKGROUND)
}

const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "LTF MediaBox";
/// Entry of the versions called LTF Boxarr.
const OLD_NAME: &str = "LTF Boxarr";

#[cfg(windows)]
fn command() -> Result<String, String> {
    let program = std::env::current_exe().map_err(|_| "Cannot locate the executable")?;
    Ok(format!("\"{}\"", program.display()))
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    is_enabled_as(NAME)
}

#[cfg(windows)]
fn is_enabled_as(name: &str) -> bool {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let listed = user
        .open_subkey(RUN)
        .and_then(|key| key.get_value::<String, _>(name))
        .is_ok();
    // An odd first byte means switched off.
    let blocked = user
        .open_subkey(APPROVED)
        .and_then(|key| key.get_raw_value(name))
        .is_ok_and(|value| value.bytes.first().is_some_and(|byte| byte % 2 == 1));
    listed && !blocked
}

/// Remove the entry of the old name; true when it started the app.
#[cfg(windows)]
fn take_old_entry() -> bool {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_WRITE},
    };
    let enabled = is_enabled_as(OLD_NAME);
    let user = RegKey::predef(HKEY_CURRENT_USER);
    for path in [RUN, APPROVED] {
        if let Ok(key) = user.open_subkey_with_flags(path, KEY_WRITE) {
            let _ = key.delete_value(OLD_NAME);
        }
    }
    enabled
}

#[cfg(windows)]
pub fn set(enabled: bool) -> Result<(), String> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_WRITE},
    };
    const FAILED: &str = "Cannot change the programs that start with Windows";
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let remove = |path: &str| match user
        .open_subkey_with_flags(path, KEY_WRITE)
        .and_then(|key| key.delete_value(NAME))
    {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(FAILED.to_owned()),
        _ => Ok(()),
    };
    remove(APPROVED)?;
    if !enabled {
        return remove(RUN);
    }
    let (key, _) = user
        .create_subkey_with_flags(RUN, KEY_WRITE)
        .map_err(|_| FAILED)?;
    key.set_value(NAME, &command()?).map_err(|_| FAILED.into())
}

/// Correct the entry after the program was moved to another folder, and
/// take over the entry of the old name.
pub fn update() {
    if take_old_entry() || is_enabled() {
        let _ = set(true);
    }
}
