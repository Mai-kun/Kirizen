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
#[cfg(feature = "timing")]
use windows_sys::Win32::UI::Input::Ime::{
    HIMC, ImmAssociateContext, ImmGetContext, ImmReleaseContext,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};
mod controls;
mod panel;
use controls::{Controls, Drag, Pixel};
pub(crate) use panel::RecordingOptions;
use panel::{Button, Toolbar};

const CLASS: PCWSTR = w!("KirizenOverlay");
const CANCEL: u32 = WM_APP;
const LOST: u32 = WM_APP + 1;
static CANCELLED: AtomicBool = AtomicBool::new(false);

// Windows can dispatch focus and display changes synchronously, including
// during GetMessage. Wake the loop and invalidate pending confirmations.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    #[cfg(feature = "timing")]
    let _callback = crate::timing::show::enter(msg);
    // SAFETY: Stateless HWND callback on the window thread. No allocation,
    // indexing, user pointers or unwind. Forward only original parameters.
    unsafe {
        match msg {
            // The outer loop validates the region only after presenting the frame.
            WM_PAINT => 0,
            WM_ERASEBKGND => 1,
            // DefWindowProc would restore the class cursor before the next
            // queued mouse message. Only the gesture owner sets it instead.
            WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => 1,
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
    #[cfg(feature = "timing")]
    initial: std::cell::Cell<bool>,
    #[cfg(feature = "timing")]
    previous_context: HIMC,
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
            if instance.is_null() {
                return Err(());
            }
            let class = WNDCLASSW {
                hInstance: instance,
                hCursor: null_mut(),
                lpszClassName: CLASS,
                lpfnWndProc: Some(procedure),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(());
            }
            #[cfg(feature = "timing")]
            crate::mark("registered");
            let popup = Popup {
                instance,
                #[cfg(feature = "timing")]
                initial: std::cell::Cell::new(true),
                #[cfg(feature = "timing")]
                previous_context: null_mut(),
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
            #[cfg(feature = "timing")]
            crate::mark("created_window");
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
        #[cfg(feature = "timing")]
        let initial = self.initial.replace(false);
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
            #[cfg(feature = "timing")]
            if initial {
                crate::mark("paint_dc");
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
            #[cfg(feature = "timing")]
            if initial {
                crate::mark("paint_uploaded");
            }
            let flush = GdiFlush();
            #[cfg(feature = "timing")]
            if initial {
                crate::mark("paint_flushed");
            }
            let released = ReleaseDC(self.hwnd, dc);
            if rows != h || flush == 0 || released != 1 || ValidateRect(self.hwnd, null()) == 0 {
                return Err(());
            }
        }
        Ok(())
    }

    #[cfg(feature = "timing")]
    fn detach_context(&mut self) {
        crate::mark("context_request");
        // SAFETY: Only our hidden, non-text popup on its creating thread.
        // The previous context belongs to IMM and outlives this popup. No
        // other window or thread has its input association changed.
        self.previous_context = unsafe { ImmAssociateContext(self.hwnd, null_mut()) };
        crate::mark(if self.previous_context.is_null() {
            "no_context_missing"
        } else {
            "no_context"
        });
    }

    #[cfg(feature = "timing")]
    fn restore_context(&mut self) {
        let previous = std::mem::replace(&mut self.previous_context, null_mut());
        if previous.is_null() {
            return;
        }
        crate::mark("restore_context_request");
        // SAFETY: Restore the same IMM-owned context to its original live
        // window on this thread. Release every non-null verification loan
        // on this HWND, including a mismatch. Never destroy the context.
        let restored = unsafe {
            ImmAssociateContext(self.hwnd, previous);
            let current = ImmGetContext(self.hwnd);
            !current.is_null() && ImmReleaseContext(self.hwnd, current) != 0 && current == previous
        };
        crate::mark(if restored {
            "restored_context"
        } else {
            "restore_context_failed"
        });
    }

    fn close(&mut self) -> Result<(), ()> {
        // SAFETY: Sole owner on the creating thread. Release only this
        // popup's capture. Unregister even if creation failed.
        unsafe {
            if !self.hwnd.is_null() {
                let release_failed = GetCapture() == self.hwnd && ReleaseCapture() == 0;
                #[cfg(feature = "timing")]
                self.restore_context();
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

fn output_button(choice: Action) -> Button {
    match choice {
        Action::Copy => Button::Copy,
        Action::Edit => Button::Edit,
        Action::Save => Button::Save,
        Action::Ocr => Button::Ocr,
        Action::Scroll => Button::Scroll,
        Action::Sample => Button::Sample,
        Action::Both | Action::Ask => Button::More,
    }
}

fn guidance(c: &Controls, selected: bool, drawing: bool) -> Option<&'static str> {
    if c.hidden || c.menu || drawing || c.focus.is_some() || c.hover.is_some() {
        return None;
    }
    if c.ready {
        return Some(crate::tr(if c.mode == Button::Region {
            (
                "Redraw or use arrows · Shift to resize",
                "Стрелки — сдвиг · Shift — размер",
            )
        } else {
            ("Click a monitor to change it", "Щёлкните нужный монитор")
        }));
    }
    Some(crate::tr(if selected {
        ("Enter to finish", "Enter — завершить")
    } else if c.mode == Button::Lasso && matches!(c.output, Action::Copy | Action::Both) {
        (
            "Transparent PNG · White background in bitmap apps",
            "Прозрачный PNG · Белый фон в приложениях без PNG",
        )
    } else if c.adjust {
        (
            "Adjust before finishing · Space",
            "Уточнить выделение · Пробел",
        )
    } else {
        match c.output {
            Action::Ask => key::CHOOSE_ACTION,
            Action::Both => key::COPY_SAVE,
            Action::Sample => (
                "Click a pixel to pick its color",
                "Щёлкните пиксель, чтобы узнать цвет",
            ),
            Action::Scroll => ("Select a scrolling area", "Выделите область прокрутки"),
            Action::Ocr => (
                "Select text to recognize",
                "Выделите текст для распознавания",
            ),
            _ => return None,
        }
    }))
}

fn target(mode: Button, d: &Desktop, hwnd: HWND, p: Pixel) -> Option<Rect> {
    match mode {
        Button::Monitor => modes::monitor(d, p),
        Button::Window => modes::window_at(d, hwnd, p),
        Button::All => Rect::new(0, 0, d.layout().width(), d.layout().height()).ok(),
        _ => None,
    }
}

fn cursor(ui: bool) {
    // SAFETY: LoadCursorW with a null instance borrows a shared system cursor.
    unsafe {
        SetCursor(LoadCursorW(
            null_mut(),
            if ui { IDC_ARROW } else { IDC_CROSS },
        ));
    }
}

fn monitor_dpi(d: &Desktop, monitor: Rect, hwnd: HWND) -> u32 {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (x, y) = d.origin();
    let [l, t, _, _] = monitor.bounds();
    let mut dpi = 0;
    let mut vertical = 0;
    // SAFETY: Coordinates come from the physical desktop snapshot. The PMv2
    // thread borrows the monitor handle and supplies two writable outputs.
    // The full virtual popup's DPI may belong to a different display.
    unsafe {
        let handle = MonitorFromPoint(
            POINT {
                x: x + l as i32,
                y: y + t as i32,
            },
            MONITOR_DEFAULTTONULL,
        );
        if handle.is_null()
            || GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) < 0
        {
            dpi = GetDpiForWindow(hwnd);
        }
    }
    dpi.clamp(96, 480)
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
        #[cfg(feature = "timing")]
        crate::mark("frame_reserved");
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

    fn select(&mut self, next: Option<Rect>) {
        if let Some(rect) = next {
            self.update(rect);
        } else if let Some(old) = self.rect.take() {
            self.restore(old);
        }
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

        (VK_E, true, false) => Some(Action::Edit),
        (VK_O, false, false) => Some(Action::Ocr),
        (VK_S, false, false) => Some(Action::Scroll),
        _ => None,
    }
}

type Selection = (Rect, Action, Option<lasso::Mask>);

pub(crate) enum Outcome {
    Capture(Selection, &'static str),
    Settings,
    Recorder {
        options: RecordingOptions,
        area: Option<Rect>,
        start: bool,
    },
}

pub(crate) fn completion(primary: Action, automatic: bool) -> Action {
    if primary == Action::Copy && automatic {
        Action::Both
    } else {
        primary
    }
}

enum FramePlan<'a> {
    #[cfg(any(test, feature = "timing"))]
    Local(ImageView<'a>),
    Pending(std::sync::mpsc::Receiver<Frame<'a>>),
}

impl<'a> FramePlan<'a> {
    // The popup and toolbar are always created, used and dropped by the
    // selecting thread. Neither arm exposes a window until both are ready.
    fn prepare<T>(self, hidden: impl FnOnce() -> Result<T, ()>) -> Result<(Frame<'a>, T), ()> {
        match self {
            #[cfg(any(test, feature = "timing"))]
            Self::Local(view) => {
                let frame = Frame::new(view)?;
                crate::mark("frame");
                Ok((frame, hidden()?))
            }
            Self::Pending(receiver) => {
                let surface = hidden()?;
                let frame = receiver.recv().map_err(|_| ())?;
                crate::mark("frame_received");
                Ok((frame, surface))
            }
        }
    }
}

pub(crate) fn select(frozen: &Frozen, settings: &Settings) -> Result<Option<Outcome>, ()> {
    // Frozen and its detached bitmap stay on the acquiring thread. Only
    // initialized, immutable pixels and plain data are borrowed until join.
    let view = frozen.view();
    let desktop = frozen.source();
    view.validate_layout(desktop.layout()).map_err(|_| ())?;
    #[cfg(feature = "timing")]
    if std::env::var_os("KIRIZEN_TIMING_SELECTION_THREAD").as_deref()
        != Some(std::ffi::OsStr::new("1"))
    {
        return select_view(FramePlan::Local(view), desktop, settings);
    }

    std::thread::scope(|scope| {
        // Fill the dimmed buffer on the acquiring thread while the existing
        // selection thread prepares its hidden popup. No additional worker.
        let parallel = || {
            crate::mark("overlap_begin");
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            (Some(tx), FramePlan::Pending(rx))
        };
        #[cfg(not(feature = "timing"))]
        let (sender, plan) = parallel();
        #[cfg(feature = "timing")]
        let (sender, plan) = if std::env::var_os("KIRIZEN_TIMING_OVERLAP").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            parallel()
        } else {
            (None, FramePlan::Local(view))
        };
        let selection = std::thread::Builder::new()
            .spawn_scoped(scope, move || {
                let result = select_on_thread(plan, desktop, settings);
                #[cfg(feature = "timing")]
                let result = (result, crate::timing::SelectionTrace::take());
                result
            })
            .map_err(|_| ())?;
        if let Some(tx) = sender {
            // Transfer only a Vec and the immutable borrow. The one slot
            // cannot fill before this sole send. A preparation failure drops
            // the sender before join and a popup failure drops the receiver.
            crate::mark("frame_begin");
            if let Ok(frame) = Frame::new(view) {
                crate::mark("frame");
                let _ = tx.send(frame);
            }
        }
        let result = selection.join().map_err(|_| ())?;
        #[cfg(feature = "timing")]
        let result = {
            result.1.merge();
            crate::mark("selection_joined");
            result.0
        };
        result
    })
}

fn select_on_thread(
    plan: FramePlan<'_>,
    desktop: &Desktop,
    settings: &Settings,
) -> Result<Option<Outcome>, ()> {
    use windows_sys::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            Input::Ime::ImmDisableIME,
        },
    };

    crate::mark("selection_thread");
    // SAFETY: This fresh thread owns only the non-text selection popup and
    // exits immediately after its teardown. Set PMv2 before any window or
    // coordinate access. Never pass a process-wide sentinel to IMM. Editor
    // and dialog input stays on the caller, including after cancellation.
    let disabled = unsafe {
        if SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_null() {
            return Err(());
        }
        let id = GetCurrentThreadId();
        id != 0 && id != u32::MAX && ImmDisableIME(id) != 0
    };
    // Failure retains normal Windows activation, including all focus checks.
    crate::mark(if disabled {
        "selection_ime_off"
    } else {
        "selection_ime_failed"
    });
    select_view(plan, desktop, settings)
}

fn select_view(
    plan: FramePlan<'_>,
    desktop: &Desktop,
    settings: &Settings,
) -> Result<Option<Outcome>, ()> {
    let mut controls = Controls::configured(settings);
    let (mut frame, (mut popup, mut bar, pointer)) = plan.prepare(|| {
        CANCELLED.store(false, Ordering::Relaxed);
        let popup = Popup::open(desktop)?;
        crate::mark("window");
        let p = modes::cursor(desktop).unwrap_or_else(|| {
            let (x, y) = desktop.origin();
            (x.unsigned_abs(), y.unsigned_abs())
        });
        let monitor = modes::monitor(desktop, p).ok_or(())?;
        let dpi = monitor_dpi(desktop, monitor, popup.hwnd);
        let bar = Toolbar::new(monitor, dpi, palette(settings.theme, settings.accent))?;
        if desktop.layout().byte_len() * 2 + bar.scratch_bytes() + lasso::SCRATCH > MAX_LIVE_BYTES {
            return Err(());
        }
        crate::mark("hints");
        Ok((popup, bar, p))
    })?;
    let hwnd = popup.hwnd;
    controls.hover = bar.hit(pointer, false);
    bar.draw(&mut frame, controls.state(settings.hints))?;
    if let Some(label) = guidance(&controls, false, false) {
        bar.message(&mut frame, label)?;
    }
    #[cfg(feature = "timing")]
    if std::env::var_os("KIRIZEN_TIMING_NO_CONTEXT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        popup.detach_context();
    }
    // Timing builds can separate activation from the first upload. Count
    // any wait that moves into SetForegroundWindow against readiness too.
    #[cfg(feature = "timing")]
    let show = if std::env::var_os("KIRIZEN_TIMING_SPLIT_SHOW").as_deref()
        == Some(std::ffi::OsStr::new("1"))
    {
        crate::mark("split_show");
        SW_SHOWNOACTIVATE
    } else {
        SW_SHOW
    };
    #[cfg(not(feature = "timing"))]
    let show = SW_SHOW;
    // The hidden popup may have received a synchronous focus, display or
    // close notification during setup. Do not expose a canceled selection.
    if CANCELLED.load(Ordering::Relaxed) {
        popup.close()?;
        return Ok(None);
    }
    #[cfg(feature = "timing")]
    crate::timing::show::ACTIVE.set(true);
    crate::mark("composed");

    // Prepare everything before exposing a brushless popup. Submit immediately
    // after show. No assumption that a visible scanout has occurred yet.
    // SAFETY: HWND belongs to this UI thread. Show uses the normal activation
    // rules and never attaches to another application's input queue.
    unsafe {
        ShowWindow(hwnd, show);
    }
    crate::mark("submit");
    #[cfg(feature = "timing")]
    crate::timing::show::ACTIVE.set(false);
    // ShowWindow can dispatch the same callbacks before returning. Leave
    // without uploading the captured pixels or requesting foreground focus.
    if CANCELLED.load(Ordering::Relaxed) {
        popup.close()?;
        return Ok(None);
    }
    popup.present(&frame)?;
    crate::mark("returned");
    // SAFETY: Try foreground activation once. SetFocus targets only the local
    // popup and only while our process is foreground. Fail closed on denial.
    unsafe {
        if GetForegroundWindow() != hwnd {
            #[cfg(feature = "timing")]
            crate::mark("foreground_request");
            SetForegroundWindow(hwnd);
            #[cfg(feature = "timing")]
            crate::mark("foreground_returned");
        }
        if GetForegroundWindow() != hwnd {
            return Err(());
        }
        #[cfg(feature = "timing")]
        crate::mark("foreground");
        if GetFocus() != hwnd {
            #[cfg(feature = "timing")]
            crate::mark("focus_request");
            SetFocus(hwnd);
        }
        if GetFocus() != hwnd {
            return Err(());
        }
    }
    cursor(bar.covers(pointer));
    Surface {
        frame,
        popup,
        bar,
        controls,
        pointer,
    }
    .interact(desktop, settings, |h| {
        // SAFETY: compare the owning thread's popup to both input owners.
        unsafe { GetForegroundWindow() == h && GetFocus() == h }
    })
}

struct Surface<'a> {
    frame: Frame<'a>,
    popup: Popup,
    bar: Toolbar,
    controls: Controls,
    pointer: Pixel,
}

impl Surface<'_> {
    fn interact(
        self,
        desktop: &Desktop,
        settings: &Settings,
        focused: impl Fn(HWND) -> bool,
    ) -> Result<Option<Outcome>, ()> {
        let Self {
            mut frame,
            mut popup,
            mut bar,
            mut controls,
            mut pointer,
        } = self;
        let hwnd = popup.hwnd;
        let mut msg = MSG::default();
        let mut lens = None;
        let mut path = lasso::Path::default();
        let mut mask: Option<lasso::Mask> = None;
        let mut selected = false;
        let mut primary = controls.output;
        let mut transition = panel::Transition::default();
        let motion = kirizen::theme::motion(settings.animations);
        #[cfg(feature = "timing")]
        if !CANCELLED.load(Ordering::Relaxed) {
            crate::mark("input_ready");
        }

        let outcome = loop {
            // SAFETY: MSG belongs to this thread. Urgent synchronous cancellation
            // always wins over a posted input event, including a queued release.
            let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
            if result == -1 {
                return Err(());
            }
            if result == 0 || CANCELLED.load(Ordering::Relaxed) {
                break None;
            }
            if msg.hwnd != hwnd {
                // SAFETY: Retain the original recipient and parameters.
                unsafe {
                    DispatchMessageW(&msg);
                }
                continue;
            }
            #[cfg(test)]
            if msg.message == WM_APP + 10 {
                // SAFETY: this test-owned popup has the only capture on its
                // private UI thread. Exercise synchronous cursor negotiation
                // mid-gesture as well as after each posted pointer message.
                unsafe {
                    let expected = LoadCursorW(
                        null_mut(),
                        if msg.wParam == 1 {
                            IDC_ARROW
                        } else {
                            IDC_CROSS
                        },
                    );
                    assert_eq!(GetCursor(), expected);
                    SendMessageW(hwnd, WM_SETCURSOR, hwnd as usize, HTCLIENT as isize);
                    assert_eq!(GetCursor(), expected);
                }
                continue;
            }
            if msg.message == WM_TIMER {
                transition.tick(hwnd, &mut frame)?;
                continue;
            }
            let old = controls.state(settings.hints);
            let mut next = frame.rect;
            let masked = mask.is_some();
            let mut activate = None;
            let mut confirm = None;
            let mut status = None;
            let mut keyboard = false;
            match msg.message {
                // Never let an unmatched down complete an earlier gesture.
                WM_LBUTTONDOWN if controls.drag.is_some() => break None,
                WM_LBUTTONDOWN => {
                    // SAFETY: Only our focused popup may initiate a gesture.
                    unsafe {
                        if !focused(hwnd) {
                            break None;
                        }
                        SetCapture(hwnd);
                        if GetCapture() != hwnd {
                            return Err(());
                        }
                    }
                    pointer = point(msg.lParam, frame.w, frame.h);
                    let inside = bar.covers(pointer);
                    let hit = inside.then(|| bar.hit(pointer, controls.menu)).flatten();
                    controls.begin(pointer, inside, hit);
                    cursor(matches!(controls.drag, Some(Drag::Control(_))));
                    if matches!(controls.drag, Some(Drag::Scene(_))) {
                        controls.ready = false;
                        selected = false;
                        mask = None;
                        next = None;
                        if controls.output == Action::Sample {
                            // Only the subsequent release can accept this pixel.
                        } else if controls.mode == Button::Lasso {
                            bar.clear(&mut frame);
                            frame.select(None);
                            path.push(pointer, &mut frame.display, frame.w as u32)?;
                        } else if controls.mode == Button::Region {
                            next = Some(Rect::from_drag(pointer, pointer).map_err(|_| ())?);
                        } else {
                            next = target(controls.mode, desktop, hwnd, pointer);
                        }
                    }
                }
                WM_MOUSEMOVE if controls.drag.is_none() => {
                    let p = point(msg.lParam, frame.w, frame.h);
                    let over =
                        !controls.hidden && (bar.contains(p, controls.menu) || bar.covers(p));
                    let hover = if over {
                        bar.hit(p, controls.menu)
                    } else {
                        None
                    };
                    cursor(over || controls.menu);
                    if !over
                        && !controls.menu
                        && !selected
                        && matches!(
                            controls.mode,
                            Button::Window | Button::Monitor | Button::All
                        )
                    {
                        next = target(controls.mode, desktop, hwnd, p);
                    }
                    let changed = controls.hover != hover
                        || next != frame.rect
                        || controls.zoom && pointer != p;
                    pointer = p;
                    if !changed {
                        continue;
                    }
                    controls.hover = hover;
                    controls.focus = None;
                }
                WM_MOUSEMOVE | WM_LBUTTONUP => {
                    let Some(drag) = controls.drag else { continue };
                    let released = msg.message == WM_LBUTTONUP;
                    // SAFETY: Never complete a gesture after another window took
                    // capture. Release only this thread's own capture.
                    unsafe {
                        if GetCapture() != hwnd {
                            break None;
                        }
                        if released {
                            controls.drag = None;
                            if ReleaseCapture() == 0 {
                                return Err(());
                            }
                        } else if msg.wParam & 1 == 0 {
                            // A move without MK_LBUTTON is not a release, nor
                            // evidence of lost capture. Ignore this coordinate
                            // and wait for the explicit up or capture change.
                            continue;
                        }
                    }
                    pointer = point(msg.lParam, frame.w, frame.h);
                    match drag {
                        Drag::Control(start) => {
                            let hit = bar.hit(pointer, controls.menu);
                            cursor(!released || bar.covers(pointer) || controls.menu);
                            if released {
                                activate = controls.release_control(start, hit);
                            } else {
                                if controls.hover == hit {
                                    continue;
                                }
                                controls.hover = hit;
                            }
                        }
                        Drag::Scene(start) => {
                            if controls.output == Action::Sample {
                                if released && modes::monitor(desktop, pointer).is_some() {
                                    next = Some(Rect::from_drag(pointer, pointer).map_err(|_| ())?);
                                    confirm = Some(Action::Sample);
                                }
                            } else if controls.mode == Button::Lasso {
                                bar.clear(&mut frame);
                                path.push(pointer, &mut frame.display, frame.w as u32)?;
                                if released {
                                    mask = path.finish().ok();
                                    if let Some(old) = path.clear() {
                                        frame.restore(old);
                                    }
                                    next = mask.as_ref().map(|m| m.rect);
                                    if next.is_none() {
                                        status = Some(crate::tr((
                                            "Draw a closed loop with some area.",
                                            "Обведите область по контуру.",
                                        )));
                                    }
                                }
                            } else if controls.mode == Button::Region {
                                next = if released && !controls::valid_drag(start, pointer) {
                                    None
                                } else {
                                    Some(Rect::from_drag(start, pointer).map_err(|_| ())?)
                                };
                            } else {
                                next = target(controls.mode, desktop, hwnd, pointer);
                                if released && next.is_none() && controls.mode == Button::Window {
                                    status = Some(crate::tr(key::NO_WINDOW));
                                }
                            }
                            if released && next.is_some() {
                                selected = true;
                                if controls.recording {
                                    controls.ready = true;
                                    controls.hidden = false;
                                } else if !controls.adjust {
                                    confirm = Some(controls.output);
                                }
                            }
                        }
                    }
                }
                LOST => {
                    // SAFETY: Query only the UI thread's mouse capture.
                    if controls.drag.is_some() && unsafe { GetCapture() } != hwnd {
                        break None;
                    }
                    continue;
                }
                WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
                WM_KEYDOWN if controls.drag.is_none() => {
                    keyboard = true;
                    // SAFETY: Inspect modifiers as of this message on our thread.
                    let (ctrl, shift) = unsafe {
                        if GetKeyState(VK_MENU as i32) < 0 {
                            continue;
                        }
                        (
                            GetKeyState(VK_CONTROL as i32) < 0,
                            GetKeyState(VK_SHIFT as i32) < 0,
                        )
                    };
                    let k = msg.wParam as u16;
                    let repeat = msg.lParam & (1 << 30) != 0;
                    if !ctrl
                        && (k == VK_TAB
                            || controls.focus.is_some()
                                && matches!(k, VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN))
                    {
                        controls.step(shift || matches!(k, VK_UP | VK_LEFT));
                    } else if !ctrl
                        && !shift
                        && !repeat
                        && matches!(k, VK_SPACE | VK_RETURN)
                        && controls.focus.is_some()
                    {
                        activate = controls.focus;
                    } else if !ctrl && !shift && !repeat && k == VK_H {
                        controls.hidden = !controls.hidden;
                        controls.focus = None;
                        controls.hover = None;
                        controls.menu = false;
                    } else if !ctrl && !shift && !repeat && matches!(k, VK_1 | VK_2) {
                        activate = Some(if k == VK_1 {
                            Button::Screenshot
                        } else {
                            Button::Recording
                        });
                    } else if ctrl && !shift && !repeat && k == VK_OEM_COMMA {
                        activate = Some(Button::Preferences);
                    } else if controls.recording
                        && !shift
                        && !ctrl
                        && !repeat
                        && k == VK_RETURN
                        && next.is_some()
                    {
                        if controls.ready {
                            activate = Some(Button::Start);
                        } else {
                            // Enter on a monitor preview first locks its bounds.
                            selected = true;
                            controls.ready = true;
                            controls.hidden = false;
                        }
                    } else if controls.ready
                        && controls.mode == Button::Region
                        && !ctrl
                        && let Some(rect) = next
                        && matches!(k, VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN)
                    {
                        next = Some(if shift {
                            resize(rect, k, frame.w, frame.h)?
                        } else {
                            nudge(rect, msg.wParam, frame.w, frame.h)?
                        });
                    } else if controls.recording && !shift && !ctrl && !repeat {
                        activate = Some(match k {
                            VK_D => Button::Region,
                            VK_M => Button::Monitor,
                            VK_A => Button::Playback,
                            VK_V => Button::Mic,
                            VK_4 if !controls.ready => Button::Mp4,
                            VK_G if !controls.ready => Button::Gif,
                            VK_T => Button::RecordOptions,
                            _ => continue,
                        });
                    } else if ctrl && !shift && !repeat && k == VK_S {
                        activate = Some(Button::Save);
                    } else if controls.recording {
                        continue;
                    } else if !ctrl && !shift && !repeat && k == VK_P {
                        if let Some(p) =
                            modes::cursor(desktop).filter(|p| modes::monitor(desktop, *p).is_some())
                        {
                            mask = None;
                            next = Some(Rect::from_drag(p, p).map_err(|_| ())?);
                            confirm = Some(Action::Sample);
                        }
                    } else if !shift
                        && let Some(choice) = action(msg.wParam, ctrl, repeat, controls.output)
                    {
                        if k == VK_RETURN {
                            if next.is_some() {
                                confirm = Some(choice);
                            }
                        } else if choice == Action::Scroll && mask.is_some() {
                            status = Some(crate::tr((
                                "Scroll capture needs a rectangle.",
                                "Для прокрутки нужен прямоугольник.",
                            )));
                        } else {
                            // Hovering a window or monitor only previews it. A shortcut
                            // can finish a recalled or explicitly held selection.
                            activate = Some(output_button(choice));
                            if selected && next.is_some() {
                                confirm = Some(choice);
                            }
                        }
                    } else if !ctrl
                        && !shift
                        && !repeat
                        && let Some(button) = controls::shortcut(k)
                    {
                        activate = Some(if button == Button::Lasso && controls.mode == button {
                            Button::Region
                        } else {
                            button
                        });
                    } else if !ctrl
                        && mask.is_none()
                        && let Some(rect) = next
                        && matches!(k, VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN)
                    {
                        next = Some(if shift {
                            resize(rect, k, frame.w, frame.h)?
                        } else {
                            nudge(rect, msg.wParam, frame.w, frame.h)?
                        });
                        selected = true;
                    } else {
                        continue;
                    }
                }
                WM_PAINT => {
                    // SAFETY: Query this popup's pending update without erasing it.
                    if unsafe { GetUpdateRect(hwnd, null_mut(), 0) } != 0 {
                        popup.present(&frame)?;
                    }
                    continue;
                }
                _ => {
                    // SAFETY: Forward unmodified messages on their owning thread.
                    unsafe {
                        DispatchMessageW(&msg);
                    }
                    continue;
                }
            }

            if let Some(button) = activate.filter(|&b| controls.state(false).enabled(b)) {
                let open = button == Button::More && !controls.menu;
                controls.menu = open;
                controls.focus = None;
                controls.hover = None;
                match button {
                    Button::Close => break None,
                    Button::Preferences | Button::RecordOptions => {
                        if !focused(hwnd) || CANCELLED.load(Ordering::Relaxed) {
                            break None;
                        }
                        break Some(if button == Button::Preferences {
                            Outcome::Settings
                        } else {
                            Outcome::Recorder {
                                options: controls.options,
                                area: next.filter(|r| controls.ready && controls.valid_area(*r)),
                                start: false,
                            }
                        });
                    }
                    Button::Recording | Button::Screenshot => {
                        let recording = button == Button::Recording;
                        if controls.recording != recording {
                            controls.switch(recording, primary);
                            mask = None;
                            selected = false;
                            next = None;
                        }
                    }
                    Button::Start => confirm = Some(controls.output),
                    Button::Playback => controls.options.playback ^= true,
                    Button::Mic => controls.options.mic ^= true,
                    Button::Mp4 | Button::Gif => controls.options.gif = button == Button::Gif,
                    Button::Save if controls.recording => {
                        controls.options.autosave ^= true;
                    }
                    Button::Save => {
                        controls.auto_save ^= true;
                        if settings
                            .remember_capture_auto_save(controls.auto_save)
                            .is_err()
                        {
                            status = Some(crate::tr((
                                "Auto-save changed for this session only.",
                                "Автосохранение изменено только на этот раз.",
                            )));
                        }
                    }
                    Button::More => {
                        if open && keyboard {
                            controls.step(false);
                        }
                    }
                    Button::Region
                    | Button::Window
                    | Button::Monitor
                    | Button::All
                    | Button::Lasso => {
                        controls.ready = false;
                        controls.set_mode(button, primary);
                        mask = None;
                        selected = false;
                        next = if keyboard {
                            target(button, desktop, hwnd, pointer)
                        } else {
                            None
                        };
                        if keyboard && button == Button::Window && next.is_none() {
                            status = Some(crate::tr(key::NO_WINDOW));
                        }
                    }
                    Button::Recall => {
                        controls.set_mode(Button::Region, primary);
                        mask = None;
                        next = crate::previous::read(desktop).filter(|rect| {
                            let [_, _, r, b] = rect.bounds();
                            r <= frame.w as u32 && b <= frame.h as u32
                        });
                        selected = next.is_some();
                        if !selected {
                            status = Some(crate::tr(key::NO_PREVIOUS));
                        }
                    }
                    Button::Zoom => {
                        if controls.mode == Button::Lasso {
                            controls.set_mode(Button::Region, primary);
                            selected = false;
                            mask = None;
                            next = None;
                        }
                        controls.zoom = !controls.zoom;
                    }
                    Button::Adjust => controls.adjust = !controls.adjust,
                    Button::Sample | Button::Ocr | Button::Scroll | Button::Copy | Button::Edit => {
                        let choice = match button {
                            Button::Sample => Action::Sample,
                            Button::Ocr => Action::Ocr,
                            Button::Scroll => Action::Scroll,
                            Button::Copy => Action::Copy,
                            _ => Action::Edit,
                        };
                        if matches!(choice, Action::Sample | Action::Scroll) && confirm.is_none() {
                            next = None;
                            mask = None;
                            selected = false;
                        }
                        if matches!(choice, Action::Copy | Action::Edit) {
                            primary = choice;
                            if settings.remember_capture_action(choice).is_err() {
                                status = Some(crate::tr((
                                    "Action applies this time only.",
                                    "Действие выбрано только на этот раз.",
                                )));
                            }
                        }
                        controls.choose(choice);
                    }
                }
            }

            if controls.ready && next.is_some_and(|r| !controls.valid_area(r)) {
                confirm = None;
                status = Some(crate::tr((
                    "Unsupported size · Redraw the region",
                    "Измените размер области",
                )));
            }
            if let Some(output) = confirm {
                // SAFETY: Recheck focus on the owning thread, including after
                // ReleaseCapture, which can run callbacks synchronously.
                if !focused(hwnd) || CANCELLED.load(Ordering::Relaxed) {
                    break None;
                }
                if output != Action::Sample && (controls.mode == Button::Lasso) != mask.is_some() {
                    return Err(());
                }
                // Use this release's final pixel, not the last painted mouse move.
                // There is deliberately no final preview upload on this path.
                let rect = next.ok_or(())?;
                break Some(if controls.recording {
                    Outcome::Recorder {
                        options: controls.options,
                        area: Some(rect),
                        start: true,
                    }
                } else {
                    Outcome::Capture(
                        (rect, completion(output, controls.auto_save), mask),
                        match controls.mode {
                            Button::Window => "window",
                            Button::Monitor => "monitor",
                            Button::All => "desktop",
                            Button::Lasso => "freeform",
                            _ => "region",
                        },
                    )
                });
            }
            transition.cancel(hwnd);
            let drawing = matches!(controls.drag, Some(Drag::Scene(_)));
            if motion && !drawing && !controls.hidden && frame.rect == next && !controls.zoom {
                transition.prepare(&bar, &frame, old, controls.state(settings.hints))?;
            }
            bar.clear(&mut frame);
            if let Some(area) = lens.take() {
                frame.remove_lens(area);
            }
            if frame.rect != next || masked != mask.is_some() {
                if let Some(m) = mask.as_ref() {
                    frame.select(None);
                    frame.rect = Some(m.rect);
                    m.preview(frame.source, &mut frame.display, frame.w as usize * 4);
                } else {
                    frame.select(next);
                }
            }
            if controls.zoom
                && !controls.menu
                && controls.hover.is_none()
                && let Some(monitor) = modes::monitor(desktop, pointer)
            {
                lens = frame.lens(pointer, monitor);
            }
            if !drawing && !controls.hidden {
                bar.draw(
                    &mut frame,
                    controls.state(settings.hints && status.is_none()),
                )?;
            }
            if let Some(label) = status.or_else(|| guidance(&controls, selected, drawing)) {
                bar.message(&mut frame, label)?;
            } else if drawing && let Some(rect) = next {
                let [l, t, r, b] = rect.bounds();
                bar.message(&mut frame, &format!("{} × {} px", r - l, b - t))?;
            }
            cursor(
                matches!(controls.drag, Some(Drag::Control(_)))
                    || !drawing && (controls.menu || bar.covers(pointer)),
            );
            transition.begin(hwnd, &mut frame)?;
            popup.present(&frame)?;
        };
        transition.cancel(hwnd);
        popup.close()?;
        Ok(outcome)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn hidden_gallery() -> bool {
        use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};

        fn name(handle: HANDLE) -> Option<String> {
            let mut buffer = [0u16; 128];
            let mut needed = 0;
            // SAFETY: the caller keeps the station or desktop alive. Both
            // outputs are writable and the buffer capacity is given in bytes.
            if handle.is_null()
                || unsafe {
                    GetUserObjectInformationW(
                        handle,
                        UOI_NAME,
                        buffer.as_mut_ptr().cast(),
                        size_of_val(&buffer) as u32,
                        &mut needed,
                    )
                } == 0
            {
                return None;
            }
            let end = buffer.iter().position(|&c| c == 0)?;
            String::from_utf16(&buffer[..end])
                .ok()
                .filter(|s| !s.is_empty())
        }

        // SAFETY: borrow the station and thread desktop. Open only a read
        // handle for the input name and close it even on a failed query.
        // No desktop or input queue is switched or attached by this test.
        unsafe {
            if name(GetProcessWindowStation()).as_deref() != Some("WinSta0") {
                return false;
            }
            let Some(current) = name(GetThreadDesktop(GetCurrentThreadId())) else {
                return false;
            };
            if !current
                .strip_prefix("KirizenGallery_")
                .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return false;
            }
            let input = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
            if input.is_null() {
                return false;
            }
            let active = name(input);
            CloseDesktop(input) != 0 && active.is_some_and(|s| !s.eq_ignore_ascii_case(&current))
        }
    }

    #[test]
    #[ignore = "requires the isolated visual gallery desktop and synthetic landscape"]
    fn gallery_overlay() {
        use kirizen::config::{Language, Theme};
        use std::{io::Read, os::windows::fs::OpenOptionsExt, path::PathBuf};
        use windows_sys::Win32::{
            Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
            UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
        };

        assert!(hidden_gallery());
        let out = PathBuf::from(std::env::var_os("KIRIZEN_GALLERY").unwrap());
        assert!(out.is_absolute() && out.is_dir());
        let mut input = std::fs::File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(out.join("source.bgrx"))
            .unwrap();
        const W: usize = 896;
        const H: usize = 504;
        let mut landscape = vec![0; W * H * 4];
        assert_eq!(input.metadata().unwrap().len(), landscape.len() as u64);
        input.read_exact(&mut landscape).unwrap();

        // SAFETY: PMv2 is local to this dedicated test thread and restored
        // after destroying its popup. Discovery reads display metadata only.
        let dpi =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        assert!(!dpi.is_null());
        let desktop = kirizen::windows::discover().unwrap();
        let layout = desktop.layout();
        assert!(layout.byte_len() <= MAX_LIVE_BYTES / 4);
        let (x, y) = desktop.origin();
        let monitor = modes::monitor(&desktop, (x.unsigned_abs(), y.unsigned_abs())).unwrap();
        let [l, t, r, b] = monitor.bounds();
        let (width, height) = ((r - l) as usize, (b - t) as usize);
        assert!(width >= 640 && height >= 360);
        // Every pixel comes from the fixed landscape or zero-initialized
        // storage. No capture, screen readback or user preferences are used.
        let mut source = vec![0; layout.byte_len()];
        for row in 0..height {
            let offset = (t as usize + row) * layout.stride() + l as usize * 4;
            for col in 0..width {
                let i = (row * H / height * W + col * W / width) * 4;
                let j = offset + col * 4;
                source[j..j + 4].copy_from_slice(&landscape[i..i + 4]);
            }
        }
        let at = |x: usize, y: usize| (l + (x * width / W) as u32, t + (y * height / H) as u32);
        let selection = |x, y| Rect::from_drag(at(168, 105), at(x, y)).unwrap();
        let selected = selection(711, 399);
        let mut popup = Popup::open(&desktop).unwrap();
        for (lang, language) in [("en", Language::English), ("ru", Language::Russian)] {
            kirizen::locale::set_language(language);
            for (style, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
                let settings = Settings {
                    language,
                    theme,
                    hints: true,
                    ..Settings::default()
                };
                let mut bar = Toolbar::new(
                    monitor,
                    monitor_dpi(&desktop, monitor, popup.hwnd),
                    palette(settings.theme, settings.accent),
                )
                .unwrap();
                for (state, rect) in [
                    ("ready", None),
                    ("autosave", None),
                    ("editing", None),
                    ("recording", None),
                    ("gif", None),
                    ("armed", Some(selected)),
                    ("armed150", Some(selected)),
                    ("armed200", Some(selected)),
                    ("drag", Some(selection(390, 236))),
                    ("selected", Some(selected)),
                    ("lens", Some(selected)),
                    ("menu", None),
                    ("hidpi", None),
                    ("pressed", None),
                    ("focus", None),
                ] {
                    let mut frame = Frame::new(ImageView::new(layout, &source).unwrap()).unwrap();
                    frame.select(rect);
                    let mut controls = Controls::new(Action::Copy);
                    controls.auto_save = matches!(state, "editing" | "autosave");
                    if state == "editing" {
                        controls.choose(Action::Edit);
                    }
                    controls.ready = state.starts_with("armed");
                    controls.recording = controls.ready || matches!(state, "recording" | "gif");
                    if controls.ready {
                        let dpi = match state {
                            "armed150" => 144,
                            "armed200" => 192,
                            _ => 96,
                        };
                        bar = Toolbar::new(monitor, dpi, palette(settings.theme, settings.accent))
                            .unwrap();
                    }
                    controls.options.gif = state == "gif";
                    controls.options.playback = true;
                    controls.menu = state == "menu";
                    controls.adjust = state == "selected";
                    if state == "pressed" {
                        controls.hover = Some(Button::Save);
                        controls.drag = Some(Drag::Control(controls.hover));
                    }
                    if state == "hidpi" {
                        bar = Toolbar::new(monitor, 192, palette(settings.theme, settings.accent))
                            .unwrap();
                        controls.menu = true;
                        controls.focus = Some(Button::Adjust);
                    }
                    if state == "focus" {
                        controls.focus = Some(Button::Edit);
                    }
                    if state == "lens" {
                        controls.zoom = true;
                        frame.lens(at(559, 145), monitor).unwrap();
                    }
                    if state == "drag" {
                        let [l, t, r, b] = rect.unwrap().bounds();
                        bar.message(&mut frame, &format!("{} × {} px", r - l, b - t))
                            .unwrap();
                    } else {
                        bar.draw(&mut frame, controls.state(true)).unwrap();
                        if let Some(label) = guidance(&controls, state == "selected", false) {
                            bar.message(&mut frame, label).unwrap();
                        }
                    }
                    assert!(hidden_gallery());
                    if state == "ready" {
                        // SAFETY: own popup on the checked private desktop.
                        // Do not request keyboard focus or foreground access.
                        unsafe { ShowWindow(popup.hwnd, SW_SHOWNOACTIVATE) };
                    }
                    popup.present(&frame).unwrap();
                    // Export only the bytes just submitted by the application.
                    let image = ImageView::new(layout, &frame.display)
                        .unwrap()
                        .crop(monitor)
                        .unwrap();
                    let file = out.join(format!("overlay-{lang}-{style}-{state}.png"));
                    kirizen::export::save_png(image.view(), &file).unwrap();
                    bar.clear(&mut frame);
                    if state == "hidpi" || controls.ready {
                        bar = Toolbar::new(
                            monitor,
                            monitor_dpi(&desktop, monitor, popup.hwnd),
                            palette(settings.theme, settings.accent),
                        )
                        .unwrap();
                    }
                }
            }
        }
        popup.close().unwrap();
        // SAFETY: restore the same thread's original PMv2 context token.
        assert!(!unsafe { SetThreadDpiAwarenessContext(dpi) }.is_null());
    }

    #[test]
    #[ignore = "isolated gallery desktop, synthetic pixels, never publishes the result"]
    fn gallery_interaction() {
        use windows_sys::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        };
        assert!(hidden_gallery());
        // SAFETY: only this test thread uses the temporary DPI context.
        let prior =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        assert!(!prior.is_null());
        let d = kirizen::windows::discover().unwrap();
        let layout = d.layout();
        let pixels = vec![100; layout.byte_len()];
        let view = ImageView::new(layout, &pixels).unwrap();
        let (x, y) = d.origin();
        println!(
            "origin={x},{y} size={}x{} monitors={}",
            layout.width(),
            layout.height(),
            d.outputs().len()
        );
        let p = |x: u32, y: u32| (x | (y << 16)) as isize;
        let key = |k: u16| (WM_KEYDOWN, k as usize, 0);
        let down = |x, y| (WM_LBUTTONDOWN, 1, p(x, y));
        let up = |x, y| (WM_LBUTTONUP, 0, p(x, y));
        let mv = |x, y| (WM_MOUSEMOVE, 1, p(x, y));
        let mid = layout.width() / 2;
        let drag = [down(mid - 20, 400), mv(mid + 7, 410), up(mid + 19, 419)];
        let expected = Rect::new(mid - 20, 400, mid + 20, 420).unwrap();
        let route = |events: Vec<(u32, usize, isize)>, settings: Settings| {
            assert!(hidden_gallery());
            CANCELLED.store(false, Ordering::Relaxed);
            let popup = Popup::open(&d).unwrap();
            let pointer = (x.unsigned_abs(), y.unsigned_abs());
            let monitor = modes::monitor(&d, pointer).unwrap();
            let mut frame = Frame::new(view).unwrap();
            let controls = Controls::configured(&settings);
            let mut bar =
                Toolbar::new(monitor, 96, palette(settings.theme, settings.accent)).unwrap();
            bar.draw(&mut frame, controls.state(true)).unwrap();
            let h = popup.hwnd;
            // SAFETY: the popup belongs to this test thread on the verified
            // hidden desktop. Queue messages to it alone. No input injection,
            // foreground request, real desktop pixels, output or clipboard.
            unsafe {
                ShowWindow(h, SW_SHOWNOACTIVATE);
                for (msg, wp, lp) in events {
                    assert_ne!(PostMessageW(h, msg, wp, lp), 0);
                }
                assert_ne!(PostMessageW(h, WM_CLOSE, 0, 0), 0);
            }
            popup.present(&frame).unwrap();
            // The input desktop owns system focus. Model only that boundary.
            let result = Surface {
                frame,
                popup,
                bar,
                controls,
                pointer,
            }
            .interact(&d, &settings, |hwnd| hwnd == h && hidden_gallery());
            assert!(hidden_gallery());
            result.unwrap()
        };
        let play = |events, settings| {
            route(events, settings).map(|result| match result {
                Outcome::Capture(capture, _) => capture,
                _ => panic!("incorrect tool dispatch"),
            })
        };
        let run = |prefix: &[_]| play([prefix, &drag].concat(), Settings::default()).unwrap();
        for prefix in [
            vec![],
            vec![down(40, 400), up(40, 400)],
            vec![down(40, 400), up(40, 450)],
            vec![down(40, 400), up(50, 400)],
        ] {
            let (r, action, mask) = run(&prefix);
            assert_eq!((r, action, mask.is_some()), (expected, Action::Copy, false));
        }
        let [left, _, right, _] = modes::monitor(&d, (x.unsigned_abs(), y.unsigned_abs()))
            .unwrap()
            .bounds();
        let cx = (left + right) / 2;
        assert_eq!(run(&[down(cx + 83, 45), up(cx + 83, 45)]).1, Action::Edit);
        let (region, action, _) = run(&[down(cx + 121, 45), up(cx + 121, 45)]);
        assert_eq!((region, action), (expected, Action::Both));
        let click = |x| [down(x, 45), up(x, 45)];
        let arrow = (WM_APP + 10, 1, 0);
        let cross = (WM_APP + 10, 0, 0);
        assert_eq!(
            run(&[
                mv(cx + 83, 45),
                arrow,
                down(cx + 83, 45),
                arrow,
                mv(40, 400),
                arrow,
                up(40, 400),
                cross,
                down(cx + 173, 45),
                arrow,
                up(cx + 173, 45),
                arrow,
                mv(cx + 100, 176),
                arrow,
                down(40, 400),
                up(40, 400),
                cross,
            ])
            .1,
            Action::Copy
        );
        let save_button = click(cx + 121);
        let edit = click(cx + 83);
        let copy = click(cx + 45);
        assert_eq!(
            run(&[save_button, edit, save_button].concat()).1,
            Action::Edit
        );
        assert_eq!(
            run(&[save_button, edit, save_button, copy].concat()).1,
            Action::Both
        );
        assert_eq!(run(&[save_button, save_button].concat()).1, Action::Copy);
        assert!(matches!(
            route(click(cx + 211).to_vec(), Settings::default()),
            Some(Outcome::Settings)
        ));
        let record = click(cx - 211);
        assert_eq!(run(&[record, click(cx - 249)].concat()).1, Action::Copy);
        assert!(route([&record[..], &drag].concat(), Settings::default()).is_none());
        assert!(
            matches!(route([&record[..], &click(cx-57), &click(cx+81), &click(cx-19), &drag, &click(cx-96)].concat(),Settings::default()),
            Some(Outcome::Recorder{options:RecordingOptions{gif:true,playback:true,mic:false,..},area:Some(rect),start:true}) if rect==expected)
        );
        // The recording toggle is available both before selection and on
        // the smaller ready strip. The screenshot save choice is independent.
        let save_state = |buttons: &[&[_]]| {
            let Some(Outcome::Recorder { options, .. }) =
                route(buttons.concat(), Settings::default())
            else {
                panic!()
            };
            options.autosave
        };
        let start = click(cx - 96);
        let before = click(cx + 135);
        let ready = click(cx + 75);
        let initial = save_state(&[&record, &drag, &start]);
        assert_ne!(save_state(&[&record, &before, &drag, &start]), initial);
        assert_ne!(save_state(&[&record, &drag, &ready, &start]), initial);
        assert_eq!(
            save_state(&[&record, &before, &drag, &ready, &start]),
            initial
        );
        for (k, start) in [(VK_RETURN, true), (VK_T, false)] {
            assert!(
                matches!(route([&record[..],&drag,&[key(VK_RIGHT),key(k)]].concat(),Settings::default()),
                Some(Outcome::Recorder{area:Some(rect),start:go,..}) if go==start && rect.bounds()==[mid-19,400,mid+21,420])
            );
        }
        assert!(matches!(
            route(vec![key(VK_2), key(VK_V), key(VK_T)], Settings::default()),
            Some(Outcome::Recorder {
                options: RecordingOptions {
                    gif: false,
                    playback: false,
                    mic: true,
                    ..
                },
                area: None,
                start: false
            })
        ));
        let out = std::path::PathBuf::from(std::env::var_os("KIRIZEN_GALLERY").unwrap());
        assert!(out.is_absolute() && out.is_dir());
        let save = Settings {
            directory: Some(out.clone()),
            template: "cap-{width}x{height}-{seq}".into(),
            ..Settings::default()
        };
        let first = out.join("cap-40x20-001.png");
        std::fs::File::create_new(&first).unwrap();
        let image = view.crop(region).unwrap();
        assert_eq!(
            crate::session::automatic_save(image.view(), &save, "region"),
            Ok(true)
        );
        assert_eq!(first.metadata().unwrap().len(), 0);
        for format in [
            kirizen::config::CaptureFormat::Jpeg,
            kirizen::config::CaptureFormat::Webp,
        ] {
            let config = Settings {
                format,
                ..save.clone()
            };
            assert_eq!(
                crate::session::automatic_save(image.view(), &config, "region"),
                Ok(true)
            );
        }
        let no_seq = Settings {
            template: "cap-40x20-001".into(),
            ..save.clone()
        };
        assert!(crate::session::automatic_save(image.view(), &no_seq, "region").is_err());
        assert_eq!(first.metadata().unwrap().len(), 0);
        // Include toolbar and popup coordinates in a second saved crop.
        let (all, action, _) = play(
            vec![
                key(VK_A),
                down(cx + 121, 45),
                up(cx + 121, 45),
                down(40, 400),
                up(40, 400),
            ],
            Settings::default(),
        )
        .unwrap();
        assert_eq!(action, Action::Both);
        assert_eq!(
            crate::session::automatic_save(view.crop(all).unwrap().view(), &save, "desktop"),
            Ok(true)
        );
        let remembered = Settings {
            remember_action: true,
            last_action: Some(Action::Edit),
            ..Settings::default()
        };
        assert_eq!(play(drag.to_vec(), remembered).unwrap().1, Action::Edit);
        assert_eq!(run(&[]).1, Action::Copy);
        // T plus two forward steps arms the color picker. It is the only
        // tool allowed to accept an individual pixel.
        let (r, action, _) = play(
            vec![
                key(VK_T),
                key(VK_TAB),
                key(VK_TAB),
                key(VK_RETURN),
                down(40, 400),
                up(40, 400),
            ],
            Settings::default(),
        )
        .unwrap();
        assert_eq!((r.bounds(), action), ([40, 400, 41, 401], Action::Sample));
        let (r, action, _) = run(&[
            down(cx + 173, 45),
            up(cx + 173, 45),
            down(40, 400),
            up(50, 450),
        ]);
        assert_eq!((r, action), (expected, Action::Copy));
        assert_eq!(run(&[down(cx + 121, 45), up(40, 400)]).1, Action::Copy);
        assert!(
            play(
                vec![down(cx + 249, 45), up(cx + 249, 45)],
                Settings::default()
            )
            .is_none()
        );
        for (index, choice) in [(8, Action::Edit), (9, Action::Both), (7, Action::Copy)] {
            let mut keys = vec![key(VK_TAB); index + 1];
            keys.push(key(VK_RETURN));
            let (r, action, _) = run(&keys);
            assert_eq!((r, action), (expected, choice));
        }
        assert!(
            play(
                vec![drag[0], drag[1], key(VK_ESCAPE), drag[2]],
                Settings::default()
            )
            .is_none()
        );
        // Interleave a buttonless move with a held reverse drag. A correct
        // release preserves Adjust and ignores the stale coordinate.
        let reverse = [
            key(VK_SPACE),
            down(mid + 19, 419),
            mv(mid - 20, 400),
            (WM_MOUSEMOVE, 0, p(0, 0)),
            up(mid - 20, 400),
            key(VK_RIGHT),
            key(VK_RETURN),
        ];
        let held = play(reverse.to_vec(), Settings::default()).unwrap().0;
        assert_eq!(held.bounds(), [mid - 19, 400, mid + 21, 420]);
        let (r, action, _) = play(
            [
                &[key(VK_SPACE)][..],
                &drag,
                &[key(VK_RIGHT), key(VK_RETURN)],
            ]
            .concat(),
            Settings::default(),
        )
        .unwrap();
        assert_eq!(
            (r, action),
            (
                Rect::new(mid - 19, 400, mid + 21, 420).unwrap(),
                Action::Copy
            )
        );
        let (r, _, _) = play(
            vec![key(VK_A), down(40, 400), up(40, 400)],
            Settings::default(),
        )
        .unwrap();
        assert_eq!(r.bounds(), [0, 0, layout.width(), layout.height()]);
        let (r, _, _) = play(
            vec![key(VK_M), down(40, 400), up(40, 400)],
            Settings::default(),
        )
        .unwrap();
        assert_eq!(Some(r), modes::monitor(&d, (40, 400)));
        // A visible, borderless fixture behind the popup verifies that
        // window targeting skips the overlay and respects signed origins.
        // SAFETY: this test thread creates and destroys its own STATIC on
        // the non-input desktop. The system borrows the two static strings.
        let fixture = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Synthetic"),
                WS_POPUP,
                x + 20,
                y + 370,
                240,
                100,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(!fixture.is_null());
        // SAFETY: owned window and non-activating display on the same thread.
        unsafe { ShowWindow(fixture, SW_SHOWNOACTIVATE) };
        let window = play(
            vec![key(VK_W), down(40, 400), up(40, 400)],
            Settings::default(),
        );
        // SAFETY: the popup has closed and the fixture is still ours.
        assert_ne!(unsafe { DestroyWindow(fixture) }, 0);
        assert_eq!(window.unwrap().0.bounds(), [20, 370, 260, 470]);
        let (_, action, mask) = play(
            vec![
                key(VK_F),
                down(20, 400),
                mv(70, 400),
                mv(70, 460),
                up(20, 460),
            ],
            Settings::default(),
        )
        .unwrap();
        assert_eq!((action, mask.is_some()), (Action::Copy, true));
        assert_eq!(run(&[key(VK_O)]).1, Action::Ocr);
        assert_eq!(run(&[key(VK_S)]).1, Action::Scroll);
        assert_eq!(run(&[key(VK_Z)]).0, expected);
        assert!(pixels.iter().all(|&b| b == 100));
        // SAFETY: restore the same thread's DPI context.
        assert!(!unsafe { SetThreadDpiAwarenessContext(prior) }.is_null());
    }

    #[test]
    #[ignore = "prebuilt release frame preparation comparison, no screen or input"]
    fn preparation_cost() {
        use std::{hint::black_box, time::Instant};

        // A simulated blit cannot reproduce driver contention. Time both
        // complete CPU paths and expose the individual trial costs. No
        // thread, acquisition or presentation time is included or deducted.
        let layout = Layout::packed(3840, 1080).unwrap();
        let source: Vec<u8> = (0..layout.byte_len())
            .map(|i| (i ^ (i >> 8)) as u8)
            .collect();
        let view = ImageView::new(layout, &source).unwrap();
        let expected: Vec<u8> = source.iter().map(|b| b / 2).collect();
        let mut results = Vec::with_capacity(16);
        for pair in 0..16 {
            let first = pair % 2 == 1;
            let mut baseline = 0;
            let mut trial = [0; 4];
            for pretouch in [first, !first] {
                let input = black_box(view);
                let start = Instant::now();
                if pretouch {
                    let (w, h) = (input.layout().width(), input.layout().height());
                    assert!(w <= 32767 && h <= 32767 && input.bytes().len() <= MAX_LIVE_BYTES / 2);
                    input
                        .validate_layout(Layout::packed(w, h).unwrap())
                        .unwrap();
                    let mut display = Vec::new();
                    display.try_reserve_exact(input.bytes().len()).unwrap();
                    let reserved = Instant::now();
                    display.resize(input.bytes().len(), 0);
                    // Make every initialized byte observable before overwriting it.
                    black_box(display.as_slice());
                    let touched = Instant::now();
                    darken(&mut display, input.bytes());
                    black_box(display.as_slice());
                    let end = Instant::now();
                    trial = [
                        (reserved - start).as_nanos(),
                        (touched - reserved).as_nanos(),
                        (end - touched).as_nanos(),
                        (end - start).as_nanos(),
                    ];
                    assert!(display == expected);
                } else {
                    let frame = Frame::new(input).unwrap();
                    black_box(frame.display.as_slice());
                    baseline = start.elapsed().as_nanos();
                    assert!(frame.display == expected);
                }
            }
            results.push((pair, first, baseline, trial));
        }
        for (pair, first, baseline, [reserve, touch, dim, total]) in results {
            println!(
                "pair={pair} pretouch_first={first} baseline_ns={baseline} reserve_ns={reserve} \
                 touch_ns={touch} dim_ns={dim} total_ns={total}"
            );
        }
    }

    #[test]
    fn overlap_lends_source_and_closes_on_either_failure() {
        use std::sync::mpsc::sync_channel;
        let src = [3, 5, 7, 0, 254, 17, 25, 0];
        let view = ImageView::new(Layout::packed(2, 1).unwrap(), &src).unwrap();
        let (local, ()) = FramePlan::Local(view).prepare(|| Ok(())).unwrap();
        std::thread::scope(|scope| {
            let (tx, rx) = sync_channel(1);
            let ui = scope.spawn(move || FramePlan::Pending(rx).prepare(|| Ok(())).unwrap());
            assert!(tx.send(Frame::new(view).unwrap()).is_ok());
            let (received, ()) = ui.join().unwrap();
            assert!(std::ptr::eq(received.source, local.source));
            assert_eq!(received.display, local.display);
        });

        let (tx, rx) = sync_channel(1);
        drop(tx);
        assert!(FramePlan::Pending(rx).prepare(|| Ok(())).is_err());
        let (tx, rx) = sync_channel(1);
        assert!(FramePlan::Pending(rx).prepare(|| Err::<(), _>(())).is_err());
        assert!(tx.send(Frame::new(view).unwrap()).is_err());
    }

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
        for default in [Action::Copy, Action::Edit] {
            let press = |key: u16, ctrl, repeat| action(key as usize, ctrl, repeat, default);
            assert_eq!(press(VK_RETURN, false, false), Some(default));
            assert_eq!(press(VK_C, true, false), Some(Action::Copy));
            assert_eq!(press(VK_S, true, false), None);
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
