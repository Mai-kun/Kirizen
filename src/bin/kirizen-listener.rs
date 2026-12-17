//! Temporary hotkeys and a single worker process. No image or output code.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

#[path = "../ui.rs"]
mod ui;

use std::{
    env, io,
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::Path,
    process::{Child, Command, ExitCode},
    ptr::{null, null_mut},
};
use ui::{error, tr};
use windows_sys::{
    Win32::{
        Foundation::{WAIT_FAILED, WAIT_OBJECT_0},
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::Threading::{INFINITE, WaitForInputIdle, WaitForSingleObject},
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F8, VK_F9,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, MSG,
                MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE,
                PeekMessageW, PostMessageW, QS_ALLINPUT, WM_CLOSE, WM_HOTKEY, WM_QUIT,
            },
        },
    },
    core::w,
};

const MODS: u32 = MOD_CONTROL | MOD_ALT;

fn bind(key: u16, register: bool) -> bool {
    // SAFETY: queue and registration IDs belong to the calling thread.
    unsafe {
        if register {
            RegisterHotKey(null_mut(), key.into(), MODS | MOD_NOREPEAT, key.into()) != 0
        } else {
            UnregisterHotKey(null_mut(), key.into()) != 0
        }
    }
}

fn matches_key(msg: &MSG, key: u16) -> bool {
    msg.message == WM_HOTKEY
        && msg.hwnd.is_null()
        && msg.wParam == usize::from(key)
        && msg.lParam == (((key as isize) << 16) | MODS as isize)
}

fn spawn(path: &Path) -> io::Result<Child> {
    // Require a trusted installation directory. Reject a redirected sibling.
    // No executable or argument is selected by a message, CWD or PATH search.
    let meta = path.symlink_metadata()?;
    if !path.is_absolute()
        || !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Command::new(path).spawn()
}

fn listen(worker: &mut Option<Child>) -> io::Result<()> {
    let path = env::current_exe()?.with_file_name("kirizen.exe");
    loop {
        let handle = worker.as_ref().map_or(null_mut(), Child::as_raw_handle);
        let count = u32::from(worker.is_some());
        // SAFETY: this thread alone owns the optional worker handle. Block
        // until either the worker exits or the message queue has input.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(count, &handle, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if result == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        if count == 1 && result == WAIT_OBJECT_0 {
            if let Some(mut child) = worker.take() {
                // Normal completion, cancellation and abnormal termination
                // all release the slot. Never relaunch automatically.
                child.wait()?;
            }
            continue;
        }

        let mut msg = MSG::default();
        // SAFETY: writable local MSG. Dispatch at most one thread hotkey
        // before giving a completed worker priority in the next wait.
        if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
            continue;
        }
        if msg.message == WM_QUIT || matches_key(&msg, VK_F9) {
            return Ok(());
        }
        if worker.is_some() || !matches_key(&msg, VK_F8) {
            continue;
        }
        match spawn(&path) {
            Ok(child) => {
                // SAFETY: grant only to the new child. Windows can deny the
                // request. The overlay checks actual foreground activation.
                unsafe { AllowSetForegroundWindow(child.id()) };
                *worker = Some(child);
            }
            Err(_) => error(tr(
                "Could not start capture. Place kirizen.exe next to kirizen-listener.exe and try again.",
                "Не удалось запустить захват. Поместите kirizen.exe рядом с kirizen-listener.exe и повторите попытку.",
            )),
        }
    }
}

fn cancel_selection(child: &Child) {
    // SAFETY: the child owns the process handle throughout. Allow a starting
    // worker to create its window. Post a pointer-free close only to its
    // verified overlay. Never kill a worker or close a pending save dialog.
    unsafe {
        WaitForInputIdle(child.as_raw_handle(), 1500);
        let hwnd = FindWindowW(w!("KirizenOverlay"), null());
        let mut pid = 0;
        if !hwnd.is_null()
            && GetWindowThreadProcessId(hwnd, &mut pid) != 0
            && pid == child.id()
            && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
        {
            WaitForSingleObject(child.as_raw_handle(), 1500);
        }
    }
}

fn main() -> ExitCode {
    // SAFETY: initialize this thread's message queue before registration.
    unsafe { PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE) };
    let first = bind(VK_F8, true);
    if !first || !bind(VK_F9, true) {
        if first {
            bind(VK_F8, false);
        }
        error(tr(
            "Ctrl+Alt+F8 or Ctrl+Alt+F9 is unavailable. Check for another listener or conflicting shortcut.",
            "Ctrl+Alt+F8 или Ctrl+Alt+F9 недоступны. Проверьте, не заняты ли сочетания клавиш другой программой или копией Kirizen.",
        ));
        return ExitCode::FAILURE;
    }
    let mut worker = None;
    let result = listen(&mut worker);
    let unbound = bind(VK_F9, false) & bind(VK_F8, false);
    if let Some(child) = worker {
        cancel_selection(&child);
    }
    if result.is_err() || !unbound {
        error(tr(
            "Hotkey handling stopped. Restart kirizen-listener.exe.",
            "Обработка горячих клавиш остановлена. Перезапустите kirizen-listener.exe.",
        ));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_other_commands_and_mismatched_chords() {
        let mut msg = MSG {
            message: WM_HOTKEY,
            wParam: usize::from(VK_F8),
            lParam: ((VK_F8 as isize) << 16) | MODS as isize,
            ..MSG::default()
        };
        assert!(matches_key(&msg, VK_F8));
        assert!(!matches_key(&msg, VK_F9));
        msg.lParam ^= MOD_ALT as isize;
        assert!(!matches_key(&msg, VK_F8));
        msg.lParam ^= MOD_ALT as isize;
        msg.message = WM_CLOSE;
        assert!(!matches_key(&msg, VK_F8));
    }
}
