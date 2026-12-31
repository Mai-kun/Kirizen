//! Best-effort Settings placement. Keep machine-specific coordinates out of
//! both the portable package and the user's editable preferences.
use super::*;
use kirizen::export::pin_local_parent;
use ring::digest::{SHA256, digest};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_OPEN_REPARSE_POINT, GetFileInformationByHandle,
};

const MIN: (i32, i32) = (746, 420);
const INITIAL: (i32, i32) = (900, 700);

fn state(write: bool) -> Option<File> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let hash = digest(&SHA256, exe.parent()?.as_os_str().as_encoded_bytes());
    let key = u128::from_be_bytes(hash.as_ref()[..16].try_into().ok()?);
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Kirizen");
    let _root = pin_local_parent(&dir).ok()?;
    if write && !dir.try_exists().ok()? {
        fs::create_dir(&dir).ok()?;
    }
    let path = dir.join(format!("settings-window-{key:032x}.state"));
    let _pins = pin_local_parent(&path).ok()?;
    let file = File::options()
        .read(true)
        .write(write)
        .create(write)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the single exclusive handle stays live through validation and
    // I/O. Never truncate a file through a junction, symlink or hard link.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
        || info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || file.metadata().ok()?.len() > 128
    {
        return None;
    }
    Some(file)
}

#[derive(Clone, Copy)]
struct Placement {
    bounds: RECT,
    dpi: u32,
    maximized: bool,
}

impl Placement {
    fn parse(text: &str) -> Option<Self> {
        let mut fields = text.strip_prefix("v1 ")?.split(' ');
        let mut coordinate = || {
            let n = fields.next()?.parse::<i32>().ok()?;
            (-1_000_000..=1_000_000).contains(&n).then_some(n)
        };
        let bounds = RECT {
            left: coordinate()?,
            top: coordinate()?,
            right: coordinate()?,
            bottom: coordinate()?,
        };
        let dpi = fields.next()?.parse().ok()?;
        let maximized = fields.next()?.parse().ok()?;
        (fields.next().is_none()
            && (96..=960).contains(&dpi)
            && (1..=65536).contains(&(bounds.right - bounds.left))
            && (1..=65536).contains(&(bounds.bottom - bounds.top)))
        .then_some(Self {
            bounds,
            dpi,
            maximized,
        })
    }

    fn load() -> Option<Self> {
        let mut text = String::new();
        state(false)?.read_to_string(&mut text).ok()?;
        Self::parse(&text)
    }
}

fn monitor(handle: HMONITOR, hwnd: HWND) -> Option<(MONITORINFO, u32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    let (mut dpi, mut vertical) = (0, 0);
    // SAFETY: Windows fills local output slots for a present display. The
    // Settings thread is per-monitor aware before creating the window.
    unsafe {
        if GetMonitorInfoW(handle, &mut info) == 0 {
            return None;
        }
        if GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) < 0 {
            dpi = GetDpiForWindow(hwnd);
        }
    }
    let area = info.rcWork;
    (area.right > area.left && area.bottom > area.top).then_some((info, dpi.clamp(96, 960)))
}

fn frame(dpi: u32) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: local in/out rectangle, matching top-level style and no menu.
    unsafe { AdjustWindowRectExForDpi(&mut rect, STYLE, 0, 0, dpi) };
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub(super) fn min_size(hwnd: HWND, info: &mut MINMAXINFO) {
    // SAFETY: the Settings window owns this WM_GETMINMAXINFO call.
    let handle = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if let Some((display, dpi)) = monitor(handle, hwnd) {
        let area = display.rcWork;
        let (w, h) = frame(dpi);
        info.ptMinTrackSize.x = (scale(MIN.0, dpi) + w).min(area.right - area.left);
        info.ptMinTrackSize.y = (scale(MIN.1, dpi) + h).min(area.bottom - area.top);
    }
}

fn fit(area: RECT, dpi: u32, saved: Option<Placement>) -> [i32; 4] {
    let (dw, dh) = frame(dpi);
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let (w, h) = if let Some(old) = saved {
        // Scale the client independently of Windows' non-client metrics.
        // Preserve exact pixels on repeated launches at the same DPI.
        let (fw, fh) = frame(old.dpi);
        let resize = |n: i32| (n * dpi as i32 + old.dpi as i32 / 2) / old.dpi as i32;
        let r = old.bounds;
        (resize(r.right - r.left - fw), resize(r.bottom - r.top - fh))
    } else {
        (scale(INITIAL.0, dpi), scale(INITIAL.1, dpi))
    };
    let w = (w.max(scale(MIN.0, dpi)) + dw).min(width);
    let h = (h.max(scale(MIN.1, dpi)) + dh).min(height);
    let (x, y) = if let Some(old) = saved {
        (
            old.bounds.left.clamp(area.left, area.right - w),
            old.bounds.top.clamp(area.top, area.bottom - h),
        )
    } else {
        (area.left + (width - w) / 2, area.top + (height - h) / 2)
    };
    [x, y, w, h]
}

