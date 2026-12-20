#![windows_subsystem = "windows"]
mod accent;
mod icon;
mod ui;

/// After an import, the new copy starts while the old one is still closing.
fn wait_for_previous() {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if (arg == "--after-import" || arg == "--after-update")
            && let Some(id) = args.next().and_then(|value| value.parse::<u32>().ok())
        {
            unsafe {
                let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
                if !process.is_null() {
                    WaitForSingleObject(process, 15_000);
                    CloseHandle(process);
                }
            }
        }
    }
}

/// Show a message on the desktop, before the window exists.
fn notice(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "LTF MediaBox".encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING,
        )
    };
}

/// Move the data of LTF Boxarr the first time. Returns false when the app
/// must not start, so it never begins with empty settings by mistake.
fn take_over_old_data() -> bool {
    use ltf_mediabox::{instance, migrate};
    if !migrate::pending() {
        return true;
    }
    if instance::old_app_running() {
        notice(
            "LTF Boxarr is still open. Close it, also from the tray, then start LTF MediaBox again to bring over its settings and downloads.",
        );
        return false;
    }
    match migrate::run() {
        Ok(()) => true,
        Err(error) => {
            notice(&format!(
                "The data of LTF Boxarr could not be moved to LTF MediaBox: {error}. Nothing was changed; start the app again to retry."
            ));
            false
        }
    }
}

fn main() {
    wait_for_previous();
    if !ltf_mediabox::instance::claim() {
        if let Some(magnet) = std::env::args()
            .skip(1)
            .find(|arg| arg.starts_with("magnet:"))
        {
            // Handed over without bringing the window forward, so several
            // links can be opened from the browser one after another.
            let _ = ltf_mediabox::instance::inbox()
                .and_then(|folder| ltf_mediabox::instance::send_to(&folder, &magnet));
        } else {
            ltf_mediabox::instance::show_running();
        }
        return;
    }
    if let Ok(executable) = std::env::current_exe() {
        ltf_mediabox::update::clean_up(&executable);
        ltf_mediabox::update::fix_name(&executable);
    }
    if !take_over_old_data() {
        return;
    }
    if let Some(last) = ltf_mediabox::window_state::load() {
        windows_reactor::set_window_placement(
            last.left,
            last.top,
            last.right,
            last.bottom,
            last.maximized,
        );
    }
    if let Err(error) = windows_reactor::App::run_component::<ui::MediaBox>(()) {
        eprintln!("Could not start LTF MediaBox: {error}");
    }
}
