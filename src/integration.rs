//! Settings-side coordination. Only fixed commands cross process boundaries.
//! Preferences are validated a second time by the listener on reload.
use crate::locale::key;
use crate::{
    config::{self, Settings},
    locale::tr,
};
use std::{
    env,
    ffi::OsString,
    os::windows::{
        ffi::OsStringExt,
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    process::Command,
    ptr::null,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, WAIT_OBJECT_0},
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            QueryFullProcessImageNameW, WaitForInputIdle, WaitForSingleObject,
        },
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

#[path = "startup.rs"]
mod logon;

type Result<T> = std::result::Result<T, &'static str>;

pub fn startup() -> Result<bool> {
    logon::enabled()
}

/// Only launch the trusted sibling with an explicit open-dialog request.
pub fn open_png() -> std::io::Result<()> {
    worker("--open")
}
pub fn open_history() -> std::io::Result<()> {
    worker("--history")
}
fn worker(arg: &str) -> std::io::Result<()> {
    launch("kirizen.exe", Some(arg))
}
pub fn open_recorder() -> std::io::Result<()> {
    launch("kirizen-recorder.exe", None)
}
fn launch(exe: &str, arg: Option<&str>) -> std::io::Result<()> {
    let path = env::current_exe()?.with_file_name(exe);
    let file = path.symlink_metadata()?;
    if !file.is_file() || file.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let child = Command::new(path).args(arg).spawn()?;
    // SAFETY: offer foreground to this specific child.
    unsafe {
        AllowSetForegroundWindow(child.id());
    }
    Ok(())
}

fn listener() -> Result<PathBuf> {
    let err = tr(key::KEEP_KIRIZEN_LISTENER_EXE_BESIDE);
    let path = env::current_exe()
        .map_err(|_| err)?
        .with_file_name("kirizen-listener.exe");
    let file = path.symlink_metadata().map_err(|_| err)?;
    if !file.is_file() || file.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(err);
    }
    Ok(path)
}

struct Peer {
    hwnd: HWND,
    pid: u32,
    _process: OwnedHandle,
}
fn unavailable() -> &'static str {
    tr(key::CANNOT_CONTACT_THIS_INSTALLATION_S)
}

fn peer() -> Result<Option<Peer>> {
    // SAFETY: class name is static, PID and path buffers are caller-owned.
    // Keep the process pinned until after the command. No remote memory access.
    unsafe {
        let hwnd = FindWindowW(w!("KirizenListener"), null());
        if hwnd.is_null() {
            return Ok(None);
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 {
            return Err(unavailable());
        }
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if handle.is_null() {
            return Err(unavailable());
        }
        let process = OwnedHandle::from_raw_handle(handle);
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) == 0
            || OsString::from_wide(&buf[..len as usize]) != listener()?
        {
            return Err(unavailable());
        }
        Ok(Some(Peer {
            hwnd,
            pid,
            _process: process,
        }))
    }
}

/// Exchange a packed 4×16-bit selection with the same installation only.
/// Optional, session-local and best effort. A missing peer means no history.
pub fn region(bounds: usize, fingerprint: u64) -> usize {
    let Ok(Some(peer)) = peer() else { return 0 };
    let mut pid = 0;
    let mut result = 0;
    // SAFETY: pin the process until the bounded synchronous request returns.
    // The x64 message carries only scalars and the caller validates the reply.
    unsafe {
        if GetWindowThreadProcessId(peer.hwnd, &mut pid) == 0
            || pid != peer.pid
            || SendMessageTimeoutW(
                peer.hwnd,
                WM_APP + 50,
                bounds,
                fingerprint as isize,
                SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                150,
                &mut result,
            ) == 0
        {
            return 0;
        }
    }
    result
}

pub fn running() -> bool {
    matches!(peer(), Ok(Some(_)))
}

fn conflict() -> &'static str {
    tr(key::SHORTCUT_UNAVAILABLE_CHOOSE_A_DIFFERENT)
}
impl Peer {
    fn send(&self, reload: bool) -> Result<()> {
        let mut pid = 0;
        let mut reply = 0;
        // SAFETY: recheck the PID. Send no pointers, strings or capabilities.
        // On timeout re-read preferences and allow an explicit retry.
        unsafe {
            if GetWindowThreadProcessId(self.hwnd, &mut pid) == 0
                || pid != self.pid
                || SendMessageTimeoutW(
                    self.hwnd,
                    WM_APP + if reload { 20 } else { 21 },
                    0,
                    0,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                    3000,
                    &mut reply,
                ) == 0
            {
                return Err(unavailable());
            }
        }
        // SAFETY: this is the pinned endpoint process, opened for synchronization.
        if !reload
            && reply == 1
            && unsafe { WaitForSingleObject(self._process.as_raw_handle(), 3500) } != WAIT_OBJECT_0
        {
            return Err(unavailable());
        }
        match reply {
            1 => Ok(()),
            2 => Err(conflict()),
            _ => Err(unavailable()),
        }
    }
}

fn start() -> Result<()> {
    let child = Command::new(listener()?)
        .spawn()
        .map_err(|_| unavailable())?;
    // SAFETY: live child handle. Wait only for this process to reach its
    // input queue. A conflict dialog may also satisfy this wait, so check PID.
    unsafe {
        WaitForInputIdle(child.as_raw_handle(), 3500);
    }
    if peer()?.is_some_and(|p| p.pid == child.id()) {
        Ok(())
    } else {
        Err(unavailable())
    }
}

/// A failed registration leaves the old binding live. Roll back saved preferences
/// using the same stale-write protection. Never infer startup consent from disk.
pub fn apply(previous: &Settings, next: &Settings, startup: Option<bool>) -> Result<()> {
    let active = peer()?;

    if next.resident && active.is_none() {
        listener()?;
    }
    config::save(previous, next).map_err(|e| match e {
        config::ConfigError::Invalid => tr(key::CHECK_THE_SHORTCUT_COLOR_AND),
        _ => tr(key::CANNOT_SAVE_REOPEN_SETTINGS_AND),
    })?;
    let mut changed = None;
    let result = (|| {
        if let Some(enabled) = startup {
            logon::change(enabled)?;
            changed = Some(enabled);
        }
        match &active {
            Some(p) => p.send(next.resident),
            None if next.resident => start(),
            None => Ok(()),
        }
    })();
    if let Err(failure) = result {
        let disk = config::save(next, previous);
        let restored = changed.is_none_or(|value| logon::change(!value).is_ok());
        if disk.is_err() || !restored {
            return Err(tr(key::SOME_CHANGES_MAY_REMAIN_REOPEN));
        }
        if let Some(p) = active
            && next.resident
        {
            let _ = p.send(true);
        }
        return Err(failure);
    }
    Ok(())
}
