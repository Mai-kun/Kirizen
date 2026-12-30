//! Active-session view of the existing recorder controls. The real button
//! HWNDs, focus order, hotkeys and accessible status text stay in place.
use super::*;
use kirizen::smooth::line;

#[path = "indicator.rs"]
mod indicator;
pub(super) use indicator::Outline;

pub(super) const WIDTH: i32 = 544;
pub(super) const HEIGHT: i32 = 68;
pub(super) const MINI_WIDTH: i32 = 146;
pub(super) const MINI_HEIGHT: i32 = 50;
pub(super) const TRANSITION: usize = 3;

thread_local! {
    // On systems without display affinity, only a fully disjoint panel is
    // allowed. Pin it until acquisition has stopped, including DPI changes.
    static FIXED: Cell<Option<RECT>> = const {Cell::new(None)};
    static DRAG: Cell<Option<(i32,i32)>> = const {Cell::new(None)};
    static MOVED: Cell<bool> = const {Cell::new(false)};
    static FADE: Cell<Option<Fade>> = const {Cell::new(None)};
}

#[derive(Clone, Copy)]
struct Fade {
    idle: u8,
    alpha: u8,
    start: u8,
    target: u8,
    since: Instant,
    keyboard: bool,
    motion: bool,
}

fn interpolate(start: u8, target: u8, elapsed: u128) -> u8 {
    let t = elapsed.min(120) as i32;
    ((start as i32 * (120 - t) + target as i32 * t + 60) / 120) as u8
}

pub(super) fn transition(h: HWND) {
    let Some(mut f) = FADE.get() else { return };
    let alpha = interpolate(f.start, f.target, f.since.elapsed().as_millis());
    // SAFETY: timer and alpha belong exclusively to this UI thread's strip.
    unsafe {
        if alpha != f.alpha {
            SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA);
            f.alpha = alpha;
            FADE.set(Some(f));
        }
        if alpha == f.target {
            KillTimer(h, TRANSITION);
        }
    }
}

// Triggered only by mouse, activation or keyboard messages. Mouse clicks
// focus native buttons too, so distinguish Tab/Alt+Tab from click focus.
pub(super) fn activity(h: HWND, keyboard: Option<bool>) {
    let Some(mut f) = FADE.get() else { return };
    if let Some(value) = keyboard {
        f.keyboard = value;
        FADE.set(Some(f));
    }
    // SAFETY: Win32 borrows local POINT storage. No foreign HWND is retained.
    unsafe {
        let mut pt = POINT::default();
        let over = GetCursorPos(&mut pt) != 0 && GetAncestor(WindowFromPoint(pt), GA_ROOT) == h;
        let target = if over || f.keyboard || DRAG.get().is_some() {
            255
        } else {
            f.idle
        };
        if f.target == target {
            return;
        }
        f.start = f.alpha;
        f.target = target;
        f.since = Instant::now();
        if !f.motion || f.alpha == target || SetTimer(h, TRANSITION, 16, None) == 0 {
            KillTimer(h, TRANSITION);
            SetLayeredWindowAttributes(h, 0, target, LWA_ALPHA);
            f.alpha = target;
        }
        FADE.set(Some(f));
    }
}

pub(super) fn adaptive(h: HWND, percent: usize, motion: bool) {
    // SAFETY: this process owns the popup. Add its layered style before
    // applying display affinity. A failed opacity setup leaves it opaque.
    unsafe {
        let style = GetWindowLongW(h, GWL_EXSTYLE);
        SetWindowLongW(h, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
        if SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA) == 0 {
            SetWindowLongW(h, GWL_EXSTYLE, style);
            return;
        }
    }
    FADE.set(Some(Fade {
        idle: ((percent.clamp(35, 60) * 255 + 50) / 100) as u8,
        alpha: 255,
        start: 255,
        target: 255,
        since: Instant::now(),
        keyboard: false,
        motion,
    }));
    activity(h, None);
}

pub(super) fn finish(h: HWND, direct: bool) -> Option<(i32, i32)> {
    // SAFETY: the strip still owns a live HWND. Preserve the excluded surface
    // of the direct receipt. Only the advanced form drops its layered style.
    unsafe {
        if DRAG.take().is_some() && GetCapture() == h {
            ReleaseCapture();
        }
        if FADE.take().is_some() {
            KillTimer(h, TRANSITION);
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
            if !direct {
                let style = GetWindowLongW(h, GWL_EXSTYLE);
                SetWindowLongW(h, GWL_EXSTYLE, style & !(WS_EX_LAYERED as i32));
            }
        }
        let mut bounds = RECT::default();
        (MOVED.take() && GetWindowRect(h, &mut bounds) != 0).then_some((bounds.left, bounds.top))
    }
}

