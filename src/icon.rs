//! Application icon for the window, which WinUI only accepts as a file path.

use std::sync::OnceLock;

const ICON: &[u8] = include_bytes!("../assets/icon.ico");

fn write_icon() -> Option<String> {
    let folder = directories::ProjectDirs::from("", "LTF", "LTF MediaBox")?
        .cache_dir()
        .to_path_buf();
    // A new name for every new icon: Windows keeps icons by file name.
    let stamp = ICON.iter().fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    });
    let name = format!("icon-{:08x}.ico", stamp as u32);
    let path = folder.join(&name);
    if std::fs::read(&path).ok().as_deref() != Some(ICON) {
        std::fs::create_dir_all(&folder).ok()?;
        std::fs::write(&path, ICON).ok()?;
    }
    // Earlier icons.
    for entry in std::fs::read_dir(&folder).ok()?.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if file.starts_with("icon") && file.ends_with(".ico") && file != name {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    path.to_str().map(str::to_owned)
}

/// Path of the icon file. `None` keeps the default icon.
pub fn window_icon() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(write_icon).as_deref()
}
