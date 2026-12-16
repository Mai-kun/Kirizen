//! An opaque, physical-pixel selection surface. The source remains immutable.
//! One worker creates exactly one popup. Callbacks retain no borrowed data.
use crate::{
    Fail,
    image::{Desktop, Frozen},
    tick,
};
use serde_json::{Value, json};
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

type Bounds = [i32; 4];
const CLASS: PCWSTR = w!("KirizenRegion");
const LABEL_W: usize = 296;
const LOST: u32 = WM_APP + 1;
static CANCELLED: AtomicBool = AtomicBool::new(false);

// Windows can dispatch focus and display changes synchronously, including
// during GetMessage. Wake the loop and invalidate pending confirmations.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Stateless HWND callback on the window thread. No allocation,
    // indexing, user pointers or unwind. Forward only original parameters.
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_CLOSE | WM_KILLFOCUS | WM_CANCELMODE => {
                CANCELLED.store(true, Ordering::Relaxed);
                PostQuitMessage(0);
                0
            }
            WM_CAPTURECHANGED => {
                // A normal ReleaseCapture also sends this. Check the drag
                // state and actual capture owner back in the message loop.
                if PostMessageW(hwnd, LOST, 0, 0) == 0 {
                    PostQuitMessage(0);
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
    fn open(d: &Desktop) -> Result<Self, Fail> {
        // SAFETY: The class name and callback are static. Only this thread
        // creates, uses and destroys the popup. No pointer to Rust state is
        // passed to User32. DWM copies both i32 attributes synchronously.
        unsafe {
            let instance = GetModuleHandleW(null());
            let cursor = LoadCursorW(null_mut(), IDC_CROSS);
            if instance.is_null() || cursor.is_null() {
                return Err("window resources");
            }
            let class = WNDCLASSW {
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: CLASS,
                lpfnWndProc: Some(procedure),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err("register class");
            }
            let popup = Popup {
                instance,
                hwnd: CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                    CLASS,
                    CLASS,
                    WS_POPUP,
                    d.x,
                    d.y,
                    d.w,
                    d.h,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                ),
            };
            if popup.hwnd.is_null() {
                return Err("create overlay");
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
                    return Err("overlay attributes");
                }
            }
            let mut r = RECT::default();
            if GetWindowRect(popup.hwnd, &mut r) == 0
                || r.left != d.x
                || r.top != d.y
                || r.right.checked_sub(r.left) != Some(d.w)
                || r.bottom.checked_sub(r.top) != Some(d.h)
            {
                return Err("overlay placement");
            }
            Ok(popup)
        }
    }

    fn present(&self, frame: &Frame<'_>) -> Result<(), Fail> {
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
                return Err("overlay DC");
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
                return Err("overlay presentation");
            }
        }
        Ok(())
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: Sole owner on the creating thread. Release only this
        // popup's capture. Unregister even if creation failed.
        unsafe {
            if !self.hwnd.is_null() {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
                DestroyWindow(self.hwnd);
            }
            UnregisterClassW(CLASS, self.instance);
        }
    }
}

// Use the exact P1-D labels and masks for comparison with the NumPy oracle.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'I' => [31, 4, 4, 4, 4, 4, 31],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        'E' | 'Е' => [31, 16, 16, 30, 16, 16, 31],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        'Р' => [30, 17, 17, 30, 16, 16, 16],
        'А' => [14, 17, 17, 31, 17, 17, 17],
        'З' => [30, 1, 1, 14, 1, 1, 30],
        'М' => [17, 27, 21, 21, 17, 17, 17],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        _ => [0; 7],
    }
}

fn label([l, t, r, b]: Bounds) -> Vec<u8> {
    let mut image = vec![0; LABEL_W * 24 * 4];
    for alpha in image.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    let text = format!("SIZE/РАЗМЕР {}x{}", r - l, b - t);
    for (i, c) in text.chars().enumerate() {
        for (row, mask) in glyph(c).iter().enumerate() {
            for col in 0..5 {
                if mask & (16 >> col) != 0 {
                    for dy in 0..2 {
                        let x = 4 + 12 * i + 2 * col;
                        let y = 5 + 2 * row + dy;
                        let start = 4 * (y * LABEL_W + x);
                        image[start..start + 8].fill(255);
                    }
                }
            }
        }
    }
    image
}

