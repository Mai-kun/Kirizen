//! Optional post-output feedback. No crop, filename or clipboard data enters
//! the notice. Failure to show it cannot change the completed output result.
use crate::tr;
use kirizen::locale::key;
use kirizen::{
    config::Settings,
    theme::{Palette, palette},
};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Diagnostics::Debug::MessageBeep, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::w,
};

thread_local! {
    static COLORS: Cell<Option<Palette>> = const { Cell::new(None) };
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: this window is thread-owned. Callbacks retain no application
    // pointers. The DC and its stock brush are borrowed until EndPaint. The
    // font is selected only into this transient common DC and released last.
    unsafe {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_ERASEBKGND => 1,
            id if id == WM_APP + 42 => DefWindowProcW(hwnd, WM_CLOSE, 0, 0),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                if !dc.is_null()
                    && let Some(colors) = COLORS.get()
                {
                    let mut area = RECT::default();
                    GetClientRect(hwnd, &mut area);
                    let brush = GetStockObject(DC_BRUSH);
                    SetDCBrushColor(dc, colors.surface);
                    FillRect(dc, &area, brush);
                    SetDCBrushColor(dc, colors.accent);
                    FrameRect(dc, &area, brush);
                    let font = CreateFontW(
                        -area.bottom / 3,
                        0,
                        0,
                        0,
                        FW_MEDIUM as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        0,
                        0,
                        CLEARTYPE_QUALITY as u32,
                        0,
                        w!("Segoe UI"),
                    );
                    if !font.is_null() {
                        SelectObject(dc, font);
                    }
                    let mut title = [0u16; 128];
                    let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
                    SetTextColor(dc, colors.text);
                    SetBkMode(dc, TRANSPARENT as i32);
                    DrawTextW(
                        dc,
                        title.as_ptr(),
                        len,
                        &mut area,
                        DT_NOPREFIX | DT_SINGLELINE | DT_CENTER | DT_VCENTER,
                    );
                    EndPaint(hwnd, &paint);
                    if !font.is_null() {
                        DeleteObject(font);
                    }
                } else {
                    EndPaint(hwnd, &paint);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn notice(text: &str, colors: Palette) {
    let title: Vec<_> = text.encode_utf16().chain([0]).collect();
    // SAFETY: register one process-local class in this one-request worker.
    // The title is copied during creation. Monitor information and all message
    // buffers are local. Only this GUI thread can destroy the popup. WM_CLOSE
    // uses DefWindowProc, so recheck the handle before timeout cleanup.
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("KirizenNotice"),
            lpfnWndProc: Some(procedure),
            ..Default::default()
        };
        let mut point = POINT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorPos(&mut point) == 0
            || GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut info) == 0
            || RegisterClassW(&class) == 0
        {
            return;
        }
        COLORS.set(Some(colors));
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            class.lpszClassName,
            title.as_ptr(),
            WS_POPUP,
            point.x,
            point.y,
            1,
            1,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if !hwnd.is_null() {
            // Suppress the notice if Windows cannot exclude this window
            // from an immediate follow-up capture.
            let dpi = GetDpiForWindow(hwnd).clamp(96, 480) as i32;
            let width = 360 * dpi / 96;
            let height = 48 * dpi / 96;
            let gap = 16 * dpi / 96;
            if SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) != 0
                && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0
                && SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    info.rcWork.right - width - gap,
                    info.rcWork.bottom - height - gap,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ) != 0
            {
                UpdateWindow(hwnd);
                let end = Instant::now() + Duration::from_secs(1);
                while IsWindow(hwnd) != 0 {
                    let remaining =
                        end.saturating_duration_since(Instant::now()).as_millis() as u32;
                    if remaining == 0
                        || MsgWaitForMultipleObjectsEx(
                            0,
                            null(),
                            remaining,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        ) != WAIT_OBJECT_0
                    {
                        break;
                    }
                    let mut msg = MSG::default();
                    if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == WM_QUIT {
                            break;
                        }
                        DispatchMessageW(&msg);
                    }
                }
            }
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }
        COLORS.set(None);
        UnregisterClassW(class.lpszClassName, class.hInstance);
    }
}

pub(crate) fn success(settings: &Settings, copied: bool, saved: bool) {
    if !copied && !saved {
        return;
    }
    if settings.sound {
        // SAFETY: asynchronous system sound request. No audio buffers retained.
        unsafe {
            MessageBeep(MB_OK);
        }
    }
    if settings.notifications {
        let text = match (copied, saved) {
            (true, true) => tr(key::COPIED_AND_SAVED_AS_PNG),
            (true, false) => tr(key::IMAGE_COPIED_LABEL),
            _ => tr(key::PNG_SAVED_LABEL),
        };
        notice(text, palette(settings.theme, settings.accent));
    }
}