pub(super) fn restore(hwnd: HWND) -> bool {
    let saved = Placement::load();
    // SAFETY: the hidden window belongs to this UI thread. The optional
    // rectangle is validated and live for the monitor lookup.
    let handle = unsafe {
        match saved {
            Some(p) => MonitorFromRect(&p.bounds, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
        }
    };
    let Some((display, dpi)) = monitor(handle, hwnd) else {
        return false;
    };
    let [x, y, w, h] = fit(display.rcWork, dpi, saved);
    // SAFETY: no visibility, activation or z-order change. A monitor
    // transition can synchronously apply a WM_DPICHANGED suggestion. Set
    // the desired physical rectangle again only after that transition.
    unsafe {
        let before = GetDpiForWindow(hwnd);
        let place = || SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        if place() == 0 || (GetDpiForWindow(hwnd) != before && place() == 0) {
            return false;
        }
    }
    saved.is_some_and(|p| p.maximized)
}

fn placement(hwnd: HWND) -> Option<Placement> {
    let mut p = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as _,
        ..Default::default()
    };
    // SAFETY: the window is still alive at close. GetWindowPlacement fills
    // the initialized local structure, even when minimized or maximized.
    if unsafe { GetWindowPlacement(hwnd, &mut p) } == 0 {
        return None;
    }
    let r = p.rcNormalPosition;
    // SAFETY: local restore rectangle. Settings is a non-tool top-level
    // window, so convert its workspace coordinates to screen coordinates.
    let handle = unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) };
    let (display, dpi) = monitor(handle, hwnd)?;
    let dx = display.rcWork.left - display.rcMonitor.left;
    let dy = display.rcWork.top - display.rcMonitor.top;
    Some(Placement {
        bounds: RECT {
            left: r.left + dx,
            top: r.top + dy,
            right: r.right + dx,
            bottom: r.bottom + dy,
        },
        dpi,
        maximized: p.showCmd == SW_SHOWMAXIMIZED as u32
            || (p.showCmd == SW_SHOWMINIMIZED as u32 && p.flags & WPF_RESTORETOMAXIMIZED != 0),
    })
}

pub(super) fn save(hwnd: HWND) {
    let Some(p) = placement(hwnd) else { return };
    let r = p.bounds;
    let text = format!(
        "v1 {} {} {} {} {} {}",
        r.left, r.top, r.right, r.bottom, p.dpi, p.maximized
    );
    if let Some(mut file) = state(true)
        && file.write_all(text.as_bytes()).is_ok()
    {
        let _ = file.set_len(text.len() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_or_unsupported_state_is_ignored() {
        for data in [
            "v2 0 0 900 650 96 true",
            "v1 2147483647 0 900 650 96 false",
            "v1 0 0 100000 650 96 true",
            "v1 0 40 900 30 96 true",
            "v1 0 0 900 650 0 true",
            "v1 0 0 900 650 96 true extra",
            "v1 0 0 900 650 96",
        ] {
            assert!(Placement::parse(data).is_none());
        }
    }

    #[test]
    fn negative_origin_and_changed_dpi_keep_the_restore_client_size() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1440,
        };
        let [x, y, w, h] = fit(work, 96, None);
        let border = frame(96);
        assert_eq!((w - border.0, h - border.1), INITIAL);
        let text = format!("v1 {x} {y} {} {} 96 true", x + w, y + h);
        let saved = Placement::parse(&text).unwrap();
        assert!(saved.maximized);
        assert_eq!(fit(work, 96, Some(saved)), [x, y, w, h]);
        let [x, y, w, h] = fit(work, 144, Some(saved));
        let border = frame(144);
        assert_eq!((w - border.0, h - border.1), (1350, 1050));
        assert!(x >= work.left && x + w <= 0 && y >= 0 && y + h <= work.bottom);
    }

    #[test]
    fn disconnected_monitor_and_small_work_area_keep_caption_reachable() {
        let work = RECT {
            left: 44,
            top: 20,
            right: 724,
            bottom: 400,
        };
        let old = Placement::parse("v1 -1900 900 -1000 1550 96 false").unwrap();
        assert!(!old.maximized);
        assert_eq!(fit(work, 192, Some(old)), [44, 20, 680, 380]);
    }
}
