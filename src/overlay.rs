//! An opaque, physical-pixel selection surface. The source remains immutable.
//! One worker creates exactly one popup. Callbacks retain no borrowed data.
use crate::{lasso, modes};
use kirizen::locale::key;
use kirizen::{
    config::{Action, Settings},
    image::{ImageView, Layout, MAX_LIVE_BYTES, Rect},
    theme::palette,
    windows::{Desktop, Frozen},
};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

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

struct Popup {
    hwnd: HWND,
    instance: HINSTANCE,
}

impl Popup {
    fn open(d: &Desktop) -> Result<Self, ()> {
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
        let info = packed_info(w, h);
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
            let flush = GdiFlush();
            let released = ReleaseDC(self.hwnd, dc);
            if rows != h || flush == 0 || released != 1 || ValidateRect(self.hwnd, null()) == 0 {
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

impl Drop for Popup {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn packed_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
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
    }
}

// Stay on the current side until moving actually reveals obscured pixels.
// A drag touching both edges must not toggle the strip on every update.
struct Placement {
    current: Rect,
    other: Rect,
}

impl Placement {
    fn avoid(&mut self, selection: Rect) -> Option<Rect> {
        let [l, t, r, b] = selection.bounds();
        let overlaps = |area: Rect| {
            let [a, c, u, v] = area.bounds();
            l < u && a < r && t < v && c < b
        };
        if overlaps(self.current) && !overlaps(self.other) {
            std::mem::swap(&mut self.current, &mut self.other);
            Some(self.other)
        } else {
            None
        }
    }
}

/// Render once offscreen and stamp the opaque strip on every output before
/// the sole visible upload. Repaints reuse those exact bytes. No intermediate
/// desktop-only frame can erase the hints between GDI text operations.
#[derive(Default)]
struct Hints {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    bits: *mut u8,
    width: i32,
    line: i32,
    placements: Vec<Placement>,
    shortcuts: bool,
    last_size: Option<(u32, u32)>,
}

impl Hints {
    fn new(hwnd: HWND, d: &Desktop, settings: &Settings) -> Result<Self, ()> {
        use crate::tr;
        // SAFETY: hwnd belongs to this worker and is alive throughout selection.
        let dpi = unsafe { GetDpiForWindow(hwnd) }.clamp(96, 480) as i32;
        let scale = |v: i32| (v * dpi + 48) / 96;
        let shortcuts = settings.hints;
        let width = scale(if shortcuts { 600 } else { 168 });
        let line = scale(23);
        let height = line * if shortcuts { 3 } else { 1 };
        let cost = width as usize * height as usize * 4;
        if d.layout().byte_len() > (MAX_LIVE_BYTES - cost) / 2 {
            return Err(());
        }
        let mut hints = Self {
            width,
            line,
            shortcuts,
            placements: Vec::new(),
            ..Default::default()
        };
        let (x, y) = d.origin();
        for output in d.outputs() {
            let [l, t, r, b] = output.bounds;
            let w = width.min(r - l) as u32;
            let h = height.min(b - t) as u32;
            let left = (l - x) as u32 + ((r - l) as u32 - w) / 2;
            let margin = (scale(6) as u32).min(((b - t) as u32 - h) / 2);
            let area = |top| Rect::new(left, top, left + w, top + h).map_err(|_| ());
            hints.placements.push(Placement {
                current: area((t - y) as u32 + margin)?,
                other: area((b - y) as u32 - h - margin)?,
            });
        }
        let colors = palette(settings.theme, settings.accent);
        // SAFETY: The private memory DC, bitmap and font belong to this UI
        // thread. Positive, bounded dimensions give exactly cost packed bytes.
        // Initialize even X before selecting. No bits are borrowed while
        // drawing. On every error Drop releases partially created objects.
        unsafe {
            hints.dc = CreateCompatibleDC(null_mut());
            if hints.dc.is_null() {
                return Err(());
            }
            let mut bits = null_mut();
            hints.bitmap = CreateDIBSection(
                hints.dc,
                &packed_info(width, height),
                DIB_RGB_COLORS,
                &mut bits,
                null_mut(),
                0,
            );
            if hints.bitmap.is_null() || bits.is_null() {
                return Err(());
            }
            hints.bits = bits.cast();
            hints.bits.write_bytes(0, cost);
            hints.font = CreateFontW(
                -scale(14),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                w!("Segoe UI"),
            );
            if hints.font.is_null()
                || SelectObject(hints.dc, hints.bitmap).is_null()
                || SelectObject(hints.dc, hints.font).is_null()
                || SetTextColor(hints.dc, colors.text) == CLR_INVALID
                || SetBkColor(hints.dc, colors.surface) == CLR_INVALID
            {
                return Err(());
            }
        }
        if shortcuts {
            let primary = match settings.action {
                Action::Copy => tr(key::COPY_LABEL),
                Action::Save => tr(key::SAVE),
                Action::Both => tr(key::COPY_SAVE),
                Action::Ask => tr(key::CHOOSE_ACTION),
                Action::Edit => tr(key::EDIT_LABEL),
                Action::Ocr => "OCR",
                Action::Sample => tr(("Color", "Цвет")),
                Action::Scroll => tr(("Scroll", "Прокрутка")),
            };
            let commands = tr(key::CTRL_C_COPY_CTRL_S);
            hints.text(1, &format!("Enter  {primary}      {commands}"))?;
            hints.text(
                2,
                &format!("{}    {}", tr(key::MODE_HINT), tr(("F Lasso", "F Лассо"))),
            )?;
            hints.text(0, tr(key::DRAG_TO_SELECT_A_REGION))?;
        }
        // SAFETY: One bounded opaque accent strip. No text data requested.
        // Keep the remaining first row as the dynamic text region.
        let stripe = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 2,
        };
        unsafe {
            if SetBkColor(hints.dc, colors.accent) == CLR_INVALID
                || ExtTextOutW(hints.dc, 0, 0, ETO_OPAQUE, &stripe, null(), 0, null()) == 0
                || SetBkColor(hints.dc, colors.surface) == CLR_INVALID
                || GdiFlush() == 0
            {
                return Err(());
            }
        }
        Ok(hints)
    }

    fn text(&self, line: i32, label: &str) -> Result<(), ()> {
        let chars: Vec<_> = label.encode_utf16().collect();
        let mut size = SIZE::default();
        let area = RECT {
            left: 0,
            top: (line * self.line).max(2),
            right: self.width,
            bottom: (line + 1) * self.line,
        };
        // SAFETY: Valid private DC and font. Bounded static labels and
        // dimensions. UTF-16 data lives for both synchronous calls.
        unsafe {
            if GetTextExtentPoint32W(self.dc, chars.as_ptr(), chars.len() as i32, &mut size) == 0
                || ExtTextOutW(
                    self.dc,
                    (self.width - size.cx) / 2,
                    (area.top + area.bottom - size.cy) / 2,
                    ETO_OPAQUE | ETO_CLIPPED,
                    &area,
                    chars.as_ptr(),
                    chars.len() as u32,
                    null(),
                ) == 0
            {
                return Err(());
            }
        }
        Ok(())
    }

    fn miss(&mut self, frame: &mut Frame<'_>, label: &str) -> Result<(), ()> {
        // A failed mode shortcut must never leave the old region actionable.
        if let Some(rect) = frame.rect.take() {
            frame.restore(rect);
        }
        self.last_size = None;
        if self.shortcuts {
            self.text(0, label)?;
            // SAFETY: Complete private text drawing before composition.
            if unsafe { GdiFlush() } == 0 {
                return Err(());
            }
        } else {
            for panel in &self.placements {
                frame.restore(panel.current);
            }
        }
        Ok(())
    }

    fn avoid(&mut self, frame: &mut Frame<'_>, rect: Rect) {
        for panel in &mut self.placements {
            if let Some(old) = panel.avoid(rect) {
                frame.restore(old);
            }
        }
    }
    fn compose(&mut self, frame: &mut Frame<'_>, next: Option<Rect>, free: bool) -> Result<(), ()> {
        if let Some(rect) = next {
            self.avoid(frame, rect);
            if frame.rect != next {
                frame.update(rect);
            }
            let [l, t, r, b] = rect.bounds();
            let size = (r - l, b - t);
            if self.last_size != Some(size) {
                let suffix = if self.shortcuts && free {
                    crate::tr((
                        "    ·    Lasso · transparent PNG · F Rectangle",
                        "    ·    Лассо · прозрачный PNG · F Прямоугольник",
                    ))
                } else if self.shortcuts {
                    crate::tr(key::ARROWS_MOVE)
                } else {
                    ""
                };
                self.text(0, &format!("{} × {} px{suffix}", size.0, size.1))?;
                // SAFETY: Complete all pending GDI writes before CPU access.
                if unsafe { GdiFlush() } == 0 {
                    return Err(());
                }
                self.last_size = Some(size);
            }
        } else if !self.shortcuts {
            return Ok(());
        }
        let stride = self.width as usize * 4;
        let len = stride * self.line as usize * if self.shortcuts { 3 } else { 1 };
        if self.bits.is_null() {
            return Err(());
        }
        // SAFETY: Fully initialized packed DIB. All writes have flushed.
        // Borrow ends before any further drawing or resource destruction.
        let bytes = unsafe { std::slice::from_raw_parts(self.bits, len) };
        for panel in &self.placements {
            let [l, t, r, b] = panel.current.bounds().map(|n| n as usize);
            let count = (r - l) * 4;
            for (row, y) in (t..b).enumerate() {
                let start = (y * frame.w as usize + l) * 4;
                let from = row * stride + ((self.width as usize - (r - l)) / 2) * 4;
                frame.display[start..start + count].copy_from_slice(&bytes[from..from + count]);
            }
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), ()> {
        self.bits = null_mut();
        // SAFETY: Delete our private DC first to deselect both owned objects.
        // The original stock objects belong to GDI. No borrows survive.
        unsafe {
            if !self.dc.is_null() {
                if DeleteDC(self.dc) == 0 {
                    return Err(());
                }
                self.dc = null_mut();
            }
            for object in [&mut self.font, &mut self.bitmap] {
                if !object.is_null() {
                    if DeleteObject(*object) == 0 {
                        return Err(());
                    }
                    *object = null_mut();
                }
            }
        }
        Ok(())
    }
}

impl Drop for Hints {
    fn drop(&mut self) {
        let _ = self.close();
    }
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
        // Initialize exactly once. Each BGRX byte halves independently, as
        // in darken() when restoring a dirty rectangle.
        display.extend(source.iter().map(|channel| channel >> 1));
        Ok(Self {
            w: w as i32,
            h: h as i32,
            source,
            display,
            rect: None,
        })
    }

    fn restore(&mut self, old: Rect) {
        let [l, t, r, b] = old.bounds();
        for y in t..b {
            let base = y as usize * self.w as usize;
            let row = (base + l as usize) * 4..(base + r as usize) * 4;
            darken(&mut self.display[row.clone()], &self.source[row]);
        }
    }

    fn update(&mut self, next: Rect) {
        // Selection endpoints stay within w and h, including clipped window
        // bounds and topology-checked repeats. Every row is nonempty and packed.
        if let Some(old) = self.rect {
            self.restore(old);
        }
        let offset = |x: u32, y: u32| (y as usize * self.w as usize + x as usize) * 4;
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

    fn remove_lens(&mut self, area: Rect) {
        self.restore(area);
        let Some(rect) = self.rect else { return };
        let [l, t, r, b] = rect.bounds();
        let [x0, y0, x1, y1] = area.bounds();
        for y in t.max(y0)..b.min(y1) {
            for x in l.max(x0)..r.min(x1) {
                let i = (y as usize * self.w as usize + x as usize) * 4;
                if y == t || y + 1 == b || x == l || x + 1 == r {
                    self.display[i..i + 4].fill(255);
                } else {
                    self.display[i..i + 4].copy_from_slice(&self.source[i..i + 4]);
                }
            }
        }
    }

    /// Eleven source pixels per side. Offset or flip inside the active
    /// monitor. A black/white ring identifies the exact center pixel.
    fn lens(&mut self, (x, y): (u32, u32), monitor: Rect) -> Option<Rect> {
        const SIDE: u32 = 121;
        let [l, t, r, b] = monitor.bounds();
        let place = |p: u32, low: u32, high: u32| {
            if p + 24 + SIDE <= high {
                Some(p + 24)
            } else if low + 24 + SIDE <= p {
                Some(p - 24 - SIDE)
            } else {
                None
            }
        };
        let left = place(x, l, r)?;
        let top = place(y, t, b)?;
        for v in 0..SIDE {
            for u in 0..SIDE {
                let out = ((top + v) as usize * self.w as usize + (left + u) as usize) * 4;
                let pixel = &mut self.display[out..out + 4];
                let radius = u.abs_diff(60).max(v.abs_diff(60));
                let sx = x as i32 + (u / 11) as i32 - 5;
                let sy = y as i32 + (v / 11) as i32 - 5;
                if matches!(radius, 5 | 60) {
                    pixel.fill(255);
                } else if matches!(radius, 4 | 59)
                    || !(0..self.w).contains(&sx)
                    || !(0..self.h).contains(&sy)
                {
                    pixel.fill(0);
                } else {
                    let src = (sy as usize * self.w as usize + sx as usize) * 4;
                    pixel.copy_from_slice(&self.source[src..src + 4]);
                }
            }
        }
        Rect::new(left, top, left + SIDE, top + SIDE).ok()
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

fn resize(rect: Rect, key: u16, w: i32, h: i32) -> Result<Rect, ()> {
    let [l, t, mut r, mut b] = rect.bounds();
    match key {
        VK_LEFT if r > l + 1 => r -= 1,
        VK_RIGHT if r < w as u32 => r += 1,
        VK_UP if b > t + 1 => b -= 1,
        VK_DOWN if b < h as u32 => b += 1,
        _ => return Ok(rect),
    }
    Rect::new(l, t, r, b).map_err(|_| ())
}

fn action(key: usize, ctrl: bool, repeat: bool, default: Action) -> Option<Action> {
    match (key as u16, ctrl, repeat) {
        (VK_RETURN, false, false) => Some(default),
        (VK_C, true, false) => Some(Action::Copy),
        (VK_S, true, false) => Some(Action::Save),
        (VK_E, true, false) => Some(Action::Edit),
        (VK_O, false, false) => Some(Action::Ocr),
        (VK_S, false, false) => Some(Action::Scroll),
        _ => None,
    }
}

type Selection = (Rect, Action, Option<lasso::Mask>);

pub(crate) fn select(frozen: &Frozen, settings: &Settings) -> Result<Option<Selection>, ()> {
    let mut frame = Frame::new(frozen.view())?;
    crate::mark("frame");
    CANCELLED.store(false, Ordering::Relaxed);
    let mut popup = Popup::open(frozen.source())?;
    let hwnd = popup.hwnd;
    crate::mark("window");
    let mut hints = Hints::new(hwnd, frozen.source(), settings)?;
    crate::mark("hints");
    hints.compose(&mut frame, None, false)?;
    crate::mark("composed");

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
    let desktop = frozen.source();
    let mut zoom = None;
    let mut lens = None;
    let mut path: Option<lasso::Path> = None;
    let mut mask: Option<lasso::Mask> = None;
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
        let mut next_zoom = zoom;
        let mut miss = None;
        let mut redraw = false;
        if msg.hwnd != hwnd {
            // SAFETY: Other windows on this thread retain their own messages.
            unsafe {
                DispatchMessageW(&msg);
            }
            continue;
        }
        if zoom.is_some() && matches!(msg.message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP) {
            next_zoom = Some(point(msg.lParam, frame.w, frame.h));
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
                if let Some(trace) = path.as_mut() {
                    if let Some(old) = frame.rect.take() {
                        frame.restore(old);
                    }
                    mask = None;
                    hints.last_size = None;
                    trace.push(p, &mut frame.display, frame.w as u32)?;
                    next = None;
                    redraw = true;
                } else {
                    next = Some(Rect::from_drag(p, p).map_err(|_| ())?);
                }
            }
            WM_MOUSEMOVE if anchor.is_none() => {}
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
                let p = point(msg.lParam, frame.w, frame.h);
                if let Some(trace) = path.as_mut() {
                    trace.push(p, &mut frame.display, frame.w as u32)?;
                    if anchor.is_none() {
                        mask = trace.finish().ok();
                        if let Some(old) = trace.clear() {
                            frame.restore(old);
                        }
                        if let Some(m) = mask.as_ref() {
                            next = Some(m.rect);
                            frame.rect = next;
                            hints.avoid(&mut frame, m.rect);
                            m.preview(frame.source, &mut frame.display, frame.w as usize * 4);
                        } else {
                            miss = Some(crate::tr((
                                "No usable area. Draw a simpler loop.",
                                "Нет области. Нарисуйте контур попроще.",
                            )));
                        }
                    }
                    redraw = true;
                } else {
                    next = Some(Rect::from_drag(start, p).map_err(|_| ())?);
                }
            }
            LOST => {
                // SAFETY: Owner query on current UI thread after change.
                if anchor.is_some() && unsafe { GetCapture() } != hwnd {
                    break None;
                }
            }
            WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
            WM_KEYDOWN if anchor.is_none() => {
                // SAFETY: GetKeyState reads the modifier as of this message.
                let (ctrl, shift) = unsafe {
                    if GetKeyState(VK_MENU as i32) < 0 {
                        continue;
                    }
                    (
                        GetKeyState(VK_CONTROL as i32) < 0,
                        GetKeyState(VK_SHIFT as i32) < 0,
                    )
                };
                let keycode = msg.wParam as u16;
                let repeat = msg.lParam & (1 << 30) != 0;
                if !ctrl && !shift && !repeat && keycode == VK_P && path.is_none() {
                    let p = modes::cursor(desktop).ok_or(())?;
                    break Some((Rect::from_drag(p, p).map_err(|_| ())?, Action::Sample, None));
                }
                if !ctrl && !shift && !repeat && keycode == VK_F {
                    next = None;
                    next_zoom = None;
                    mask = None;
                    if path.take().is_none() {
                        let rows = if hints.shortcuts { 3 } else { 1 };
                        let hint_cost = (hints.width * hints.line * rows * 4) as usize;
                        if frame.source.len() * 2 + hint_cost + lasso::SCRATCH > MAX_LIVE_BYTES {
                            return Err(());
                        }
                        path = Some(lasso::Path::default());
                        miss = Some(crate::tr((
                            "Draw a loop · transparent PNG · F Rectangle",
                            "Обведите область · прозрачный PNG · F Прямоугольник",
                        )));
                    } else {
                        miss = Some(crate::tr(key::DRAG_TO_SELECT_A_REGION));
                    }
                } else if shift && !ctrl && path.is_none() {
                    if let Some(rect) = current {
                        next = Some(resize(rect, keycode, frame.w, frame.h)?);
                    }
                } else if !ctrl
                    && !shift
                    && !repeat
                    && matches!(keycode, VK_M | VK_A | VK_W | VK_R | VK_Z)
                {
                    if path.is_some() {
                        if keycode == VK_Z {
                            continue;
                        }
                        path = None;
                        mask = None;
                        if let Some(old) = frame.rect.take() {
                            frame.restore(old);
                        }
                        hints.last_size = None;
                        redraw = true;
                    }
                    match keycode {
                        VK_M => {
                            next = modes::cursor(desktop).and_then(|p| modes::monitor(desktop, p))
                        }
                        VK_A => {
                            next = Some(
                                Rect::new(0, 0, frame.w as u32, frame.h as u32).map_err(|_| ())?,
                            )
                        }
                        VK_W => next = modes::window(desktop, hwnd),
                        VK_R => {
                            next = crate::previous::read(desktop).filter(|r| {
                                let [_, _, right, bottom] = r.bounds();
                                right <= frame.w as u32 && bottom <= frame.h as u32
                            })
                        }
                        VK_Z => {
                            next_zoom = if zoom.is_some() {
                                None
                            } else {
                                modes::cursor(desktop)
                            }
                        }
                        _ => {}
                    }
                    if next.is_none() && keycode != VK_Z {
                        miss = Some(crate::tr(match keycode {
                            VK_R => key::NO_PREVIOUS,
                            VK_W => key::NO_WINDOW,
                            _ => key::DRAG_TO_SELECT_A_REGION,
                        }));
                    }
                } else if !shift
                    && let Some(rect) = current
                    && let Some(action) = action(msg.wParam, ctrl, repeat, settings.action)
                {
                    // SAFETY: Require a live, focused foreground popup.
                    if unsafe { GetForegroundWindow() != hwnd || GetFocus() != hwnd }
                        || CANCELLED.load(Ordering::Relaxed)
                    {
                        break None;
                    }
                    // A lasso can only publish a complete polygon. Never
                    // substitute a rectangular crop after a failed trace.
                    if path.is_some() != mask.is_some() {
                        return Err(());
                    }
                    break Some((rect, action, mask));
                } else if !ctrl
                    && path.is_none()
                    && let Some(rect) = current
                {
                    next = Some(nudge(rect, msg.wParam, frame.w, frame.h)?);
                }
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
        if redraw || current != next || zoom != next_zoom || miss.is_some() {
            if let Some(area) = lens.take() {
                frame.remove_lens(area);
            }
            if let Some(label) = miss {
                hints.miss(&mut frame, label)?;
            }
            hints.compose(&mut frame, next, path.is_some())?;
            zoom = next_zoom;
            if let Some(p) = zoom
                && let Some(output) = modes::monitor(desktop, p)
            {
                lens = frame.lens(p, output);
            }
            popup.present(&frame)?;
        }
    };
    popup.close()?;
    hints.close()?;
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
        for key in [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT] {
            assert_eq!(resize(edge, key, 3840, 1080), Ok(edge));
        }
        assert_eq!(
            resize(seam, VK_LEFT, 3840, 1080).unwrap().bounds(),
            [1910, 12, 1925, 21]
        );
    }

    #[test]
    fn explicit_output_only() {
        for default in [
            Action::Copy,
            Action::Save,
            Action::Both,
            Action::Ask,
            Action::Edit,
        ] {
            let press = |key: u16, ctrl, repeat| action(key as usize, ctrl, repeat, default);
            assert_eq!(press(VK_RETURN, false, false), Some(default));
            assert_eq!(press(VK_C, true, false), Some(Action::Copy));
            assert_eq!(press(VK_S, true, false), Some(Action::Save));
            assert_eq!(press(VK_E, true, false), Some(Action::Edit));
            assert_eq!(press(VK_RETURN, true, false), None);
            assert_eq!(press(VK_RETURN, false, true), None);
            assert_eq!(press(VK_S, false, false), Some(Action::Scroll));
            assert_eq!(press(VK_O, false, false), Some(Action::Ocr));
            for key in [VK_C, VK_E] {
                assert!(press(key, false, false).is_none());
                assert!(press(key, true, true).is_none());
            }
        }
    }

    #[test]
    fn magnifier_samples_undimmed_pixels_and_restores_selection() {
        let mut source = [51, 82, 255, 255].repeat(640 * 320);
        source[0..4].copy_from_slice(&[121, 54, 9, 0]);
        let view = ImageView::new(Layout::packed(640, 320).unwrap(), &source).unwrap();
        let mut frame = Frame::new(view).unwrap();
        frame.update(Rect::new(48, 48, 96, 96).unwrap());
        let before = frame.display.clone();
        let screen = Rect::new(0, 0, 640, 320).unwrap();
        let area = frame.lens((0, 0), screen).unwrap();
        let [l, t, _, _] = area.bounds();
        let i = (((t + 60) * 640 + l + 60) * 4) as usize;
        assert_eq!(&frame.display[i..i + 4], &source[..4]);
        frame.remove_lens(area);
        assert_eq!(frame.display, before);
        let other = frame.lens((639, 319), screen).unwrap();
        assert_eq!(other.bounds(), [494, 174, 615, 295]);
        frame.remove_lens(other);
        assert_eq!(frame.display, before);
    }

    #[test]
    fn strip_moves_only_to_an_unobstructed_edge() {
        let top = Rect::new(25, 5, 75, 15).unwrap();
        let bottom = Rect::new(25, 85, 75, 95).unwrap();
        let mut panel = Placement {
            current: top,
            other: bottom,
        };
        assert_eq!(panel.avoid(Rect::new(0, 0, 25, 100).unwrap()), None);
        assert_eq!(panel.avoid(top), Some(top));
        assert_eq!(panel.current, bottom);
        assert_eq!(panel.avoid(Rect::new(40, 20, 90, 50).unwrap()), None);
        assert_eq!(panel.avoid(Rect::new(0, 0, 100, 100).unwrap()), None);
        assert_eq!(panel.current, bottom);
        assert_eq!(panel.avoid(bottom), Some(bottom));
        assert_eq!(panel.current, top);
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
