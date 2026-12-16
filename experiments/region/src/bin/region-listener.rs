//! P1-F. One queue, two temporary shortcuts and at most one worker handle.
#![windows_subsystem = "windows"]

use std::{
    env, fmt,
    io::{self, Write},
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::Path,
    process::{Child, Command, ExitCode},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{WAIT_FAILED, WAIT_OBJECT_0},
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::{
            Performance::QueryPerformanceCounter,
            Threading::{GetCurrentThreadId, INFINITE, WaitForSingleObject},
        },
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F8, VK_F9,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, MB_ICONERROR, MSG,
                MWMO_INPUTAVAILABLE, MessageBoxW, MsgWaitForMultipleObjectsEx, PM_NOREMOVE,
                PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT, WM_CLOSE, WM_HOTKEY, WM_QUIT,
            },
        },
    },
    core::w,
};

const MODS: u32 = MOD_CONTROL | MOD_ALT;

fn tick() -> i64 {
    let mut qpc = 0;
    // SAFETY: writable output. QPC is always available on Windows 11.
    unsafe { QueryPerformanceCounter(&mut qpc) };
    qpc
}

fn emit(probe: bool, event: fmt::Arguments<'_>) -> io::Result<()> {
    if probe {
        // The worker shares the observer pipe. Submit a complete short line.
        let line = format!("{{{event}}}\n");
        let mut out = io::stdout().lock();
        out.write_all(line.as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

fn error(probe: bool, step: &str, err: io::Error) -> io::Result<()> {
    let code = err.raw_os_error().unwrap_or(-1);
    if probe {
        return emit(
            true,
            format_args!(
                r#""event":"error","step":"{step}","code":{code},"qpc":{}"#,
                tick()
            ),
        );
    }
    let text = match step {
        "register" => w!("Cannot register Ctrl+Alt+F8/F9.\nНе удалось назначить Ctrl+Alt+F8/F9."),
        "launch" => w!("Cannot start region.exe.\nНе удалось запустить region.exe."),
        _ => w!("Listener error.\nОшибка обработки горячих клавиш."),
    };
    // SAFETY: no parent window. Both wide literals are static and terminated.
    unsafe { MessageBoxW(null_mut(), text, w!("Kirizen"), MB_ICONERROR) };
    Ok(())
}

fn bind(key: u16, register: bool) -> io::Result<()> {
    // SAFETY: the calling thread owns both IDs. No window is attached.
    let success = unsafe {
        if register {
            RegisterHotKey(null_mut(), key.into(), MODS | MOD_NOREPEAT, key.into())
        } else {
            UnregisterHotKey(null_mut(), key.into())
        }
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn matches_key(msg: &MSG, key: u16) -> bool {
    msg.message == WM_HOTKEY
        && msg.hwnd.is_null()
        && msg.wParam == usize::from(key)
        && msg.lParam == (((key as isize) << 16) | MODS as isize)
}

fn spawn(path: &Path, probe: bool) -> io::Result<Child> {
    // Both binaries must reside in the same trusted directory. Never search
    // PATH or accept a path from another process. Reject a redirected sibling.
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut cmd = Command::new(path);
    if probe {
        cmd.arg("--probe");
    }
    cmd.spawn()
}

fn finish(child: &mut Child, probe: bool) -> io::Result<()> {
    let code = child.wait()?.code().unwrap_or(-1);
    emit(
        probe,
        format_args!(
            r#""event":"done","pid":{},"code":{code},"qpc":{}"#,
            child.id(),
            tick()
        ),
    )
}

fn stop(child: &mut Child, probe: bool) -> io::Result<()> {
    // SAFETY: child keeps the process handle open throughout. Send no pointers,
    // and only request closure of the verified worker's class and PID.
    unsafe {
        let hwnd = FindWindowW(w!("KirizenRegion"), null());
        let mut pid = 0;
        if !hwnd.is_null() && GetWindowThreadProcessId(hwnd, &mut pid) != 0 && pid == child.id() {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        // Only on explicit shutdown or fatal controller failure. An initializing
        // or hung worker might not have a window that can handle WM_CLOSE.
        if WaitForSingleObject(child.as_raw_handle(), 1500) != WAIT_OBJECT_0 {
            child.kill()?;
            if WaitForSingleObject(child.as_raw_handle(), 3000) != WAIT_OBJECT_0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
    }
    finish(child, probe)
}

fn listen(probe: bool, worker: &mut Option<Child>) -> io::Result<()> {
    let path = env::current_exe()?.with_file_name("region.exe");
    // SAFETY: no arguments or resource ownership.
    let tid = unsafe { GetCurrentThreadId() };
    emit(
        probe,
        format_args!(
            r#""event":"registered","pid":{},"tid":{tid},"qpc":{}"#,
            std::process::id(),
            tick()
        ),
    )?;
    loop {
        let handle = worker.as_ref().map_or(null_mut(), Child::as_raw_handle);
        let count = u32::from(worker.is_some());
        let mut msg = MSG::default();
        // SAFETY: single owner thread. Read zero handles or exactly one live
        // child handle, never closed concurrently. Wake on input or child exit.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(count, &handle, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if result == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        if count == 1 && result == WAIT_OBJECT_0 {
            if let Some(mut child) = worker.take() {
                finish(&mut child, probe)?;
            }
            continue;
        }
        // SAFETY: local writable MSG. Handle one item, then check completion
        // again, including when a message arrives amid sustained input.
        if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
            continue;
        }
        let hotkey = tick();
        if msg.message == WM_QUIT || matches_key(&msg, VK_F9) {
            return Ok(());
        }
        if !matches_key(&msg, VK_F8) {
            continue;
        }
        if let Some(child) = worker {
            emit(
                probe,
                format_args!(r#""event":"busy","pid":{},"qpc":{hotkey}"#, child.id()),
            )?;
            continue;
        }
        let start = tick();
        match spawn(&path, probe) {
            Ok(child) => {
                let end = tick();
                let pid = child.id();
                // SAFETY: only grant to the freshly launched worker. Windows
                // can deny the grant. The worker checks actual activation.
                let granted = unsafe { AllowSetForegroundWindow(pid) } != 0;
                *worker = Some(child);
                emit(
                    probe,
                    format_args!(
                        r#""event":"launch","pid":{pid},"hotkey":{hotkey},"start":{start},"end":{end},"granted":{granted}"#
                    ),
                )?;
            }
            Err(err) => error(probe, "launch", err)?,
        }
    }
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let probe = match args.next() {
        None => false,
        Some(flag) if flag == "--probe" && args.next().is_none() => true,
        _ => return ExitCode::from(2),
    };
    let mut worker = None;
    // SAFETY: create the calling thread's queue before registration and before
    // publishing the thread ID to an external observer that may send WM_QUIT.
    unsafe { PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE) };
    let result = bind(VK_F8, true).and_then(|_| {
        let second = bind(VK_F9, true);
        if second.is_err() {
            let _ = bind(VK_F8, false);
        }
        second
    });
    if let Err(e) = result {
        let _ = error(probe, "register", e);
        return ExitCode::FAILURE;
    }
    let outcome = listen(probe, &mut worker);
    let unregister = bind(VK_F9, false).and(bind(VK_F8, false));
    let shutdown = worker.as_mut().map_or(Ok(()), |child| stop(child, probe));
    if let Err(e) = outcome.and(unregister).and(shutdown) {
        let _ = error(probe, "lifecycle", e);
        return ExitCode::FAILURE;
    }
    let _ = emit(probe, format_args!(r#""event":"quit","qpc":{}"#, tick()));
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
