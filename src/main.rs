//! Direct launch and hotkey requests run the same single capture session.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

mod overlay;
mod session;
mod timing;
mod ui;

use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    process::ExitCode,
};
use timing::mark;
use ui::{error, tr};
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
        error(tr(
            "Cannot start a capture session. Check whether Kirizen is already running.",
            "Не удалось начать захват. Проверьте, не запущен ли уже Kirizen.",
        ));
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
        error(tr(
            "Cannot read physical display coordinates. Check your display configuration.",
            "Не удалось определить физические координаты. Проверьте настройки дисплеев.",
        ));
        return ExitCode::FAILURE;
    }
    if session::run() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    mark("main");
    let result = request();
    mark("exit");
    result
}
