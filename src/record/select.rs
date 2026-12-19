//! Live input surface only. Uniform nonzero opacity keeps every pixel clickable
//! without copying the desktop or punching a hole through to other windows.
use kirizen::{locale::tr, windows::Desktop};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const CLASS: PCWSTR = w!("KirizenRecordingRegion");
const MIN: i32 = 16;
const HELP: (&str, &str) = (
    "Drag to select · Arrows move · Shift resizes · Ctrl speeds up · Enter selects · Esc cancels",
    "Выделите мышью · Стрелки сдвигают · Shift меняет размер · Ctrl ускоряет · Enter выбирает · Esc отменяет",
);

fn failed() -> String {
    tr((
        "Could not select the recording area. Check your displays and try again.",
        "Не удалось выбрать область записи. Проверьте экраны и повторите попытку.",
    ))
    .into()
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Stateless callback, no Rust pointers or allocations. Mark loss
    // synchronously before waking the modal loop, even inside GetMessage.
    unsafe {
        match msg {
            WM_PAINT => 0, // The loop owns the preview and validates it.
            WM_ERASEBKGND => 1,
            WM_KILLFOCUS | WM_CANCELMODE | WM_CAPTURECHANGED | WM_DISPLAYCHANGE | WM_DPICHANGED
            | WM_CLOSE => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
                PostMessageW(hwnd, WM_NULL, 0, 0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

struct Popup {
    instance: HINSTANCE,
    hwnd: HWND,
    font: HFONT,
}

impl Popup {
    fn open(desktop: &Desktop) -> Result<Self, String> {
        let (x, y) = desktop.origin();
        let width = desktop.layout().width() as i32;
        let height = desktop.layout().height() as i32;
        let title: Vec<_> = tr(HELP).encode_utf16().chain([0]).collect();
        // SAFETY: The recorder sets PMv2 before creating any windows. Static
        // callback and class name, synchronous title and DWM argument copies.
        // This thread owns the class, popup and font through Drop, including
        // partial creation. The module and system cursor are borrowed.
        unsafe {
            let instance = GetModuleHandleW(null());
            let cursor = LoadCursorW(null_mut(), IDC_CROSS);
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: CLASS,
                ..Default::default()
            };
            if instance.is_null() || cursor.is_null() || RegisterClassW(&class) == 0 {
                return Err(failed());
            }
            let mut popup = Self {
                instance,
                hwnd: CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    CLASS,
                    title.as_ptr(),
                    WS_POPUP,
                    x,
                    y,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                ),
                font: null_mut(),
            };
            let hwnd = popup.hwnd;
            let mut area = RECT::default();
            if hwnd.is_null()
                || SetLayeredWindowAttributes(hwnd, 0, 148, LWA_ALPHA) == 0
                || GetWindowRect(hwnd, &mut area) == 0
                || (area.left, area.top, area.right, area.bottom) != (x, y, x + width, y + height)
            {
                return Err(failed());
            }
            for (key, value) in [
                (DWMWA_TRANSITIONS_FORCEDISABLED, 1i32),
                (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND),
            ] {
                if DwmSetWindowAttribute(hwnd, key as u32, std::ptr::from_ref(&value).cast(), 4) < 0
                {
                    return Err(failed());
                }
            }
            let dpi = GetDpiForWindow(hwnd);
            popup.font = CreateFontW(
                -(16 * dpi as i32 / 96),
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                ANTIALIASED_QUALITY.into(),
                0,
                w!("Segoe UI"),
            );
            if dpi == 0 || popup.font.is_null() {
                return Err(failed());
            }
            ShowWindow(hwnd, SW_SHOW);
            if GetForegroundWindow() != hwnd {
                SetForegroundWindow(hwnd);
            }
            if GetForegroundWindow() != hwnd {
                return Err(failed());
            }
            SetFocus(hwnd);
            Ok(popup)
        }
    }

    fn close(&mut self) -> Result<(), String> {
        // SAFETY: Only this UI thread owns these handles. EndPaint has
        // released any font selections. Release only this popup's capture.
        unsafe {
            if !self.hwnd.is_null() {
                if GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
                if DestroyWindow(self.hwnd) == 0 {
                    return Err(failed());
                }
                self.hwnd = null_mut();
            }
            if !self.font.is_null() {
                if DeleteObject(self.font) == 0 {
                    return Err(failed());
                }
                self.font = null_mut();
            }
            if !self.instance.is_null() {
                if UnregisterClassW(CLASS, self.instance) == 0 {
                    return Err(failed());
                }
                self.instance = null_mut();
            }
        }
        Ok(())
    }

    fn paint(&self, desktop: &Desktop, selection: Option<RECT>) -> Result<(), String> {
        let text = match selection {
            Some(r) => format!(
                "{} × {}     {}",
                r.right - r.left,
                r.bottom - r.top,
                tr(HELP)
            ),
            None => format!("16 × 16 +     {}", tr(HELP)),
        };
        let label: Vec<_> = text.encode_utf16().collect();
        let (x, y) = desktop.origin();
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: Painting this UI thread's popup only. The temporary common
        // DC clips all drawing to the update region. Stock brushes are borrowed.
        // DrawText receives the exact UTF-16 length without DT_MODIFYSTRING.
        unsafe {
            let dc = BeginPaint(self.hwnd, &mut ps);
            if dc.is_null() {
                return Err(failed());
            }
            let old = SelectObject(dc, self.font);
            let mut ok = !old.is_null()
                && FillRect(dc, &ps.rcPaint, GetStockObject(BLACK_BRUSH)) != 0
                && SetTextColor(dc, 0xffffff) != CLR_INVALID
                && SetBkMode(dc, TRANSPARENT as i32) != 0;
            if let Some(mut r) = selection {
                for _ in 0..3 {
                    ok &= FrameRect(dc, &r, GetStockObject(WHITE_BRUSH)) != 0;
                    if r.right - r.left <= 2 || r.bottom - r.top <= 2 {
                        break;
                    }
                    InflateRect(&mut r, -1, -1);
                }
            }
            let pad = (12 * GetDpiForWindow(self.hwnd) as i32 / 96).max(1);
            for output in desktop.outputs() {
                let [l, t, r, b] = output.bounds;
                let mut strip = RECT {
                    left: l - x + pad,
                    right: r - x - pad,
                    top: t - y + pad,
                    bottom: b - y - pad,
                };
                if selection.is_some_and(|s| {
                    s.top < strip.top + 6 * pad && s.bottom < strip.bottom - 6 * pad
                }) {
                    strip.top = strip.bottom - 6 * pad;
                }
                ok &= DrawTextW(
                    dc,
                    label.as_ptr(),
                    label.len() as i32,
                    &mut strip,
                    DT_CENTER | DT_NOPREFIX | DT_WORDBREAK,
                ) != 0;
            }
            if !old.is_null() {
                SelectObject(dc, old);
            }
            if EndPaint(self.hwnd, &ps) == 0 || !ok {
                return Err(failed());
            }
        }
        Ok(())
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn drag((x, y): (i32, i32), (u, v): (i32, i32)) -> RECT {
    RECT {
        left: x.min(u),
        top: y.min(v),
        right: x.max(u) + 1,
        bottom: y.max(v) + 1,
    }
}

fn physical(r: RECT, (x, y): (i32, i32)) -> Result<[i32; 4], String> {
    if r.right - r.left < MIN || r.bottom - r.top < MIN {
        return Err(tr((
            "Select an area of at least 16 × 16 pixels.",
            "Выберите область не меньше 16 × 16 пикселей.",
        ))
        .into());
    }
    Ok([x + r.left, y + r.top, x + r.right, y + r.bottom])
}

fn adjust(start: &mut i32, end: &mut i32, limit: i32, delta: i32, resize: bool) {
    if resize {
        *end = (*end + delta).clamp(*start + MIN, limit);
    } else {
        let shift = delta.clamp(-*start, limit - *end);
        *start += shift;
        *end += shift;
    }
}

/// Run on the recorder UI thread with the controller hidden, before acquisition.
pub fn pick(desktop: &Desktop) -> Result<Option<[i32; 4]>, String> {
    let w = desktop.layout().width() as i32;
    let h = desktop.layout().height() as i32;
    if w < MIN || h < MIN {
        return Err(failed());
    }
    let point = |lp: LPARAM| {
        (
            (lp as i16 as i32).clamp(0, w - 1),
            ((lp >> 16) as i16 as i32).clamp(0, h - 1),
        )
    };
    let mut popup = Popup::open(desktop)?;
    let hwnd = popup.hwnd;
    // SAFETY: Invalidate the entire live popup for its first paint before
    // accepting input. Subsequent paints wait for changes or exposure.
    if unsafe { InvalidateRect(hwnd, null(), 0) } == 0 {
        return Err(failed());
    }
    popup.paint(desktop, None)?;
    let mut anchor = None;
    let mut selection = None;
    let mut msg = MSG::default();
    let picked = loop {
        // SAFETY: The thread owns this live window and writable message.
        // Filter for this popup to avoid reentering the hidden controller.
        // Recheck synchronous loss before accepting any queued input.
        unsafe {
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 || GetFocus() != hwnd {
                break None;
            }
            let result = GetMessageW(&mut msg, hwnd, 0, 0);
            if result < 0 {
                return Err(failed());
            }
            if result == 0
                || GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0
                || GetForegroundWindow() != hwnd
                || GetFocus() != hwnd
                || (anchor.is_some() && GetCapture() != hwnd)
            {
                break None;
            }
            let key = msg.wParam as u16;
            match msg.message {
                WM_PAINT => {
                    popup.paint(desktop, selection)?;
                    continue;
                }
                WM_RBUTTONDOWN => break None,
                WM_KEYDOWN if key == VK_ESCAPE => break None,
                WM_LBUTTONDOWN if anchor.is_none() => {
                    SetCapture(hwnd);
                    if GetCapture() != hwnd {
                        return Err(failed());
                    }
                    let p = point(msg.lParam);
                    anchor = Some(p);
                    selection = Some(drag(p, p));
                }
                WM_MOUSEMOVE | WM_LBUTTONUP => {
                    let Some(start) = anchor else { continue };
                    selection = Some(drag(start, point(msg.lParam)));
                    if msg.message == WM_LBUTTONUP {
                        break selection;
                    }
                }
                WM_KEYDOWN if anchor.is_none() => {
                    if key == VK_RETURN && selection.is_some() {
                        break selection;
                    }
                    let step = if GetKeyState(VK_CONTROL.into()) < 0 {
                        10
                    } else {
                        1
                    };
                    let resize = GetKeyState(VK_SHIFT.into()) < 0;
                    let delta = match key {
                        VK_LEFT | VK_UP => -step,
                        VK_RIGHT | VK_DOWN => step,
                        _ => continue,
                    };
                    let x = (w - MIN) / 2;
                    let y = (h - MIN) / 2;
                    let r = selection.get_or_insert(drag((x, y), (x + MIN - 1, y + MIN - 1)));
                    if matches!(key, VK_LEFT | VK_RIGHT) {
                        adjust(&mut r.left, &mut r.right, w, delta, resize);
                    } else {
                        adjust(&mut r.top, &mut r.bottom, h, delta, resize);
                    }
                }
                _ => {
                    DispatchMessageW(&msg);
                    continue;
                }
            }
            if InvalidateRect(hwnd, null(), 0) == 0 {
                return Err(failed());
            }
        }
    };
    popup.close()?;
    picked.map(|r| physical(r, desktop.origin())).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_drag_across_negative_seam_includes_both_endpoints() {
        let origin = (-1920, -100);
        assert_eq!(
            physical(drag((1927, 115), (1912, 100)), origin).unwrap(),
            [-8, 0, 8, 16]
        );
        assert!(physical(drag((0, 0), (14, 99)), origin).is_err());
        assert!(physical(drag((15, 14), (0, 0)), origin).is_err());
    }

    #[test]
    fn keyboard_stays_inside_and_respects_minimum() {
        let (mut l, mut r) = (2, 18);
        adjust(&mut l, &mut r, 20, -10, false);
        assert_eq!((l, r), (0, 16));
        adjust(&mut l, &mut r, 20, 10, true);
        assert_eq!((l, r), (0, 20));
        adjust(&mut l, &mut r, 20, -10, true);
        adjust(&mut l, &mut r, 20, 10, false);
        assert_eq!((l, r), (4, 20));
    }
}
