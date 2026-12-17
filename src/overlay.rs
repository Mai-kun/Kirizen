//! An opaque, physical-pixel selection surface. The source remains immutable.
//! One worker creates exactly one popup. Callbacks retain no borrowed data.
use kirizen::{
    image::{ImageView, Layout, MAX_LIVE_BYTES, Rect},
    windows::{Desktop, Frozen},
};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

pub(crate) enum Action {
    Copy,
    Save,
}

const CLASS: PCWSTR = w!("KirizenOverlay");
const CANCEL: u32 = WM_APP;
const LOST: u32 = WM_APP + 1;
static CANCELLED: AtomicBool = AtomicBool::new(false);

// Windows can dispatch focus and display changes synchronously, including
// during GetMessage. Wake the loop and invalidate pending confirmations.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Stateless HWND callback on the window thread. No allocation,
    // indexing, user pointers or unwind. Forward only original parameters.
    unsafe {
        match msg {
            // The outer loop validates the region only after presenting the frame.
            WM_PAINT => 0,
            WM_ERASEBKGND => 1,
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_CLOSE | WM_KILLFOCUS | WM_CANCELMODE => {
                CANCELLED.store(true, Ordering::Relaxed);
                PostMessageW(hwnd, CANCEL, 0, 0);
                0
            }
            WM_CAPTURECHANGED => {
                // A normal ReleaseCapture also sends this. Check the drag
                // state and actual capture owner back in the message loop.
                if PostMessageW(hwnd, LOST, 0, 0) == 0 {
                    CANCELLED.store(true, Ordering::Relaxed);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

struct Popup<'a> {
    desktop: &'a Desktop,
    hwnd: HWND,
    instance: HINSTANCE,
}

impl<'a> Popup<'a> {
    fn open(d: &'a Desktop) -> Result<Self, ()> {
        let (x, y) = d.origin();
        let w = d.layout().width() as i32;
        let h = d.layout().height() as i32;
        // SAFETY: The class name and callback are static. Only this thread
        // creates, uses and destroys the popup. No pointer to Rust state is
        // passed to User32. DWM copies both i32 attributes synchronously.
        unsafe {
            let instance = GetModuleHandleW(null());
            let cursor = LoadCursorW(null_mut(), IDC_CROSS);
            if instance.is_null() || cursor.is_null() {
                return Err(());
            }
            let class = WNDCLASSW {
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: CLASS,
                lpfnWndProc: Some(procedure),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(());
            }
            let popup = Popup {
                desktop: d,
                instance,
                hwnd: CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                    CLASS,
                    CLASS,
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                ),
            };
            if popup.hwnd.is_null() {
                return Err(());
            }
            for (key, value) in [
                (DWMWA_TRANSITIONS_FORCEDISABLED, 1i32),
                (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND),
            ] {
                if DwmSetWindowAttribute(
                    popup.hwnd,
                    key as u32,
                    std::ptr::from_ref(&value).cast(),
                    size_of::<i32>() as u32,
                ) < 0
                {
                    return Err(());
                }
            }
            let mut r = RECT::default();
            if GetWindowRect(popup.hwnd, &mut r) == 0
                || r.left != x
                || r.top != y
                || r.right.checked_sub(r.left) != Some(w)
                || r.bottom.checked_sub(r.top) != Some(h)
            {
                return Err(());
            }
            Ok(popup)
        }
    }

    fn present(&self, frame: &Frame<'_>) -> Result<(), ()> {
        let w = frame.w;
        let h = frame.h;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: Frame checks positive dimensions and an exact w*h*4 slice.
        // Top-down BGRX has no row padding. GDI reads the immutable buffer
        // synchronously and the borrowed DC is released on this same thread.
        unsafe {
            let dc = GetDC(self.hwnd);
            if dc.is_null() {
                return Err(());
            }
            let rows = SetDIBitsToDevice(
                dc,
                0,
                0,
                w as u32,
                h as u32,
                0,
                0,
                0,
                h as u32,
                frame.display.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
            let hints = draw_hints(dc, self.desktop, frame.rect);
            let flush = GdiFlush();
            let released = ReleaseDC(self.hwnd, dc);
            if rows != h
                || hints.is_err()
                || flush == 0
                || released != 1
                || ValidateRect(self.hwnd, null()) == 0
            {
                return Err(());
            }
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), ()> {
        // SAFETY: Sole owner on the creating thread. Release only this
        // popup's capture. Unregister even if creation failed.
        unsafe {
            if !self.hwnd.is_null() {
                let release_failed = GetCapture() == self.hwnd && ReleaseCapture() == 0;
                if DestroyWindow(self.hwnd) == 0 {
                    return Err(());
                }
                self.hwnd = null_mut();
                if release_failed {
                    return Err(());
                }
            }
            if !self.instance.is_null() {
                if UnregisterClassW(CLASS, self.instance) == 0 {
                    return Err(());
                }
                self.instance = null_mut();
            }
            Ok(())
        }
    }
}

impl Drop for Popup<'_> {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn draw_hints(dc: HDC, desktop: &Desktop, selection: Option<Rect>) -> Result<(), ()> {
    use crate::tr;
    let first = if let Some(rect) = selection {
        let [l, t, r, b] = rect.bounds();
        format!(
            "{} × {} px     {}",
            r - l,
            b - t,
            tr(
                "Arrows move   ·   Drag to reselect",
                "Стрелки для сдвига   ·   Выделите заново мышью",
            )
        )
    } else {
        tr("Drag to select a region", "Выделите область мышью").to_owned()
    };
    let actions = tr(
        "Enter / Ctrl+C   Copy       Ctrl+S   Save PNG       Esc   Cancel",
        "Enter / Ctrl+C   Копировать       Ctrl+S   Сохранить PNG       Esc   Отмена",
    );
    let lines = [first.as_str(), actions].map(|s| s.encode_utf16().collect::<Vec<_>>());

    // SAFETY: Live common popup DC on this thread. User32 resets its
    // attributes on release. The stock font is borrowed, never deleted.
    // The UTF-16 slices live through these calls, counts are in code units
    // and both lines are bounded by the static strings and 5-digit extents.
    unsafe {
        let font = GetStockObject(DEFAULT_GUI_FONT);
        if font.is_null()
            || SelectObject(dc, font).is_null()
            || SetTextColor(dc, 0xffffff) == CLR_INVALID
            || SetBkColor(dc, 0x242222) == CLR_INVALID
        {
            return Err(());
        }
        let mut extents = [SIZE::default(); 2];
        for (line, size) in lines.iter().zip(&mut extents) {
            if GetTextExtentPoint32W(dc, line.as_ptr(), line.len() as i32, size) == 0 {
                return Err(());
            }
        }
        let width = extents[0].cx.max(extents[1].cx) + 32;
        let height = extents[0].cy.max(extents[1].cy) + 8;
        let (x, y) = desktop.origin();
        for output in desktop.outputs() {
            let [l, t, r, b] = output.bounds;
            let left = l - x + (r - l - width) / 2;
            let mut top = t - y + 6;
            // Keep a small selection under the header visible.
            if let Some(rect) = selection {
                let [a, c, u, v] = rect.bounds().map(|n| n as i32);
                if u > left && a < left + width && c < top + 2 * height && v > top {
                    top = b - y - 6 - 2 * height;
                }
            }
            for (line, size) in lines.iter().zip(extents) {
                let area = RECT {
                    left: left.max(l - x),
                    top,
                    right: (left + width).min(r - x),
                    bottom: top + height,
                };
                if ExtTextOutW(
                    dc,
                    left + (width - size.cx) / 2,
                    top + 4,
                    ETO_OPAQUE | ETO_CLIPPED,
                    &area,
                    line.as_ptr(),
                    line.len() as u32,
                    null(),
                ) == 0
                {
                    return Err(());
                }
                top += height;
            }
        }
    }
    Ok(())
}

struct Frame<'a> {
    w: i32,
    h: i32,
    source: &'a [u8],
    display: Vec<u8>,
    rect: Option<Rect>,
}

fn darken(dst: &mut [u8], src: &[u8]) {
    // Halve each independent channel without shifting bits across lanes.
    for (out, pixel) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0)
    {
        *out = ((u32::from_ne_bytes(*pixel) >> 1) & 0x7f7f_7f7f).to_ne_bytes();
    }
}

impl<'a> Frame<'a> {
    fn new(view: ImageView<'a>) -> Result<Self, ()> {
        let w = view.layout().width();
        let h = view.layout().height();
        // Windows encodes client mouse coordinates as signed 16-bit words.
        // Selection drops the display buffer before allocating a crop.
        if w > 32767 || h > 32767 || view.bytes().len() > MAX_LIVE_BYTES / 2 {
            return Err(());
        }
        view.validate_layout(Layout::packed(w, h).map_err(|_| ())?)
            .map_err(|_| ())?;
        let source = view.bytes();
        let mut display = Vec::new();
        display.try_reserve_exact(source.len()).map_err(|_| ())?;
        display.resize(source.len(), 0);
        darken(&mut display, source);
        Ok(Self {
            w: w as i32,
            h: h as i32,
            source,
            display,
            rect: None,
        })
    }

    fn update(&mut self, next: Rect) {
        // Only selection and nudge produce rectangles. Their endpoints
        // stay within w and h. Every row below is nonempty and packed.
        let offset = |x: u32, y: u32| (y as usize * self.w as usize + x as usize) * 4;
        if let Some(old) = self.rect {
            let [l, t, r, b] = old.bounds();
            for y in t..b {
                let row = offset(l, y)..offset(r, y);
                darken(&mut self.display[row.clone()], &self.source[row]);
            }
        }
        let [l, t, r, b] = next.bounds();
        for y in t..b {
            let start = offset(l, y);
            let end = offset(r, y);
            if y == t || y == b - 1 {
                self.display[start..end].fill(255);
            } else {
                self.display[start..end].copy_from_slice(&self.source[start..end]);
                self.display[start..start + 4].fill(255);
                self.display[end - 4..end].fill(255);
            }
        }

        self.rect = Some(next);
    }
}

fn point(lp: LPARAM, w: i32, h: i32) -> (u32, u32) {
    // User32 has already subtracted the signed physical desktop origin.
    // Motion while captured can leave the client. Clip only UI endpoints.
    let x = i32::from(lp as i16);
    let y = i32::from((lp >> 16) as i16);
    (x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32)
}

fn nudge(rect: Rect, key: usize, w: i32, h: i32) -> Result<Rect, ()> {
    let [l, t, r, b] = rect.bounds();
    let [l, t, r, b] = match key as u16 {
        VK_LEFT if l > 0 => [l - 1, t, r - 1, b],
        VK_RIGHT if r < w as u32 => [l + 1, t, r + 1, b],
        VK_UP if t > 0 => [l, t - 1, r, b - 1],
        VK_DOWN if b < h as u32 => [l, t + 1, r, b + 1],
        _ => return Ok(rect),
    };
    Rect::new(l, t, r, b).map_err(|_| ())
}

fn action(key: usize, ctrl: bool, repeat: bool) -> Option<Action> {
    match (key as u16, ctrl, repeat) {
        (VK_RETURN, false, false) | (VK_C, true, false) => Some(Action::Copy),
        (VK_S, true, false) => Some(Action::Save),
        _ => None,
    }
}

pub(crate) fn select(frozen: &Frozen) -> Result<Option<(Rect, Action)>, ()> {
    let mut frame = Frame::new(frozen.view())?;
    CANCELLED.store(false, Ordering::Relaxed);
    let mut popup = Popup::open(frozen.source())?;
    let hwnd = popup.hwnd;

    // Prepare everything before exposing a brushless popup. Submit immediately
    // after show. No assumption that a visible scanout has occurred yet.
    // SAFETY: HWND belongs to this UI thread. Show uses the normal activation
    // rules and never attaches to another application's input queue.
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
    crate::mark("submit");
    popup.present(&frame)?;
    crate::mark("returned");
    // SAFETY: Try foreground activation once. SetFocus targets only the local
    // popup and only while our process is foreground. Fail closed on denial.
    unsafe {
        if GetForegroundWindow() != hwnd {
            SetForegroundWindow(hwnd);
        }
        if GetForegroundWindow() != hwnd {
            return Err(());
        }
        if GetFocus() != hwnd {
            SetFocus(hwnd);
        }
        if GetFocus() != hwnd {
            return Err(());
        }
    }
    let mut msg = MSG::default();
    let mut anchor = None;
    let outcome = loop {
        // SAFETY: Writable MSG on the sole window thread. Sent callbacks may
        // run here. A cancellation takes precedence over queued completion.
        let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if result == -1 {
            return Err(());
        }
        if result == 0 || CANCELLED.load(Ordering::Relaxed) {
            break None;
        }
        let current = frame.rect;
        let mut next = current;
        if msg.hwnd != hwnd {
            // SAFETY: Other windows on this thread retain their own messages.
            unsafe {
                DispatchMessageW(&msg);
            }
            continue;
        }
        match msg.message {
            WM_LBUTTONDOWN if anchor.is_none() => {
                // SAFETY: Start a drag only on this foreground popup.
                unsafe {
                    if GetForegroundWindow() != hwnd {
                        break None;
                    }
                    SetCapture(hwnd);
                    if GetCapture() != hwnd {
                        return Err(());
                    }
                }
                let p = point(msg.lParam, frame.w, frame.h);
                anchor = Some(p);
                next = Some(Rect::from_drag(p, p).map_err(|_| ())?);
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let Some(start) = anchor else { continue };
                // SAFETY: Check the owner before accepting movement. Release
                // only our own capture on the thread that established it.
                unsafe {
                    if GetCapture() != hwnd {
                        break None;
                    }
                    if msg.message == WM_LBUTTONUP {
                        anchor = None;
                        if ReleaseCapture() == 0 {
                            return Err(());
                        }
                    } else if msg.wParam & 1 == 0 {
                        break None;
                    }
                }
                next = Some(
                    Rect::from_drag(start, point(msg.lParam, frame.w, frame.h)).map_err(|_| ())?,
                );
            }
            LOST => {
                // SAFETY: Owner query on current UI thread after change.
                if anchor.is_some() && unsafe { GetCapture() } != hwnd {
                    break None;
                }
            }
            WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
            WM_KEYDOWN if anchor.is_none() => {
                let Some(rect) = current else { continue };
                // SAFETY: GetKeyState reads the modifier as of this message.
                let ctrl = unsafe {
                    if GetKeyState(VK_SHIFT as i32) < 0 || GetKeyState(VK_MENU as i32) < 0 {
                        continue;
                    }
                    GetKeyState(VK_CONTROL as i32) < 0
                };
                if let Some(action) = action(msg.wParam, ctrl, msg.lParam & (1 << 30) != 0) {
                    // SAFETY: Require a live, focused foreground popup.
                    if unsafe { GetForegroundWindow() != hwnd || GetFocus() != hwnd }
                        || CANCELLED.load(Ordering::Relaxed)
                    {
                        break None;
                    }
                    break Some((rect, action));
                }
                next = Some(nudge(rect, msg.wParam, frame.w, frame.h)?);
            }
            WM_PAINT => {
                // SAFETY: Null output RECT asks only whether repaint is due.
                if unsafe { GetUpdateRect(hwnd, null_mut(), 0) } != 0 {
                    popup.present(&frame)?;
                }
            }
            _ => {
                // SAFETY: Pass the untouched message to its owning procedure.
                unsafe {
                    DispatchMessageW(&msg);
                }
            }
        }
        if current != next {
            frame.update(next.ok_or(())?);
            popup.present(&frame)?;
        }
    };
    popup.close()?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_and_move() {
        assert_eq!(point(-1, 3840, 1080), (0, 0));
        assert_eq!(point((1200 << 16) | 4096, 3840, 1080), (3839, 1079));
        let seam = Rect::from_drag((1925, 20), (1910, 12)).unwrap();
        assert_eq!(
            nudge(seam, VK_LEFT as usize, 3840, 1080).unwrap().bounds(),
            [1909, 12, 1925, 21]
        );
        let edge = Rect::new(3839, 1079, 3840, 1080).unwrap();
        assert_eq!(nudge(edge, VK_RIGHT as usize, 3840, 1080), Ok(edge));
    }

    #[test]
    fn explicit_output_only() {
        for (key, ctrl) in [(VK_C, true), (VK_RETURN, false)] {
            assert!(matches!(
                action(key as usize, ctrl, false),
                Some(Action::Copy)
            ));
            assert!(action(key as usize, ctrl, true).is_none());
        }
        assert!(matches!(
            action(VK_S as usize, true, false),
            Some(Action::Save)
        ));
        for key in [VK_S, VK_C] {
            assert!(action(key as usize, false, false).is_none());
            assert!(action(key as usize, true, true).is_none());
        }
    }

    #[test]
    fn redraw_matches_fresh_composition_and_keeps_source_unchanged() {
        let source = [51, 82, 255, 255].repeat(320 * 80);
        let view = ImageView::new(Layout::packed(320, 80).unwrap(), &source).unwrap();
        let mut dirty = Frame::new(view).unwrap();
        for [l, t, r, b] in [
            [0, 0, 320, 80],
            [2, 50, 3, 51],
            [0, 2, 20, 20],
            [30, 40, 40, 60],
        ] {
            let rect = Rect::new(l, t, r, b).unwrap();
            let mut fresh = Frame::new(view).unwrap();
            fresh.update(rect);
            dirty.update(rect);
            assert_eq!(dirty.display, fresh.display);
        }
        let i = 4 * (45 * 320 + 35);
        assert_eq!(&dirty.display[i..i + 3], &[51, 82, 255]);
        assert_eq!(&dirty.display[..3], &[25, 41, 127]);
        assert_eq!(&source, &[51, 82, 255, 255].repeat(320 * 80));
        let padded = Layout::new(319, 80, 320 * 4).unwrap();
        assert!(Frame::new(ImageView::new(padded, &source).unwrap()).is_err());
    }
}
