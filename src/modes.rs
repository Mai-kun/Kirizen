//! Shortcuts pick a rectangle in the already frozen image. Window geometry
//! is a live suggestion only. The preview always includes any occluding pixels.
use kirizen::{
    image::{Layout, Rect},
    windows::Desktop,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
    UI::WindowsAndMessaging::*,
};

pub(crate) fn cursor(d: &Desktop) -> Option<(u32, u32)> {
    let mut p = POINT::default();
    // SAFETY: this PMv2 worker supplies writable POINT storage.
    if unsafe { GetCursorPos(&mut p) } == 0 {
        return None;
    }
    d.layout().local_pixel(d.origin(), (p.x, p.y)).ok()
}

fn clipped(origin: (i32, i32), layout: Layout, bounds: [i32; 4]) -> Option<Rect> {
    let [l, t, r, b] = bounds;
    let local = |value: i32, start: i32, extent: u32| {
        (i64::from(value) - i64::from(start)).clamp(0, i64::from(extent)) as u32
    };
    Rect::new(
        local(l, origin.0, layout.width()),
        local(t, origin.1, layout.height()),
        local(r, origin.0, layout.width()),
        local(b, origin.1, layout.height()),
    )
    .ok()
}

fn contains(rect: Rect, (x, y): (u32, u32)) -> bool {
    let [l, t, r, b] = rect.bounds();
    (l..r).contains(&x) && (t..b).contains(&y)
}

pub(crate) fn monitor(d: &Desktop, point: (u32, u32)) -> Option<Rect> {
    d.outputs()
        .iter()
        .filter_map(|o| clipped(d.origin(), d.layout(), o.bounds))
        .find(|&rect| contains(rect, point))
}

struct Search {
    skip: HWND,
    origin: (i32, i32),
    layout: Layout,
    point: (u32, u32),
    found: Option<Rect>,
}

unsafe extern "system" fn candidate(hwnd: HWND, data: LPARAM) -> i32 {
    // SAFETY: EnumWindows runs synchronously. Its context is the unique
    // stack-local Search in window(), with no other active borrow. All HWNDs
    // are borrowed. A concurrently destroyed target can fail these queries.
    unsafe {
        let search = &mut *(data as *mut Search);
        if hwnd == search.skip
            || IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
            || hwnd == GetShellWindow()
        {
            return 1;
        }
        let mut cloaked = 0u32;
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        ) < 0
            || cloaked != 0
            || DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                std::ptr::from_mut(&mut bounds).cast(),
                size_of::<RECT>() as u32,
            ) < 0
        {
            return 1;
        }
        if let Some(rect) = clipped(
            search.origin,
            search.layout,
            [bounds.left, bounds.top, bounds.right, bounds.bottom],
        ) && contains(rect, search.point)
        {
            search.found = Some(rect);
            return 0;
        }
        1
    }
}

pub(crate) fn window_at(d: &Desktop, overlay: HWND, point: (u32, u32)) -> Option<Rect> {
    let mut search = Search {
        skip: overlay,
        origin: d.origin(),
        layout: d.layout(),
        point,
        found: None,
    };
    // SAFETY: the callback borrows only this Search until enumeration returns.
    // No target receives a message or supplies pixel data. Stop at the first
    // visible top-level frame covering the pointer, ignoring our own popup.
    unsafe {
        EnumWindows(Some(candidate), std::ptr::from_mut(&mut search) as LPARAM);
    }
    search.found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_geometry_and_partial_windows() {
        let select = |bounds| clipped((-1920, 0), Layout::packed(3840, 1080).unwrap(), bounds);
        let left = select([-1920, 0, 0, 1080]).unwrap();
        assert!(contains(left, (1919, 1079)));
        assert!(!contains(left, (1920, 1079)));
        assert_eq!(
            select([-50, -10, 80, 900]).unwrap().bounds(),
            [1870, 0, 2000, 900]
        );
        assert_eq!(
            select([i32::MIN, 0, i32::MAX, 5000]).unwrap().bounds(),
            [0, 0, 3840, 1080]
        );
        assert!(select([-3000, -150, -1920, 0]).is_none());
    }
}