pub(super) fn area(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    // SAFETY: Windows fills the local structure if the monitor is present.
    unsafe { (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info.rcWork) }
}

pub(super) fn clamp(area: RECT, (x, y): (i32, i32), w: i32, h: i32) -> (i32, i32) {
    (
        x.clamp(area.left, (area.right - w).max(area.left)),
        y.clamp(area.top, (area.bottom - h).max(area.top)),
    )
}

pub(super) fn initial(
    saved: Option<(i32, i32)>,
    region: [i32; 4],
    w: i32,
    h: i32,
    gap: i32,
) -> Option<(i32, i32)> {
    let [left, top, right, bottom] = region;
    let target = RECT {
        left,
        top,
        right,
        bottom,
    };
    // SAFETY: all coordinates are physical. A disconnected saved display
    // falls back to the selected display, never an arbitrary free monitor.
    unsafe {
        if let Some((x, y)) = saved
            && let Some(bounds) = area(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL))
        {
            return Some(clamp(bounds, (x, y), w, h));
        }
        let bounds = area(MonitorFromRect(&target, MONITOR_DEFAULTTONEAREST))?;
        Some(origin(bounds, region, w, h, gap))
    }
}

// SetCapture avoids the modal window-move loop. The UI can keep handling
// registered stop shortcuts, watchdog ticks and worker completion mid-drag.
pub(super) fn mouse(h: HWND, msg: u32) {
    let mut pt = POINT::default();
    let mut rect = RECT::default();
    // SAFETY: only called from the recorder window procedure, on its own
    // thread. Capture is never released on another window's behalf.
    unsafe {
        match msg {
            WM_LBUTTONDOWN if !pinned() => {
                if GetCursorPos(&mut pt) != 0 && GetWindowRect(h, &mut rect) != 0 {
                    SetCapture(h);
                    if GetCapture() == h {
                        DRAG.set(Some((pt.x - rect.left, pt.y - rect.top)));
                        activity(h, Some(false));
                    }
                }
            }
            WM_MOUSEMOVE => {
                if let Some((dx, dy)) = DRAG.get()
                    && GetCapture() == h
                    && GetCursorPos(&mut pt) != 0
                    && GetWindowRect(h, &mut rect) != 0
                    && let Some(bounds) = area(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST))
                {
                    let (x, y) = clamp(
                        bounds,
                        (pt.x - dx, pt.y - dy),
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                    );
                    if (x, y) != (rect.left, rect.top)
                        && SetWindowPos(
                            h,
                            null_mut(),
                            x,
                            y,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                        ) != 0
                    {
                        MOVED.set(true);
                    }
                } else if HOT.get() != h {
                    let mut watch = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut watch) != 0 {
                        HOT.set(h);
                    }
                    activity(h, None);
                }
            }
            WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED => {
                if DRAG.take().is_some() && GetCapture() == h {
                    ReleaseCapture();
                }
                activity(h, None);
            }
            WM_MOUSELEAVE => {
                if HOT.get() == h {
                    HOT.set(null_mut());
                }
                activity(h, None);
            }
            _ => {}
        }
    }
}

pub(super) fn pinned() -> bool {
    FIXED.get().is_some()
}

pub(super) fn constrain(pos: &mut WINDOWPOS) {
    if let Some(bounds) = FIXED.get() {
        pos.x = bounds.left;
        pos.y = bounds.top;
        pos.cx = bounds.right - bounds.left;
        pos.cy = bounds.bottom - bounds.top;
    }
}

pub(super) fn origin(
    area: RECT,
    [l, t, r, b]: [i32; 4],
    width: i32,
    height: i32,
    gap: i32,
) -> (i32, i32) {
    let right = (area.right - width).max(area.left);
    let bottom = (area.bottom - height).max(area.top);
    let x = (l + (r - l - width) / 2).clamp(area.left, right);
    let y = (t + (b - t - height) / 2).clamp(area.top, bottom);
    let top = (area.top + gap).min(bottom);
    // Prefer a physical gap independently of compositor exclusion. If the
    // monitor itself is selected, keep the controls centered near its top.
    for (a, c) in [
        (x, t - height - gap),
        (x, b + gap),
        (l - width - gap, y),
        (r + gap, y),
        (x, top),
    ] {
        if (area.left..=right).contains(&a) && (area.top..=bottom).contains(&c) {
            return (a, c);
        }
    }
    (x, top)
}

fn affinity(h: HWND) -> bool {
    let mut value = WDA_NONE;
    // SAFETY: this is a top-level recorder window on the current thread.
    // Non-layered windows may not support querying a successful request.
    unsafe {
        SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) != 0
            && (GetWindowDisplayAffinity(h, &mut value) == 0 || value == WDA_EXCLUDEFROMCAPTURE)
    }
}

