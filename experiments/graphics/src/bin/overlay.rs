//! P1-D only. A fixed-size popup over synthetic pixels, never a capture client.
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[path = "../overlay/flip.rs"]
mod flip;
#[path = "../overlay/pixels.rs"]
mod pixels;

use flip::Flip;
use kirizen_graphics::{scene, tick};
use pixels::{Bounds, Dib, LABEL, dim, label, move_right, selection};
use serde_json::{Value, json};
use std::io::{self, Write};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{VK_ESCAPE, VK_RIGHT},
            WindowsAndMessaging::*,
        },
    },
    core::{Error, Result, w},
};

fn emit(event: Value) -> Result<()> {
    let mut pipe = io::stdout().lock();
    writeln!(pipe, "{event}")
        .and_then(|_| pipe.flush())
        .map_err(|_| Error::new(E_FAIL, "observer disconnected"))
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Stateless callback, no Rust references or panicking operations
    // cross the ABI. Dispatch default messages only with their original data.
    unsafe {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_CLOSE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                PostQuitMessage(1);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

struct Popup {
    hwnd: HWND,
    instance: HINSTANCE,
}

const CLASS: windows::core::PCWSTR = w!("Kirizen.P1D");

impl Popup {
    fn open(x: i32, y: i32, w: u32, h: u32) -> Result<Self> {
        // SAFETY: One registered class per probe. Its procedure and static
        // string live for the process. Class has no background brush. Window
        // creation, dispatch, validation and destruction share one thread.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(procedure),
                lpszClassName: CLASS,
                hCursor: LoadCursorW(None, IDC_CROSS)?,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_thread());
            }
            let mut window = Self {
                hwnd: HWND::default(),
                instance,
            };
            window.hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS,
                CLASS,
                WS_POPUP,
                x,
                y,
                w as i32,
                h as i32,
                None,
                None,
                Some(instance),
                None,
            )?;
            // Both attributes are per-window 32-bit values. DWM copies each
            // synchronously before its stack slot goes out of scope.
            for (key, value) in [
                (DWMWA_TRANSITIONS_FORCEDISABLED, 1i32),
                (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0),
            ] {
                DwmSetWindowAttribute(
                    window.hwnd,
                    key,
                    std::ptr::from_ref(&value).cast(),
                    size_of::<i32>() as u32,
                )?;
            }
            let mut r = RECT::default();
            GetWindowRect(window.hwnd, &mut r)?;
            if r.left != x
                || r.top != y
                || r.right - r.left != w as i32
                || r.bottom - r.top != h as i32
            {
                return Err(Error::new(E_FAIL, "window placement changed"));
            }
            Ok(window)
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: Only the creating thread owns this HWND and class. Failed
        // creation still needs class cleanup. Graphics objects have dropped.
        unsafe {
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
            let _ = UnregisterClassW(CLASS, Some(self.instance));
        }
    }
}

enum Surface {
    Cpu(Dib),
    Gpu(Flip),
}

impl Surface {
    fn compose(&mut self, r: Bounds) {
        let text = label(r);
        match self {
            Self::Cpu(dib) => dib.compose(r, &text),
            Self::Gpu(flip) => flip.compose(r, &text),
        }
    }

