#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    PassThrough,
    Hide,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrayPolicy {
    pub close_to_tray: bool,
    pub minimize_to_tray: bool,
    pub icon_available: bool,
}
impl TrayPolicy {
    pub fn on_close(self) -> WindowAction {
        if self.icon_available && self.close_to_tray {
            WindowAction::Hide
        } else {
            WindowAction::PassThrough
        }
    }
    pub fn on_minimize(self) -> WindowAction {
        if self.icon_available && self.minimize_to_tray {
            WindowAction::Hide
        } else {
            WindowAction::PassThrough
        }
    }
}

#[cfg(windows)]
mod native {
    use super::{TrayPolicy, WindowAction};
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                DefSubclassProc, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NOTIFYICONDATAW, RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, EnumWindows, GetCursorPos,
                GetWindowTextW, GetWindowThreadProcessId, IDI_APPLICATION, LoadIconW, MF_STRING,
                PostMessageW, RegisterWindowMessageW, SIZE_MINIMIZED, SW_HIDE, SW_RESTORE,
                SetForegroundWindow, ShowWindow, TPM_RETURNCMD, TrackPopupMenu, WM_APP, WM_CLOSE,
                WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NCDESTROY, WM_RBUTTONUP, WM_SIZE,
            },
        },
    };
    static CLOSE: AtomicBool = AtomicBool::new(false);
    static MINIMIZE: AtomicBool = AtomicBool::new(false);
    static READY: AtomicBool = AtomicBool::new(false);
    static ICON: Mutex<Icon> = Mutex::new(Icon {
        id: "",
        on_light: false,
        handle: 0,
    });

    /// Icon on screen.
    struct Icon {
        id: &'static str,
        on_light: bool,
        handle: isize,
    }
    const ID: usize = 0x4c5446;
    const TRAY_MESSAGE: u32 = WM_APP + 0x389;
    const HIDE_MESSAGE: u32 = WM_APP + 0x38a;
    const RESTORE_COMMAND: usize = 1;
    const EXIT_COMMAND: usize = 2;

    unsafe extern "system" fn find_window(hwnd: HWND, param: LPARAM) -> i32 {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid != std::process::id() {
            return 1;
        }
        let mut title = [0u16; 128];
        let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        if len > 0 && crate::is_window_title(&String::from_utf16_lossy(&title[..len as usize])) {
            unsafe {
                *(param as *mut HWND) = hwnd;
            }
            return 0;
        }
        1
    }

    /// Whether the main window is on screen, so neither minimized nor hidden
    /// in the tray.
    pub fn is_window_shown() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        let mut hwnd: HWND = std::ptr::null_mut();
        unsafe {
            EnumWindows(Some(find_window), (&mut hwnd as *mut HWND) as LPARAM);
            hwnd.is_null() || (IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0)
        }
    }

    /// Whether closing the window only hides it in the tray.
    pub fn closes_to_tray() -> bool {
        READY.load(Ordering::Relaxed) && CLOSE.load(Ordering::Relaxed)
    }

    /// The main window, null before it exists.
    pub fn main_window() -> HWND {
        window()
    }

    fn window() -> HWND {
        let mut hwnd: HWND = std::ptr::null_mut();
        unsafe {
            EnumWindows(Some(find_window), (&mut hwnd as *mut HWND) as LPARAM);
        }
        hwnd
    }

    /// Whether the taskbar is light, which has its own setting in Windows.
    fn light_taskbar() -> bool {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
            .is_ok_and(|value| value != 0)
    }

    /// Picture in one color that stands out from the taskbar.
    fn create_icon(hwnd: HWND, id: &str, on_light: bool) -> isize {
        use windows_sys::Win32::{
            Graphics::Gdi::{
                BI_RGB, BITMAPINFO, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
            },
            UI::{
                HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
                WindowsAndMessaging::{CreateIconIndirect, ICONINFO, SM_CXSMICON},
            },
        };
        unsafe {
            let wanted = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd).max(96));
            let (size, mask) =
                crate::tray_icons::find(id).mask(usize::try_from(wanted).unwrap_or(16));
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = size as i32;
            // Negative for rows from top to bottom.
            info.bmiHeader.biHeight = -(size as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels = std::ptr::null_mut();
            let color = CreateDIBSection(
                std::ptr::null_mut(),
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                std::ptr::null_mut(),
                0,
            );
            if color.is_null() || pixels.is_null() {
                return 0;
            }
            let shade = if on_light { 26 } else { 255 };
            let pixels = std::slice::from_raw_parts_mut(pixels.cast::<u32>(), mask.len());
            for (pixel, opacity) in pixels.iter_mut().zip(mask) {
                *pixel = u32::from_be_bytes([*opacity, shade, shade, shade]);
            }
            let empty = CreateBitmap(size as i32, size as i32, 1, 1, std::ptr::null());
            let icon = CreateIconIndirect(&ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: empty,
                hbmColor: color,
            });
            DeleteObject(color);
            DeleteObject(empty);
            icon as isize
        }
    }

    /// Show this icon, in the color that suits the taskbar now.
    pub fn set_icon(id: &str) {
        let hwnd = window();
        let id = crate::tray_icons::find(id).id;
        let on_light = light_taskbar();
        let old = {
            let Ok(mut icon) = ICON.lock() else { return };
            if hwnd.is_null() || (icon.id == id && icon.on_light == on_light && icon.handle != 0) {
                return;
            }
            let handle = create_icon(hwnd, id, on_light);
            if handle == 0 {
                return;
            }
            std::mem::replace(
                &mut *icon,
                Icon {
                    id,
                    on_light,
                    handle,
                },
            )
        };
        unsafe {
            if READY.load(Ordering::Relaxed) {
                Shell_NotifyIconW(NIM_MODIFY, &icon_data(hwnd));
            }
            if old.handle != 0 {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon(old.handle as _);
            }
        }
    }

    /// Take the minimized window off the taskbar, after a minimized start.
    pub fn hide_minimized() {
        let hwnd = window();
        if !hwnd.is_null()
            && READY.load(Ordering::Relaxed)
            && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(hwnd) } != 0
        {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }

    /// Message sent when the taskbar was created again.
    fn taskbar_created() -> u32 {
        static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        *MESSAGE.get_or_init(|| {
            let name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
            unsafe { RegisterWindowMessageW(name.as_ptr()) }
        })
    }

    fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = ICON
            .lock()
            .map_or(std::ptr::null_mut(), |icon| icon.handle as _);
        if data.hIcon.is_null() {
            // The build script embeds the application icon as resource 1.
            data.hIcon = unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let icon = LoadIconW(module, 1 as *const u16);
                if icon.is_null() {
                    LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
                } else {
                    icon
                }
            };
        }
        for (dst, src) in data.szTip.iter_mut().zip("LTF MediaBox".encode_utf16()) {
            *dst = src;
        }
        data
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        let policy = TrayPolicy {
            close_to_tray: CLOSE.load(Ordering::Relaxed),
            minimize_to_tray: MINIMIZE.load(Ordering::Relaxed),
            icon_available: READY.load(Ordering::Relaxed),
        };
        if msg == WM_CLOSE && policy.on_close() == WindowAction::Hide {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            return 0;
        }
        if msg == WM_SIZE
            && wparam == SIZE_MINIMIZED as usize
            && policy.on_minimize() == WindowAction::Hide
        {
            unsafe {
                PostMessageW(hwnd, HIDE_MESSAGE, 0, 0);
            }
        }
        if msg == HIDE_MESSAGE {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            return 0;
        }
        if msg == TRAY_MESSAGE {
            match lparam as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => unsafe {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                },
                WM_RBUTTONUP => unsafe {
                    let menu = CreatePopupMenu();
                    if !menu.is_null() {
                        let open: Vec<u16> = "Open LTF MediaBox\0".encode_utf16().collect();
                        let exit: Vec<u16> = "Exit\0".encode_utf16().collect();
                        AppendMenuW(menu, MF_STRING, RESTORE_COMMAND, open.as_ptr());
                        AppendMenuW(menu, MF_STRING, EXIT_COMMAND, exit.as_ptr());
                        let mut point = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut point);
                        SetForegroundWindow(hwnd);
                        let choice = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD,
                            point.x,
                            point.y,
                            0,
                            hwnd,
                            std::ptr::null(),
                        );
                        DestroyMenu(menu);
                        if choice == RESTORE_COMMAND as i32 {
                            ShowWindow(hwnd, SW_RESTORE);
                            SetForegroundWindow(hwnd);
                        } else if choice == EXIT_COMMAND as i32 {
                            CLOSE.store(false, Ordering::Relaxed);
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                },
                _ => {}
            }
            return 0;
        }
        if msg == taskbar_created() && READY.load(Ordering::Relaxed) {
            unsafe { Shell_NotifyIconW(NIM_ADD, &icon_data(hwnd)) };
        }
        if msg == WM_NCDESTROY {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
                RemoveWindowSubclass(hwnd, Some(subclass), ID);
            }
            READY.store(false, Ordering::Relaxed);
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    pub fn configure(close: bool, minimize: bool) -> Result<(), String> {
        let mut hwnd: HWND = std::ptr::null_mut();
        unsafe {
            EnumWindows(Some(find_window), (&mut hwnd as *mut HWND) as LPARAM);
        }
        if hwnd.is_null() {
            return Err("Cannot find the application window for tray integration".into());
        }
        if close || minimize {
            if !READY.load(Ordering::Relaxed) {
                let data = icon_data(hwnd);
                if data.hIcon.is_null() || unsafe { Shell_NotifyIconW(NIM_ADD, &data) } == 0 {
                    return Err("Cannot create the system tray icon".into());
                }
                if unsafe { SetWindowSubclass(hwnd, Some(subclass), ID, 0) } == 0 {
                    unsafe {
                        Shell_NotifyIconW(NIM_DELETE, &data);
                    }
                    return Err("Cannot enable tray window handling".into());
                }
                READY.store(true, Ordering::Relaxed);
            }
        } else if READY.swap(false, Ordering::Relaxed) {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
                RemoveWindowSubclass(hwnd, Some(subclass), ID);
            }
        }
        CLOSE.store(close, Ordering::Relaxed);
        MINIMIZE.store(minimize, Ordering::Relaxed);
        Ok(())
    }

    #[test]
    fn every_tray_icon_becomes_a_picture() {
        use windows_sys::Win32::{
            Graphics::Gdi::{
                BITMAP, CreateCompatibleDC, DeleteDC, DeleteObject, GetObjectW, GetPixel,
                SelectObject,
            },
            UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO},
        };
        for icon in &crate::tray_icons::TRAY_ICONS {
            for on_light in [false, true] {
                let handle = create_icon(std::ptr::null_mut(), icon.id, on_light);
                assert_ne!(handle, 0, "{}", icon.id);
                unsafe {
                    let mut info: ICONINFO = std::mem::zeroed();
                    assert_ne!(GetIconInfo(handle as _, &mut info), 0);
                    let mut bitmap: BITMAP = std::mem::zeroed();
                    GetObjectW(
                        info.hbmColor,
                        size_of_val(&bitmap) as i32,
                        (&raw mut bitmap).cast(),
                    );
                    assert!(bitmap.bmWidth >= 16 && bitmap.bmWidth == bitmap.bmHeight);
                    let context = CreateCompatibleDC(std::ptr::null_mut());
                    let old = SelectObject(context, info.hbmColor);
                    let shade = if on_light { 0x001a_1a1a } else { 0x00ff_ffff };
                    assert_eq!(GetPixel(context, 8, 8), shade);
                    SelectObject(context, old);
                    DeleteDC(context);
                    DeleteObject(info.hbmColor);
                    DeleteObject(info.hbmMask);
                    DestroyIcon(handle as _);
                }
            }
        }
    }
}

#[cfg(windows)]
pub use native::{
    closes_to_tray, configure, hide_minimized, is_window_shown, main_window, set_icon,
};
