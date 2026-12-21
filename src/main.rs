//! Direct launch and hotkey requests run the same single capture session.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

mod browser;
mod codecs;
mod color;
mod delay;
mod editor;
mod feedback;
mod history;
mod lasso;
mod modes;
mod ocr;
mod overlay;
mod previous;
mod redact;
mod scroll;
mod session;
mod stitch;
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
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if let Some(ref arg) = command
        && !(arg == "--open" && args.len() <= 1 || arg == "--history" && args.len() == 0)
    {
        error(tr(key::BAD_PNG));
        return ExitCode::FAILURE;
    }
    // SAFETY: valid DPI context, local to this dedicated request thread until
    // it exits. No window creation or coordinate access precedes this call.
    if unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.is_null()
    {
        error(tr(key::CANNOT_READ_PHYSICAL_DISPLAY_COORDINATES));
        return ExitCode::FAILURE;
    }
    mark("settings");
    let Ok(settings) = config::load() else {
        error(tr(key::CANNOT_READ_SETTINGS_OPEN_KIRIZEN));
        return ExitCode::FAILURE;
    };
    mark("configured");
    set_language(settings.language);
    if command.as_deref() == Some(std::ffi::OsStr::new("--history")) {
        return match browser::show(&settings).and_then(|choice| match choice {
            Some(image) => editor::run(&settings, image, false).map_err(|_| tr(key::EDIT_FAILED)),
            None => Ok(()),
        }) {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                error(reason);
                ExitCode::FAILURE
            }
        };
    }
    if command.is_some() {
        let path = match args.next() {
            Some(path) => Ok(Some(std::path::PathBuf::from(path))),
            None => session::picker(true),
        };
        return match path.and_then(|path| {
            path.map(|p| kirizen::input::open(&p).map_err(|_| ()))
                .transpose()
        }) {
            Ok(None) => ExitCode::SUCCESS,
            Ok(Some(image)) => {
                if editor::run(&settings, image, false).is_ok() {
                    ExitCode::SUCCESS
                } else {
                    error(tr(key::EDIT_FAILED));
                    ExitCode::FAILURE
                }
            }
            Err(()) => {
                error(tr(key::BAD_PNG));
                ExitCode::FAILURE
            }
        };
    }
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
    let guard = unsafe { OwnedHandle::from_raw_handle(handle) };
    if status == ERROR_ALREADY_EXISTS {
        return ExitCode::from(2);
    }

    // SAFETY: private pointer-free dismissal only, never close an output dialog.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let old = FindWindowW(w!("KirizenNotice"), std::ptr::null());
        if !old.is_null() {
            PostMessageW(old, WM_APP + 42, 0, 0);
        }
    }
    let (ok, copied, saved) = session::run(&settings, guard);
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
    if !kirizen::updates::lease() {
        return ExitCode::FAILURE;
    }
    mark("main");
    set_language(config::Language::System);
    let result = request();
    mark("exit");
    result
}
