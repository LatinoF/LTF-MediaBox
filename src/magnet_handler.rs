pub fn open_command(executable: &str) -> String {
    format!("\"{executable}\" \"%1\"")
}

/// Point magnet links that opened the app under its old name to this one.
#[cfg(windows)]
pub fn update() {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let command = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Classes\magnet\shell\open\command")
        .and_then(|key| key.get_value::<String, _>(""))
        .unwrap_or_default();
    if command.to_lowercase().contains("ltf-boxarr.exe") {
        let _ = register();
    }
}

#[cfg(windows)]
pub fn register() -> Result<(), String> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_WRITE},
    };
    let executable = std::env::current_exe().map_err(|_| "Cannot locate the executable")?;
    let executable = executable.to_str().ok_or("Invalid executable path")?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = root
        .create_subkey_with_flags(r"Software\Classes\magnet\shell\open\command", KEY_WRITE)
        .map_err(|_| "Cannot register magnet handler")?;
    key.set_value("", &open_command(executable))
        .map_err(|_| "Cannot register magnet handler".to_owned())
}
