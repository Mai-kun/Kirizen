//! Direct launch and hotkey requests run the same single capture session.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

mod feedback;
mod overlay;
mod session;
mod timing;

use kirizen::config;
use kirizen::locale::key;
use kirizen::locale::{error, set_language, tr};
use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    process::ExitCode,
};
use timing::mark;
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
        UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
    },
    core::w,
};

fn request() -> ExitCode {
    // SAFETY: default security, fixed session-local name, no ownership wait.
    // A name collision can deny launch. This guard never authenticates a peer.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, w!("Local\\KirizenCapture_v1")) };
    // SAFETY: read the calling thread's last error immediately after creation.
    let status = unsafe { GetLastError() };
    if handle.is_null() {
        error(tr(key::CANNOT_START_A_CAPTURE_SESSION));
        return ExitCode::FAILURE;
    }
    // SAFETY: one new, valid handle, even on an existing mutex. Keep its name
    // pinned through selection, any output dialog and resource teardown.
    let _guard = unsafe { OwnedHandle::from_raw_handle(handle) };
    if status == ERROR_ALREADY_EXISTS {
        return ExitCode::from(2);
    }

    // SAFETY: valid DPI context, local to this dedicated request thread until
    // it exits. No window creation or coordinate access precedes this call.
    if unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.is_null()
    {
        error(tr(key::CANNOT_READ_PHYSICAL_DISPLAY_COORDINATES));
        return ExitCode::FAILURE;
    }
    let Ok(settings) = config::load() else {
        error(tr(key::CANNOT_READ_SETTINGS_OPEN_KIRIZEN));
        return ExitCode::FAILURE;
    };
    set_language(settings.language);
    // SAFETY: private pointer-free dismissal only, never close an output dialog.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let old = FindWindowW(w!("KirizenNotice"), std::ptr::null());
        if !old.is_null() {
            PostMessageW(old, WM_APP + 42, 0, 0);
        }
    }
    let (ok, copied, saved) = session::run(&settings);
    drop(_guard);
    if copied || saved {
        feedback::success(&settings, copied, saved);
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    mark("main");
    set_language(config::Language::System);
    let result = request();
    mark("exit");
    result
}
