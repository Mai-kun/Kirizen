//! Windows application identity shared by visible top-level windows.
use std::{
    ptr::null,
    sync::{Mutex, Once},
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HWND},
        System::LibraryLoader::{
            GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        },
        UI::{
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            WindowsAndMessaging::*,
        },
    },
    core::{s, w},
};

fn load(size: i32) -> HICON {
    // SAFETY: the module is this executable, resource ordinal 1 is embedded by
    // build.rs. Without LR_SHARED the resulting handle belongs to the caller.
    unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            size,
            size,
            0,
        )
    }
}

/// Return an owned tray icon. The tray already destroys it after NIM_DELETE.
/// Avoid loading the Shell, DWM or common controls for the minimal listener.
pub fn tray_icon() -> HICON {
    load(32)
}

fn cached(size: i32) -> HICON {
    // WM_SETICON only borrows its HICON. Keep one per actual pixel size until
    // process exit, shared by every editor, dialog and DPI change. LR_SHARED
    // alone may return an earlier resource loaded at a different resolution.
    static ICONS: Mutex<Vec<(i32, usize)>> = Mutex::new(Vec::new());
    let mut icons = ICONS.lock().unwrap();
    let size = size.clamp(1, 256);
    if let Some((_, icon)) = icons.iter().find(|(px, _)| *px == size) {
        return *icon as HICON;
    }
    let icon = load(size);
    if !icon.is_null() {
        icons.push((size, icon as usize));
    }
    icon
}

/// Set the taskbar group and icons before showing a window. An installed
/// window matches both Setup links. Portable windows stay in their own group.
///
/// # Safety
/// `hwnd` is a live application window on this thread. Its procedure must
/// allow synchronous WM_SETICON, and any previous icons remain caller-owned.
pub unsafe fn attach(hwnd: HWND) {
    static GROUP: Once = Once::new();
    GROUP.call_once(|| {
        let installed = std::env::current_exe()
            .is_ok_and(|exe| exe.with_file_name("kirizen.installed").is_file());
        let id = if installed {
            w!("Mai-kun.Kirizen.Capture")
        } else {
            w!("Mai-kun.Kirizen.Portable")
        };
        // Even a reference inside an unused dialog procedure can add a
        // static Shell32 import to the resident listener. Resolve the API
        // only for processes that actually present a top-level window.
        type SetAppId = unsafe extern "system" fn(*const u16) -> i32;
        // SAFETY: the documented signature is HRESULT (PCWSTR). Pin the
        // system module for the call, pass a static terminated ID and never
        // retain the function pointer. Failure leaves shell defaults.
        unsafe {
            let module = LoadLibraryExW(
                w!("shell32.dll"),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if !module.is_null() {
                if let Some(proc) =
                    GetProcAddress(module, s!("SetCurrentProcessExplicitAppUserModelID"))
                {
                    let set =
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, SetAppId>(proc);
                    set(id);
                }
                FreeLibrary(module);
            }
        }
    });
    // SAFETY: same window and reentrancy contract as the caller.
    unsafe { resize(hwnd, GetDpiForWindow(hwnd)) };
}

/// Reapply both caption and task-switcher icons on WM_DPICHANGED.
///
/// # Safety
/// Same window and reentrancy requirements as [`attach`].
pub unsafe fn resize(hwnd: HWND, dpi: u32) {
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        // SAFETY: documented scalar metric and pixel density.
        let icon = cached(unsafe { GetSystemMetricsForDpi(metric, dpi.max(96)) });
        if !icon.is_null() {
            // SAFETY: hwnd belongs to this thread. Cached handles outlive the
            // window. No cache lock is held across the synchronous callback.
            unsafe { SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize) };
        }
    }
}

#[test]
fn caption_and_task_switcher_have_distinct_native_sizes() {
    use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
    for px in [16, 24, 32, 48, 64] {
        let icon = cached(px);
        assert!(!icon.is_null());
        assert_eq!(cached(px), icon);
        let mut info = ICONINFO::default();
        let mut bitmap = BITMAP::default();
        // SAFETY: the cache retains the icon. GetIconInfo supplies two private
        // bitmap copies, released here after reading the color plane metadata.
        unsafe {
            assert_ne!(GetIconInfo(icon, &mut info), 0);
            let bytes = GetObjectW(
                info.hbmColor,
                size_of::<BITMAP>() as i32,
                std::ptr::from_mut(&mut bitmap).cast(),
            );
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);
            assert_eq!(bytes, size_of::<BITMAP>() as i32);
        }
        assert_eq!((bitmap.bmWidth, bitmap.bmHeight), (px, px));
    }
}
