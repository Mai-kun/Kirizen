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
mod isolated;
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

// Explorer's direct open is the portable entry point. Query only our own
// parent ID. Never inspect another process or use this hint for authorization.
// CLI callers, legacy capture links and non-shell workers keep capture.
fn shell_open() -> bool {
    use windows_sys::{
        Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation},
        Win32::{System::Threading::*, UI::WindowsAndMessaging::*},
    };
    let mut startup = STARTUPINFOW::default();
    let mut info = PROCESS_BASIC_INFORMATION::default();
    let mut shell = 0;
    // SAFETY: all outputs are correctly sized local values. The borrowed
    // pseudo-handle is our own. Do not follow any returned pointers.
    unsafe {
        GetStartupInfoW(&mut startup);
        startup.dwFlags & STARTF_TITLEISLINKNAME == 0
            && GetWindowThreadProcessId(GetShellWindow(), &mut shell) != 0
            && shell != 0
            && NtQueryInformationProcess(
                GetCurrentProcess(),
                ProcessBasicInformation,
                std::ptr::from_mut(&mut info).cast(),
                size_of_val(&info) as u32,
                std::ptr::null_mut(),
            ) == 0
            && info.InheritedFromUniqueProcessId == shell as usize
    }
}

fn request() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if let Some(ref arg) = command
        && !(arg == "--open" && args.len() <= 1
            || (arg == "--history"
                || arg == "--window"
                || arg == "--hdr-monitor"
                || arg == "--home"
                || arg == "--region"
                || arg == "--fullscreen")
                && args.len() == 0)
    {
        error(tr(key::BAD_PNG));
        return ExitCode::FAILURE;
    }
    if command
        .as_ref()
        .map_or_else(shell_open, |arg| arg == "--home")
    {
        if kirizen::integration::home().is_err() {
            error(tr((
                "Keep kirizen-settings.exe beside kirizen.exe to open Kirizen.",
                "Чтобы открыть Kirizen, поместите kirizen-settings.exe рядом с kirizen.exe.",
            )));
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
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
    let hdr = command.as_deref() == Some(std::ffi::OsStr::new("--hdr-monitor"));
    let optional = hdr || command.as_deref() == Some(std::ffi::OsStr::new("--window"));
    if command.as_deref() == Some(std::ffi::OsStr::new("--open")) {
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
    if optional {
        return match isolated::select(&settings, hdr) {
            Ok(None) => ExitCode::SUCCESS,
            Ok(Some(image)) => {
                if history::record(image.view(), &settings).is_err() {
                    error(tr((
                        "Could not update local history. Check access and space.",
                        "Не удалось обновить историю. Проверьте права и место.",
                    )));
                }
                drop(guard);
                if editor::run(&settings, image, true).is_ok() {
                    ExitCode::SUCCESS
                } else {
                    error(tr(key::EDIT_FAILED));
                    ExitCode::FAILURE
                }
            }
            Err(reason) => {
                error(&reason);
                ExitCode::FAILURE
            }
        };
    }

    // SAFETY: private pointer-free dismissal only, never close an output dialog.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let old = FindWindowW(w!("KirizenNotice"), std::ptr::null());
        if !old.is_null() {
            PostMessageW(old, WM_APP + 42, 0, 0);
        }
    }
    let fullscreen = command.as_deref() == Some(std::ffi::OsStr::new("--fullscreen"));
    let (ok, copied, saved) = session::run(&settings, guard, fullscreen);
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
    mark("entry");
    if !kirizen::updates::lease() {
        // No worker UI has started. The listener distinguishes this from a
        // reported request error (1) and an existing capture session (2).
        return ExitCode::from(3);
    }
    mark("main");
    // The timing harness owns both anonymous pipes. A blocked read consumes
    // no idle CPU. EOF, an invalid byte or an absent controller cancels the
    // request before loading preferences or acquiring any desktop resources.
    #[cfg(feature = "timing")]
    if std::env::var_os("KIRIZEN_TIMING_WAIT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        use std::io::{Read, Write};
        let mut trigger = [0u8];
        let mut ready = std::io::stdout().lock();
        if std::env::args_os().len() != 1
            || ready.write_all(b"R").is_err()
            || ready.flush().is_err()
            || std::io::stdin().read_exact(&mut trigger).is_err()
            || trigger != *b"C"
        {
            return ExitCode::FAILURE;
        }
        mark("resumed");
    }
    set_language(config::Language::System);
    let result = request();
    mark("exit");
    result
}
