//! Keeps one running copy, so two processes never write the same queue file.
//! A second start hands its magnet link to the first one through a folder.

use std::path::{Path, PathBuf};

pub fn inbox() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("", "LTF", "LTF MediaBox")
        .map(|folders| folders.data_dir().join("inbox"))
        .ok_or_else(|| "Cannot locate the application folder".into())
}

/// Leave a magnet link for the running copy.
pub fn send_to(folder: &Path, magnet: &str) -> Result<(), String> {
    if !crate::torrents::valid_magnet(magnet) {
        return Err("Invalid magnet".into());
    }
    std::fs::create_dir_all(folder).map_err(|_| "Cannot create the inbox folder")?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_nanos())
        .unwrap_or_default();
    let name = format!("{stamp}-{}.magnet", std::process::id());
    // Written atomically, so the reader never sees half a link.
    atomicwrites::AtomicFile::new(folder.join(name), atomicwrites::DisallowOverwrite)
        .write(|file| std::io::Write::write_all(file, magnet.as_bytes()))
        .map_err(|_| "Cannot hand over the magnet link".into())
}

/// Take every waiting magnet link, oldest first.
pub fn receive_from(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|value| value == "magnet"))
        .collect::<Vec<_>>();
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let magnet = std::fs::read_to_string(&path).ok()?;
            // A link that cannot be removed would be added again and again.
            std::fs::remove_file(&path).ok()?;
            crate::torrents::valid_magnet(&magnet).then_some(magnet)
        })
        .collect()
}

/// Returns false when another copy is already running in this session.
#[cfg(windows)]
pub fn claim() -> bool {
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    };
    let name: Vec<u16> = "Local\\LTF.MediaBox.Instance\0".encode_utf16().collect();
    // The handle stays open until the process ends, which releases the claim.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    handle.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

/// A copy of the app under its old name, LTF Boxarr, is open.
#[cfg(windows)]
pub fn old_app_running() -> bool {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW},
    };
    unsafe extern "system" fn find(window: HWND, found: LPARAM) -> i32 {
        let mut title = [0u16; 128];
        let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
        let title = String::from_utf16_lossy(&title[..length.max(0) as usize]);
        // Also while it is in the tray: the window is hidden, not closed.
        if title == "LTF Boxarr" || title.starts_with("LTF Boxarr (") {
            unsafe { *(found as *mut bool) = true };
            return 0;
        }
        1
    }
    let mut found = false;
    unsafe { EnumWindows(Some(find), (&raw mut found) as LPARAM) };
    found
}

/// Put a window above the others and give it the keyboard. Windows refuses
/// this to an app the user is not in at that moment, such as a copy that was
/// just started by an update, so the plain request is not enough.
#[cfg(windows)]
unsafe fn bring_to_front(window: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::{
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST,
            IsHungAppWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
            SetWindowPos,
        },
    };
    unsafe {
        // On top for a moment, which is always allowed, then a normal window
        // again that keeps its place above the others.
        for order in [HWND_TOPMOST, HWND_NOTOPMOST] {
            SetWindowPos(
                window,
                order,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        SetForegroundWindow(window);
        let front = GetForegroundWindow();
        // Sharing the input of the app in front lifts the refusal. One that
        // does not respond would block this one too.
        if front != window && !front.is_null() && IsHungAppWindow(front) == 0 {
            let theirs = GetWindowThreadProcessId(front, std::ptr::null_mut());
            let ours = GetCurrentThreadId();
            if theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, 1) != 0 {
                SetForegroundWindow(window);
                AttachThreadInput(ours, theirs, 0);
            }
        }
    }
}

/// Show the window of the running copy, including when it is in the tray.
#[cfg(windows)]
pub fn show_running() {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GetClassNameW, GetWindowTextW, IsIconic, SW_RESTORE, SW_SHOW, ShowWindow,
        },
    };
    unsafe extern "system" fn find(window: HWND, found: LPARAM) -> i32 {
        let mut title = [0u16; 128];
        let mut class = [0u16; 64];
        let (title, class) = unsafe {
            let title_length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            let class_length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            (
                String::from_utf16_lossy(&title[..title_length.max(0) as usize]),
                String::from_utf16_lossy(&class[..class_length.max(0) as usize]),
            )
        };
        // The class rules out other windows, such as a folder of the same name.
        if class == "WinUIDesktopWin32WindowClass" && crate::is_window_title(&title) {
            unsafe { *(found as *mut HWND) = window };
            return 0;
        }
        1
    }
    let mut window: HWND = std::ptr::null_mut();
    unsafe {
        EnumWindows(Some(find), (&raw mut window) as LPARAM);
        if !window.is_null() {
            let minimized = IsIconic(window) != 0;
            ShowWindow(window, if minimized { SW_RESTORE } else { SW_SHOW });
            bring_to_front(window);
        }
    }
}