pub(super) fn layout_tip(owner: HWND, button: HWND) -> HWND {
    use windows_sys::Win32::UI::Controls::{
        TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTS_ALWAYSTIP, TTS_NOANIMATE,
        TTS_NOFADE, TTS_NOPREFIX, TTTOOLINFOW,
    };
    // SAFETY: this UI thread owns both HWNDs. The owner destroys its popup
    // before releasing the caption buffers lent by Console.
    unsafe {
        let tip = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            TOOLTIPS_CLASSW,
            null_mut(),
            WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_NOANIMATE | TTS_NOFADE,
            0,
            0,
            0,
            0,
            owner,
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        if tip.is_null() {
            return tip;
        }
        let info = TTTOOLINFOW {
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: owner,
            uId: button as usize,
            lpszText: w!("").cast_mut(),
            ..Default::default()
        };
        // A popup is a distinct capture surface. Fail closed if Windows
        // cannot exclude it, even when the panel itself sits outside capture.
        if !affinity(tip)
            || SendMessageW(tip, TTM_ADDTOOLW, 0, std::ptr::from_ref(&info) as isize) == 0
        {
            DestroyWindow(tip);
            return null_mut();
        }
        tip
    }
}

pub(super) fn exclude(h: HWND, [l, t, r, b]: [i32; 4]) -> bool {
    let mut bounds = RECT::default();
    // SAFETY: this top-level HWND belongs to the calling UI thread. The two
    // writable outputs are local and acquisition has not been started yet.
    unsafe {
        if GetWindowRect(h, &mut bounds) == 0 || !is_strip(h) {
            return false;
        }
        let outside =
            bounds.right <= l || bounds.left >= r || bounds.bottom <= t || bounds.top >= b;
        let protected = affinity(h);
        if !protected && !outside || DwmFlush() < 0 {
            return false;
        }
        FIXED.set((!protected).then_some(bounds));
        true
    }
}

pub(super) fn is_strip(h: HWND) -> bool {
    // SAFETY: read the style of the recorder window on its own UI thread.
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_POPUP != 0 }
}

pub(super) fn frame(h: HWND, active: bool, width: i32, height: i32, radius: i32) {
    // SAFETY: change only our top-level window. Windows owns a region only
    // after successful SetWindowRgn. A failed transfer remains ours to free.
    unsafe {
        let keep = GetWindowLongW(h, GWL_STYLE) as u32 & !(WS_CAPTION | WS_SYSMENU | WS_POPUP);
        let style = if active { WS_POPUP } else { STYLE };
        SetWindowLongW(h, GWL_STYLE, (keep | style) as i32);
        if active {
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2);
            if !region.is_null() && SetWindowRgn(h, region, 1) == 0 {
                DeleteObject(region);
            }
        } else {
            if FIXED.take().is_some() {
                PostMessageW(h, EVENT, 300, 0);
            }
            SetWindowRgn(h, null_mut(), 1);
        }
    }
}