    fn present(&self, hwnd: HWND) -> Result<()> {
        let dib = match self {
            Self::Cpu(dib) => dib,
            Self::Gpu(flip) => return flip.present(),
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: dib.width as i32,
                biHeight: -(dib.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: One tightly packed top-down 32-bit image, full rows and
        // dimensions fixed at allocation. The window DC is borrowed only here
        // and released on the same thread, including on drawing failure.
        unsafe {
            let dc = GetDC(Some(hwnd));
            if dc.is_invalid() {
                return Err(Error::new(E_FAIL, "GetDC"));
            }
            let rows = SetDIBitsToDevice(
                dc,
                0,
                0,
                dib.width,
                dib.height,
                0,
                0,
                0,
                dib.height,
                dib.buffer.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
            let flushed = GdiFlush();
            let released = ReleaseDC(Some(hwnd), dc);
            if rows != dib.height as i32 || !flushed.as_bool() || released != 1 {
                return Err(Error::new(E_FAIL, format!("DIB lines {rows}")));
            }
        }
        Ok(())
    }
}

fn point(lp: LPARAM, width: u32, height: u32) -> (u32, u32) {
    let clamp = |n: isize, bound: u32| (n as i16 as i32).clamp(0, bound as i32 - 1) as u32;
    (clamp(lp.0, width), clamp(lp.0 >> 16, height))
}

fn run(log: &mut Value) -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 6 || !matches!(args[0].as_str(), "dib" | "flip") {
        return Err(Error::new(E_INVALIDARG, "expected backend x y w h index"));
    }
    let number = |i: usize| {
        args[i]
            .parse::<i32>()
            .map_err(|_| Error::from(E_INVALIDARG))
    };
    let (x, y, w, h, index) = (
        number(1)?,
        number(2)?,
        number(3)? as u32,
        number(4)? as u32,
        number(5)?,
    );
    if !(LABEL[2]..=8192).contains(&w) || !(LABEL[3]..=4320).contains(&h) || index < 0 {
        return Err(Error::new(E_INVALIDARG, "invalid scene bounds"));
    }
    // SAFETY: Process-local DPI mode before registering any window class.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    log["image_start"] = json!(tick());
    let source = scene(w, h, index as u32);
    log["image_end"] = json!(tick());
    let dimmed = dim(&source);
    log["dim_end"] = json!(tick());
    log["window_start"] = json!(tick());
    let window = Popup::open(x, y, w, h)?;
    let hwnd = window.hwnd;
    log["window_end"] = json!(tick());
    let mut surface = if args[0] == "dib" {
        Surface::Cpu(Dib {
            width: w,
            height: h,
            buffer: vec![0; source.len()],
            source,
            dimmed,
        })
    } else {
        let flip = Flip::new(hwnd, w, h, &source, &dimmed, log)?;
        drop((source, dimmed));
        Surface::Gpu(flip)
    };
    let mut rect = [0; 4];
    let mut anchor = None;
    log["compose_start"] = json!(tick());
    surface.compose(rect);
    log["show_start"] = json!(tick());
    // SAFETY: Initialized opaque frame and valid HWND. Show only after all
    // expensive preparation. Preserve the foreground application during tests.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    let shown = tick();
    let submit = tick();
    surface.present(hwnd)?;
    let returned = tick();
    // SAFETY: The first submission covers the entire stable client area.
    unsafe { ValidateRect(Some(hwnd), None).ok()? };
    let mut presents = 1u32;
    let mut paints = 0u32;
    log["show_end"] = json!(shown);
    log["hwnd"] = json!(hwnd.0 as usize);
    log["submit"] = json!(submit);
    log["returned"] = json!(returned);
    log["rect"] = json!(rect);
    log["presents"] = json!(presents);
    log["event"] = json!("ready");
    emit(log.take())?;

    let mut msg = MSG::default();
    let cancelled = loop {
        // SAFETY: MSG storage is local, fully writable and used on this UI thread.
        let result = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
        let received = tick();
        if result == -1 {
            return Err(Error::from_thread());
        }
        if result == 0 {
            return Err(Error::new(E_FAIL, "window closed or display changed"));
        }
        let previous = rect;
        match msg.message {
            m if m == WM_APP + 42 => {
                emit(json!({"event": "idle", "presents": presents, "paints": paints}))?;
                continue;
            }
            WM_LBUTTONDOWN => {
                let p = point(msg.lParam, w, h);
                anchor = Some(p);
                rect = selection(p, p);
            }
            WM_MOUSEMOVE | WM_LBUTTONUP => {
                let Some(start) = anchor else { continue };
                if msg.message == WM_MOUSEMOVE && msg.wParam.0 & 1 == 0 {
                    continue;
                }
                rect = selection(start, point(msg.lParam, w, h));
                if msg.message == WM_LBUTTONUP {
                    anchor = None;
                }
            }
            WM_KEYDOWN if msg.wParam.0 == VK_RIGHT.0 as usize => rect = move_right(rect, w),
            WM_KEYDOWN if msg.wParam.0 == VK_ESCAPE.0 as usize => break received,
            WM_PAINT if msg.hwnd == hwnd => {
                // SAFETY: Respond only to a real invalidation of this window.
                // Present covers the entire fixed surface. Never self-invalidate.
                if unsafe { GetUpdateRect(hwnd, None, false) }.as_bool() {
                    surface.compose(rect);
                    surface.present(hwnd)?;
                    presents += 1;
                    paints += 1;
                }
                // SAFETY: The current pixels now cover the update region.
                unsafe { ValidateRect(Some(hwnd), None).ok()? };
                continue;
            }
            _ => {
                // SAFETY: Pass the untouched message to its owning procedure.
                unsafe {
                    DispatchMessageW(&msg);
                }
                continue;
            }
        }
        let updated = tick();
        let stamps = if rect != previous {
            surface.compose(rect);
            let submit = tick();
            surface.present(hwnd)?;
            let returned = tick();
            presents += 1;
            (Some(submit), Some(returned))
        } else {
            (None, None)
        };
        emit(json!({
            "event": "frame", "received": received, "updated": updated,
            "submit": stamps.0, "returned": stamps.1, "changed": rect != previous,
            "rect": rect, "presents": presents, "paints": paints,
        }))?;
    };
    let cleanup = tick();
    drop(surface);
    drop(window);
    let ended = tick();
    emit(json!({
        "event": "exit", "received": cancelled, "cleanup_start": cleanup,
        "cleanup_end": ended, "presents": presents, "paints": paints,
    }))
}

fn main() -> std::process::ExitCode {
    let main = tick();
    let mut log = json!({"main": main, "pid": std::process::id()});
    match run(&mut log) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let _ = emit(json!({
                "event": "error", "hr": error.code().0, "stage": log,
                "cleanup_end": tick(),
            }));
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_message_coordinates_clip_to_client() {
        assert_eq!(point(LPARAM((1079 << 16) | 3841), 3840, 1080), (3839, 1079));
        assert_eq!(point(LPARAM(-1), 3840, 1080), (0, 0));
    }
}
