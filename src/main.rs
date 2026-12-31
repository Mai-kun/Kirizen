//! Direct launch and hotkey requests run the same single capture session.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

mod browser;
mod codecs;
mod color;
mod delay;
mod editor;
mod history;
mod isolated;
mod lasso;
mod modes;
#[path = "notification.rs"]
mod notification;
mod ocr;
mod overlay;
mod previous;
#[path = "record/prefs.rs"]
#[allow(dead_code)]
mod recorder_preferences;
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

// A one-shot child can outlive a short capture. It inherits no pixels,
// clipboard handles or UI session state, and never starts another capture.
const CHECK: &str = "--launch-update-check";
const HANDOFF: &[u8; 13] = b"KirizenCheck1";

fn launch_check() -> std::io::Result<()> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new(std::env::current_exe()?)
        .arg(CHECK)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(HANDOFF)?;
    }
    Ok(())
}

fn update_request() -> ExitCode {
    use std::io::{IsTerminal, Read};
    let mut input = std::io::stdin();
    let mut data = [0; HANDOFF.len()];
    if input.is_terminal() || input.read_exact(&mut data).is_err() || &data != HANDOFF {
        return ExitCode::FAILURE;
    }
    if let Ok(settings) = config::load() {
        set_language(settings.language);
        kirizen::updates::check_on_launch(|version| {
            notification::cache::update(version, settings.early_access).is_some()
        });
    }
    ExitCode::SUCCESS
}

fn request() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if command.as_deref() == Some(std::ffi::OsStr::new(CHECK)) && args.len() == 0 {
        return update_request();
    }
    let opt_out = command.as_deref() == Some(std::ffi::OsStr::new("--notifications-disabled"));
    if (opt_out || command.as_deref() == Some(std::ffi::OsStr::new("--forget-notifications")))
        && args.len() == 0
    {
        return if notification::cache::forget(opt_out).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    let activation = command.as_deref() == Some(std::ffi::OsStr::new("--notification-server"))
        && (args.len() == 0
            || (args.len() == 1
                && args
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("-Embedding"))));
    if let Some(ref arg) = command
        && !(activation
            || arg == "--open" && args.len() <= 1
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
    if command.as_deref() == Some(std::ffi::OsStr::new("--home")) {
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
    let Ok(mut settings) = config::load() else {
        error(tr(key::CANNOT_READ_SETTINGS_OPEN_KIRIZEN));
        return ExitCode::FAILURE;
    };
    if command.as_deref() == Some(std::ffi::OsStr::new("--region")) {
        settings.mode = config::CaptureMode::Region;
    }
    mark("configured");
    set_language(settings.language);
    if activation {
        let Some(token) = notification::activate() else {
            return ExitCode::FAILURE;
        };
        let entry = notification::cache::get(&token).filter(|entry| {
            config::load().is_ok_and(|s| match entry {
                notification::cache::Entry::Update { early } => {
                    s.updates != 0 && *early == s.early_access
                }
                _ => s.notifications,
            })
        });
        let image = match entry {
            Some(notification::cache::Entry::Update { .. }) => {
                return if kirizen::integration::preferences(true).is_ok() {
                    ExitCode::SUCCESS
                } else {
                    error(tr((
                        "Could not open update settings.",
                        "Не удалось открыть настройки обновлений.",
                    )));
                    ExitCode::FAILURE
                };
            }
            Some(notification::cache::Entry::Image(image)) => image,
            Some(notification::cache::Entry::Recording(recording)) => {
                if recording.reveal().is_some() {
                    return ExitCode::SUCCESS;
                }
                kirizen::notice::show(
                    tr((
                        "This recording is no longer available or could not be opened.",
                        "Запись недоступна или её не удалось открыть.",
                    )),
                    windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
                );
                return ExitCode::FAILURE;
            }
            None => {
                kirizen::notice::show(
                    tr((
                        "This capture has expired or is no longer available.",
                        "Срок хранения истёк или файл больше недоступен.",
                    )),
                    windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
                );
                return ExitCode::FAILURE;
            }
        };
        return match editor::run(&settings, image, true) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => {
                error(tr(key::EDIT_FAILED));
                ExitCode::FAILURE
            }
        };
    }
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

    let fullscreen = command.as_deref() == Some(std::ffi::OsStr::new("--fullscreen"));
    let (ok, copied, saved) = session::run(&settings, guard, fullscreen);
    if (copied || saved) && settings.sound {
        // SAFETY: asynchronous system sound request. No audio buffers retained.
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0);
        }
    }
    if ok
        && command.is_none()
        && settings.updates != 0
        && std::env::var_os("KIRIZEN_LISTENER_REQUEST").is_none()
    {
        // All capture, clipboard and notification work has finished. Failures
        // in optional metadata discovery cannot change the capture result.
        let _ = launch_check();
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