/// # Safety
/// The UI thread lends a live DRAWITEMSTRUCT and DC for the duration of this call.
pub(super) unsafe fn status(
    item: &DRAWITEMSTRUCT,
    caption: &[u16],
    active: bool,
    p: Palette,
    dpi: u32,
) {
    let mut rect = item.rcItem;
    let dc = item.hDC;
    let px = |n| scale(n, dpi);
    // SAFETY: drawing is synchronous. The owner lent the DC and selected
    // font. Every text pointer references a live, NUL-terminated buffer.
    unsafe {
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, p.text);
        if !active {
            DrawTextW(
                dc,
                caption.as_ptr(),
                -1,
                &mut rect,
                DT_WORDBREAK | DT_NOPREFIX,
            );
            return;
        }
        let end = caption
            .iter()
            .position(|v| *v == 0)
            .unwrap_or(caption.len());
        let text = String::from_utf16_lossy(&caption[..end]);
        let (label, detail) = text.split_once("\r\n").unwrap_or((&text, ""));
        // Keep the legacy accessible strings used by assistive readers.
        // Render the state with an antialiased vector mark instead of a glyph.
        let saved = [
            tr(("Saved", "Сохранено")),
            tr(("Copied", "Скопировано")),
            tr(("Copied and saved", "Скопировано и сохранено")),
            tr(("File retained", "Файл сохранён")),
        ]
        .contains(&label);
        let (label, color) = if saved {
            (label, if p.dark { 0x9fe366 } else { 0x42770b })
        } else if let Some(recording) = label.strip_prefix("● ") {
            (recording, if p.dark { 0x8981ff } else { 0x3324cc })
        } else if let Some(paused) = label.strip_prefix("Ⅱ ") {
            (paused, if p.dark { 0x45baff } else { 0x005ca6 })
        } else {
            (label, p.accent)
        };
        let dot = RECT {
            left: px(1),
            top: px(7),
            right: px(13),
            bottom: px(19),
        };
        round(dc, dot, px(6), color, color, 0);
        let flags = DT_NOPREFIX | DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER;
        rect.left += px(22);
        if rect.right <= px(92) {
            // The compact status keeps its accessible full text. Draw just
            // the elapsed clock, including while the input stream is paused.
            let clock = label
                .split_whitespace()
                .find(|word| word.contains(':'))
                .unwrap_or("00:00");
            DrawTextW(dc, wide(clock).as_ptr(), -1, &mut rect, flags);
            return;
        }
        rect.bottom = px(25);
        DrawTextW(dc, wide(label).as_ptr(), -1, &mut rect, flags);
        rect.top = rect.bottom;
        rect.bottom = item.rcItem.bottom;
        if saved {
            SetTextColor(dc, p.muted);
            DrawTextW(
                dc,
                wide(detail).as_ptr(),
                -1,
                &mut rect,
                DT_NOPREFIX | DT_SINGLELINE | DT_PATH_ELLIPSIS | DT_VCENTER,
            );
            return;
        }
        let (audio, dropped) = detail.split_once("   ↓ ").unwrap_or((detail, "0"));
        let mut audio = if audio == audio_status(0, 0, 0, true) {
            tr(("Audio off", "Звук выключен"))
        } else {
            audio
        }
        .to_owned();
        if dropped != "0" {
            audio.push_str(&format!(" · {} {}", dropped, tr(("dropped", "пропущено"))));
        }
        SetTextColor(dc, p.muted);
        DrawTextW(dc, wide(&audio).as_ptr(), -1, &mut rect, flags);
    }
}

/// # Safety
/// The UI thread must own the lent button DC and caption throughout drawing.
pub(super) unsafe fn icon(dc: HDC, r: &mut RECT, id: i32, caption: &[u16], ink: u32, dpi: u32) {
    let px = |v| scale(v, dpi);
    let x = r.left + px(12);
    let y = (r.top + r.bottom) / 2;
    let resume = wide(tr(("Resume", "Продолжить")));
    // SAFETY: same UI-thread DC loan, all artwork lies inside the button.
    unsafe {
        if id == END {
            let square = RECT {
                left: x - px(6),
                right: x + px(6),
                top: y - px(6),
                bottom: y + px(6),
            };
            round(dc, square, px(2), ink, ink, 0);
        } else if caption.starts_with(&resume) {
            let a = (x - px(4), y - px(6));
            line(
                dc,
                &[a, (x + px(6), y), (x - px(4), y + px(6)), a],
                ink,
                px(2),
            );
        } else {
            for dx in [-px(3), px(3)] {
                line(dc, &[(x + dx, y - px(5)), (x + dx, y + px(5))], ink, px(3));
            }
        }
    }
    r.left += px(19);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fade_reverses_without_an_alpha_jump() {
        assert_eq!(interpolate(255, 102, 0), 255);
        let half = interpolate(255, 102, 60);
        assert_eq!(half, 179);
        assert_eq!(interpolate(half, 255, 0), half);
        assert_eq!(interpolate(half, 255, 120), 255);
        assert_eq!(interpolate(255, 102, 500), 102);
    }
    #[test]
    fn keep_both_controls_on_screen_after_drag_or_expansion() {
        let area = RECT {
            left: -1920,
            top: -160,
            right: 0,
            bottom: 880,
        };
        assert_eq!(
            clamp(area, (-25, 850), WIDTH, HEIGHT),
            (-WIDTH, 880 - HEIGHT)
        );
        assert_eq!(
            clamp(area, (-3000, -350), MINI_WIDTH, MINI_HEIGHT),
            (-1920, -160)
        );
    }
    #[test]
    fn positions_avoid_region_and_stay_on_negative_monitor() {
        let area = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        for region in [
            [-1800, 300, -30, 1040],
            [-1900, 10, -10, 920],
            [-700, 10, -30, 1020],
            [-1890, 10, -870, 1030],
        ] {
            let [l, t, r, b] = region;
            let (x, y) = origin(area, region, WIDTH, HEIGHT, 16);
            assert!(
                x >= area.left && x + WIDTH <= area.right && y >= 0 && y + HEIGHT <= area.bottom
            );
            assert!(x + WIDTH <= l || x >= r || y + HEIGHT <= t || y >= b);
        }
        assert_eq!(
            origin(area, [-1920, 0, 0, 1080], WIDTH, HEIGHT, 16),
            (-960 - WIDTH / 2, 16)
        );
    }
}
