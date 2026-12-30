//! Four thin top-level windows avoid a desktop-sized offscreen surface.
//! They are independent of the strip so hiding the controls never hides the
//! recording boundary. The UI thread owns them for one acquisition only.
use super::*;

const LIVE: u32 = 0x4035de;
const PAUSED: u32 = 0x0096e6;

unsafe extern "system" fn edge(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    // SAFETY: this window contains no pointers. A single boolean determines
    // its paint color, and BeginPaint lends its DC until EndPaint.
    unsafe {
        match msg {
            WM_PAINT | WM_PRINTCLIENT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = if msg == WM_PAINT {
                    BeginPaint(h, &mut ps)
                } else {
                    GetClientRect(h, &mut ps.rcPaint);
                    wp as HDC
                };
                if !dc.is_null() {
                    let paused = GetWindowLongPtrW(h, GWLP_USERDATA) != 0;
                    let old = SetDCBrushColor(dc, if paused { PAUSED } else { LIVE });
                    FillRect(dc, &ps.rcPaint, GetStockObject(DC_BRUSH));
                    SetDCBrushColor(dc, old);
                }
                if msg == WM_PAINT {
                    EndPaint(h, &ps);
                }
                0
            }
            WM_ERASEBKGND => 1,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
            WM_NCHITTEST => -1, // HTTRANSPARENT, also WS_EX_TRANSPARENT across threads
            WM_CLOSE => 0,
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}

fn edges([l, t, r, b]: [i32; 4], stroke: i32) -> [[i32; 4]; 4] {
    let d = stroke.min((r - l) / 4).min((b - t) / 4);
    [
        [l, t, r, t + d],
        [l, b - d, r, b],
        [l, t + d, l + d, b - d],
        [r - d, t + d, r, b - d],
    ]
}

#[derive(Default)]
pub(in super::super) struct Outline {
    windows: [HWND; 4],
    paused: bool,
}

impl Outline {
    pub(in super::super) fn show(target: [i32; 4], fallback: u32) -> Option<Self> {
        Self::create(target, fallback, affinity)
    }

    #[cfg(test)]
    pub(in super::super) fn preview(target: [i32; 4], paused: bool) -> Option<Self> {
        // Standalone visual fixture only. No desktop acquisition is started.
        let mut outline = Self::create(target, 96, |_| true)?;
        outline.paused(paused);
        Some(outline)
    }

    fn create(target: [i32; 4], fallback: u32, prepare: fn(HWND) -> bool) -> Option<Self> {
        let mut outline = Self::default();
        let class = w!("KirizenRecorderEdge");
        // SAFETY: the recorder owns this private class. No stack pointers
        // are retained, and Drop cleans up partial creation on any error.
        unsafe {
            let instance = GetModuleHandleW(null_mut());
            let wc = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(edge),
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return None;
            }
            // The panel may be on another monitor. Keep the four corners
            // joined in physical coordinates even across a mixed-DPI seam.
            let [left, top, right, bottom] = target;
            let monitor = MonitorFromRect(
                &RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let (mut dpi, mut vertical) = (0, 0);
            if monitor.is_null()
                || GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) < 0
            {
                dpi = fallback;
            }
            let bounds = edges(target, scale(2, dpi.clamp(96, 480)));
            for (window, [l, t, r, b]) in outline.windows.iter_mut().zip(bounds) {
                if l >= r || t >= b {
                    return None;
                }
                *window = CreateWindowExW(
                    WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE
                        | WS_EX_TOPMOST
                        | WS_EX_LAYERED
                        | WS_EX_TRANSPARENT,
                    class,
                    null_mut(),
                    WS_POPUP,
                    l,
                    t,
                    r - l,
                    b - t,
                    null_mut(),
                    null_mut(),
                    instance,
                    null_mut(),
                );
                if window.is_null() || SetLayeredWindowAttributes(*window, 0, 225, LWA_ALPHA) == 0 {
                    return None;
                }
                ShowWindow(*window, SW_SHOWNOACTIVATE);
                if !prepare(*window) {
                    return None;
                }
                UpdateWindow(*window);
            }
            // Commit the exclusions before the first desktop acquisition.
            (DwmFlush() >= 0).then_some(outline)
        }
    }

    pub(in super::super) fn paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        for &h in &self.windows {
            // SAFETY: retained HWNDs are private to the UI thread. Only this
            // state transition invalidates the static edges.
            unsafe {
                SetWindowLongPtrW(h, GWLP_USERDATA, paused as _);
                InvalidateRect(h, null_mut(), 0);
            }
        }
    }
}

impl Drop for Outline {
    fn drop(&mut self) {
        for &h in &self.windows {
            if !h.is_null() {
                // SAFETY: created and destroyed exactly once on this thread.
                unsafe { DestroyWindow(h) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_is_continuous_across_a_negative_origin_seam() {
        for dpi in [96, 144, 192] {
            let d = scale(2, dpi);
            let area = [-800, -100, 800, 700];
            let border = edges(area, d);
            assert_eq!(border[0], [-800, -100, 800, -100 + d]);
            assert_eq!(border[3], [800 - d, -100 + d, 800, 700 - d]);
            let pixels = border
                .iter()
                .map(|[l, t, r, b]| (r - l) * (b - t))
                .sum::<i32>();
            assert_eq!(pixels, 1600 * 800 - (1600 - 2 * d) * (800 - 2 * d));
        }
    }
}