struct Frame<'a> {
    w: i32,
    h: i32,
    source: &'a [u8],
    background: Option<Vec<u8>>,
    display: Vec<u8>,
    rect: Bounds,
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
    fn new(
        w: i32,
        h: i32,
        source: &'a [u8],
        baseline: bool,
        log: &mut Value,
    ) -> Result<Self, Fail> {
        // Windows encodes client mouse coordinates as signed 16-bit words.
        // Capture already bounds the backing bytes. Check the view separately.
        if !(304..=32767).contains(&w)
            || !(32..=32767).contains(&h)
            || source.len() != w as usize * h as usize * 4
        {
            return Err("unsupported overlay size");
        }
        let mut display = Vec::new();
        display
            .try_reserve_exact(source.len())
            .map_err(|_| "overlay allocation")?;
        display.resize(source.len(), 0);
        darken(&mut display, source);
        log["dim_end"] = json!(tick());
        let background = if baseline {
            let mut copy = Vec::new();
            copy.try_reserve_exact(source.len())
                .map_err(|_| "background allocation")?;
            copy.extend_from_slice(&display);
            Some(copy)
        } else {
            None
        };
        let mut frame = Self {
            w,
            h,
            source,
            background,
            display,
            rect: [0; 4],
        };
        frame.stamp();
        Ok(frame)
    }

    fn stamp(&mut self) {
        let start = 8 * self.w as usize * 4 + 8 * 4;
        for (i, row) in label(self.rect)
            .as_chunks::<{ LABEL_W * 4 }>()
            .0
            .iter()
            .enumerate()
        {
            let offset = start + i * self.w as usize * 4;
            self.display[offset..offset + row.len()].copy_from_slice(row);
        }
    }

    fn update(&mut self, next: Bounds) {
        let offset = |x: i32, y: i32| (y as usize * self.w as usize + x as usize) * 4;
        if let Some(bg) = &self.background {
            self.display.copy_from_slice(bg);
        } else {
            // Only the old selection and the label differ from the dim image.
            let [l, t, r, b] = self.rect;
            for y in t..b {
                let row = offset(l, y)..offset(r, y);
                darken(&mut self.display[row.clone()], &self.source[row]);
            }
        }
        let [l, t, r, b] = next;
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
        self.rect = next;
        self.stamp();
    }
}

fn point(lp: LPARAM, w: i32, h: i32) -> (i32, i32) {
    // User32 supplied client coordinates have already subtracted d.x/d.y.
    let x = i32::from(lp as i16);
    let y = i32::from((lp >> 16) as i16);
    (x.clamp(0, w - 1), y.clamp(0, h - 1))
}

fn selection((x, y): (i32, i32), (u, v): (i32, i32)) -> Bounds {
    // Both endpoints are clipped to the checked physical client extent.
    [x.min(u), y.min(v), x.max(u) + 1, y.max(v) + 1]
}

fn nudge([l, t, r, b]: Bounds, key: usize, w: i32, h: i32) -> Bounds {
    match key as u16 {
        VK_LEFT if l > 0 => [l - 1, t, r - 1, b],
        VK_RIGHT if r < w => [l + 1, t, r + 1, b],
        VK_UP if t > 0 => [l, t - 1, r, b - 1],
        VK_DOWN if b < h => [l, t + 1, r, b + 1],
        _ => [l, t, r, b],
    }
}

