//! Cancellable foreground countdown. It ends before desktop acquisition.
use kirizen::locale::{key, tr};
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::DwmFlush,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::*},
    },
    core::w,
};

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: no Rust state in the callback. Defer destruction until the loop exits.
    unsafe {
        if msg == WM_CLOSE || msg == WM_COMMAND {
            PostMessageW(hwnd, WM_APP, 0, 0);
            return 0;
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
pub fn wait(seconds: u8) -> Result<bool, ()> {
    // SAFETY: all windows belong to the calling thread. Titles are copied,
    // handles expire before this request proceeds. No retained Rust pointers.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("KirizenDelay"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("Kirizen"),
            WS_POPUP | WS_BORDER,
            (GetSystemMetrics(SM_CXSCREEN) - 320) / 2,
            48,
            320,
            58,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(());
        }
        let button = CreateWindowExW(
            0,
            w!("BUTTON"),
            null(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            318,
            56,
            hwnd,
            null_mut(),
            class.hInstance,
            null(),
        );
        let outcome = (|| {
            if button.is_null() {
                return Err(());
            }
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            let until = Instant::now() + Duration::from_secs(seconds.into());
            loop {
                let left = until.saturating_duration_since(Instant::now()).as_millis() as u32;
                if left == 0 {
                    return Ok(true);
                }
                let sec = left.div_ceil(1000);
                let label: Vec<_> = format!("{}  {}  ·  Esc", tr(key::WAIT), sec)
                    .encode_utf16()
                    .chain([0])
                    .collect();
                SetWindowTextW(button, label.as_ptr());
                let mut m = MSG::default();
                loop {
                    let remain = until.saturating_duration_since(Instant::now()).as_millis() as u32;
                    if remain <= 1000 * (sec - 1) {
                        break;
                    }
                    let timeout = remain - 1000 * (sec - 1);
                    match MsgWaitForMultipleObjectsEx(
                        0,
                        null(),
                        timeout,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    ) {
                        WAIT_TIMEOUT => break,
                        WAIT_FAILED => return Err(()),
                        _ => {}
                    }
                    if PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if m.message == WM_QUIT
                            || (m.message == WM_APP && m.hwnd == hwnd)
                            || (m.message == WM_KEYDOWN && m.wParam == VK_ESCAPE as usize)
                        {
                            return Ok(false);
                        }
                        DispatchMessageW(&m);
                    }
                }
            }
        })();
        if DestroyWindow(hwnd) == 0 || (outcome == Ok(true) && DwmFlush() < 0) {
            return Err(());
        }
        outcome
    }
}
