use ltf_mediabox::tray::{TrayPolicy, WindowAction};

#[test]
fn tray_policy_never_hides_without_a_working_icon() {
    let policy = TrayPolicy {
        close_to_tray: true,
        minimize_to_tray: true,
        icon_available: false,
    };
    assert_eq!(policy.on_close(), WindowAction::PassThrough);
    assert_eq!(policy.on_minimize(), WindowAction::PassThrough);
}

#[test]
fn tray_policy_hides_only_for_enabled_actions() {
    let policy = TrayPolicy {
        close_to_tray: true,
        minimize_to_tray: false,
        icon_available: true,
    };
    assert_eq!(policy.on_close(), WindowAction::Hide);
    assert_eq!(policy.on_minimize(), WindowAction::PassThrough);
}

#[test]
#[ignore = "requires an interactive Windows desktop and notification area"]
fn native_close_to_tray_hides_and_can_be_disabled() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, IsWindow, IsWindowVisible, SIZE_MINIMIZED, SW_SHOW,
        SendMessageW, ShowWindow, WM_APP, WM_CLOSE, WM_LBUTTONUP, WM_SIZE, WS_OVERLAPPEDWINDOW,
    };
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "LTF MediaBox\0".encode_utf16().collect();
    // The test owns this temporary window and creates no application data.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            300,
            200,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!hwnd.is_null());
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
    ltf_mediabox::tray::configure(true, false).unwrap();
    unsafe {
        SendMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    assert_ne!(unsafe { IsWindow(hwnd) }, 0);
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    ltf_mediabox::tray::configure(false, false).unwrap();
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
    ltf_mediabox::tray::configure(false, true).unwrap();
    unsafe {
        SendMessageW(hwnd, WM_SIZE, SIZE_MINIMIZED as usize, 0);
        SendMessageW(hwnd, WM_APP + 0x38a, 0, 0);
    }
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    unsafe {
        SendMessageW(hwnd, WM_APP + 0x389, 0, WM_LBUTTONUP as isize);
    }
    assert_ne!(unsafe { IsWindowVisible(hwnd) }, 0);
    ltf_mediabox::tray::configure(false, false).unwrap();
    unsafe {
        DestroyWindow(hwnd);
    }
}