pub fn select(
    d: &Desktop,
    f: &Frozen,
    baseline: bool,
    log: &mut Value,
) -> Result<Option<Bounds>, Fail> {
    log["dim_start"] = json!(tick());
    let mut frame = Frame::new(d.w, d.h, f.pixels(), baseline, log)?;
    log["window_start"] = json!(tick());
    let popup = Popup::open(d)?;
    log["window_end"] = json!(tick());
    let hwnd = popup.hwnd;

    // Prepare everything before exposing a brushless popup. Submit immediately
    // after show. No assumption that a visible scanout has occurred yet.
    log["show"] = json!(tick());
    // SAFETY: HWND belongs to this UI thread. Show uses the normal activation
    // rules and never attaches to another application's input queue.
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
    }
    let submit = tick();
    popup.present(&frame)?;
    log["returned"] = json!(tick());
    log["submit"] = json!(submit);
    // SAFETY: Try foreground activation once. SetFocus targets only the local
    // popup and only while our process is foreground. Fail closed on denial.
    unsafe {
        if GetForegroundWindow() != hwnd {
            SetForegroundWindow(hwnd);
        }
        if GetForegroundWindow() != hwnd {
            return Err("foreground denied");
        }
        if GetFocus() != hwnd {
            SetFocus(hwnd);
        }
        if GetFocus() != hwnd {
            return Err("focus denied");
        }
    }
    log["focused"] = json!(tick());
    let mut msg = MSG::default();
    let mut presents = 1u64;
    let mut paints = 0u64;
    let mut anchor = None;
    let outcome = loop {
        // SAFETY: Writable MSG on the sole window thread. Sent callbacks may
        // run here. A cancellation takes precedence over queued completion.
        let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        let received = tick();
        if result == -1 {
            return Err("message loop");
        }
        if result == 0 || CANCELLED.load(Ordering::Relaxed) {
            break None;
        }
        let current = frame.rect;
        let mut next = current;
        match msg.message {
            WM_LBUTTONDOWN => {
                if log["down"].is_null() {
                    log["down"] = json!(received);
                }
                // SAFETY: Start a drag only on this foreground popup.
                unsafe {
                    if GetForegroundWindow() != hwnd {
                        break None;
                    }
                    SetCapture(hwnd);
                    if GetCapture() != hwnd {
                        return Err("pointer capture");
                    }
                }
                let p = point(msg.lParam, d.w, d.h);
                anchor = Some(p);
                next = selection(p, p);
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
                            return Err("release capture");
                        }
                        log["up"] = json!(received);
                    } else if msg.wParam & 1 == 0 {
                        break None;
                    }
                }
                next = selection(start, point(msg.lParam, d.w, d.h));
            }
            LOST => {
                // SAFETY: Owner query on current UI thread after change.
                if anchor.is_some() && unsafe { GetCapture() } != hwnd {
                    break None;
                }
            }
            WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break None,
            WM_KEYDOWN if anchor.is_none() && current[2] != 0 => {
                if msg.wParam == VK_RETURN as usize {
                    // SAFETY: Require a live, focused foreground popup.
                    if unsafe { GetForegroundWindow() != hwnd || GetFocus() != hwnd } {
                        break None;
                    }
                    log["confirm"] = json!(received);
                    break Some(current);
                }
                next = nudge(current, msg.wParam, d.w, d.h);
            }
            WM_PAINT if msg.hwnd == hwnd => {
                // SAFETY: Null output RECT asks only whether repaint is due.
                if unsafe { GetUpdateRect(hwnd, null_mut(), 0) } != 0 {
                    popup.present(&frame)?;
                    presents += 1;
                    paints += 1;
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
            if log["updated"].is_null() {
                log["updated"] = json!(tick());
            }
            frame.update(next);
            popup.present(&frame)?;
            presents += 1;
            if log["first_change_return"].is_null() {
                log["first_change_return"] = json!(tick());
            }
        }
    };
    if outcome.is_none() {
        log["cancel"] = json!(tick());
    }
    log["presents"] = json!(presents);
    log["paints"] = json!(paints);
    drop(popup);
    drop(frame);
    log["closed"] = json!(tick());
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_endpoints_and_half_open_seam() {
        assert_eq!(point(-1, 3840, 1080), (0, 0));
        assert_eq!(point((1200 << 16) | 4096, 3840, 1080), (3839, 1079));
        assert_eq!(selection((1925, 20), (1910, 12)), [1910, 12, 1926, 21]);
        let edge = selection((3839, 1079), (3839, 1079));
        assert_eq!(edge, [3839, 1079, 3840, 1080]);
        assert_eq!(nudge(edge, VK_RIGHT as usize, 3840, 1080), edge);
    }

    #[test]
    fn optimized_surface_matches_baseline_without_touching_source() {
        let source = [51, 82, 255, 255].repeat(320 * 80);
        let mut full = Frame::new(320, 80, &source, true, &mut json!({})).unwrap();
        let mut dirty = Frame::new(320, 80, &source, false, &mut json!({})).unwrap();
        assert_eq!(dirty.display, full.display);
        for rect in [
            [0, 0, 320, 80],
            [2, 50, 3, 51],
            [0, 2, 20, 20],
            [30, 40, 40, 60],
        ] {
            full.update(rect);
            dirty.update(rect);
            assert_eq!(dirty.display, full.display);
        }
        let i = 4 * (45 * 320 + 35);
        assert_eq!(&dirty.display[i..i + 3], &[51, 82, 255]);
        assert_eq!(&dirty.display[..3], &[25, 41, 127]);
        assert_eq!(&source, &[51, 82, 255, 255].repeat(320 * 80));
        assert!(Frame::new(320, 80, &source[..100], false, &mut json!({})).is_err());
    }
}
