//! Settings-side coordination. Only fixed commands cross process boundaries.
//! Preferences are validated a second time by the listener on reload.
use crate::locale::key;
use crate::{
    config::{self, Hotkey, Settings},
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

const RELOAD: u32 = WM_APP + 20;
const STOP: u32 = WM_APP + 21;
pub const READY: u32 = WM_APP + 24;
pub const STATUS: u32 = WM_APP + 25;
pub const SNIPPING_STATUS: u32 = WM_APP + 26;
pub const SNIPPING_ACTIVITY: u32 = WM_APP + 27;
pub const ACTIVITY_TAG: usize = 0x4b03;

/// Last committed method on this listener. Registration and installation
/// cannot prove delivery. Windows can silently remove a low-level hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(isize)]
pub enum SnippingMethod {
    Disabled = 0x4b02_0000,
    Registered,
    Hook,
    Conflict,
    Unavailable,
    Failed,
}

impl SnippingMethod {
    fn decode(value: usize) -> Result<Self> {
        [
            Self::Disabled,
            Self::Registered,
            Self::Hook,
            Self::Conflict,
            Self::Unavailable,
            Self::Failed,
        ]
        .into_iter()
        .find(|method| *method as usize == value)
        .ok_or_else(unavailable)
    }
}

// The hub presents startup errors itself. Only a child started with this
// argument returns the detailed failure codes instead of displaying a dialog.
pub const FROM_HUB: &str = "--from-hub";
pub const CAPTURE_BUSY: u8 = 10;
pub const EXIT_BUSY: u8 = 11;
pub const PRINT_BUSY: u8 = 12;
pub const SNIPPING_BUSY: u8 = 13;
pub const INVALID_SETTINGS: u8 = 14;
pub const CAPTURE_UNAVAILABLE: u8 = 15;

pub use logon::Startup;

/// Read only. An entry for a different installation is a normal desktop state.
pub fn startup() -> Startup {
    logon::inspect()
}

pub fn capture() -> std::io::Result<()> {
    launch("kirizen.exe", None)
}
pub fn fullscreen() -> std::io::Result<()> {
    worker("--fullscreen")
}
pub fn home() -> std::io::Result<()> {
    launch("kirizen-settings.exe", Some("--home"))
}
pub fn preferences(updates: bool) -> std::io::Result<()> {
    launch("kirizen-settings.exe", updates.then_some("--updates"))
}
/// Only launch the trusted sibling with an explicit open-dialog request.
pub fn open_png() -> std::io::Result<()> {
    worker("--open")
}
pub fn hdr_monitor() -> std::io::Result<()> {
    worker("--hdr-monitor")
}
pub fn isolated_window() -> std::io::Result<()> {
    worker("--window")
}
pub fn open_history() -> std::io::Result<()> {
    worker("--history")
}
pub fn forget_notifications() -> std::io::Result<()> {
    worker("--notifications-disabled")
}
pub fn delivered() {
    if let Ok(Some(peer)) = peer() {
        // SAFETY: the live listener is pinned. The only payload is our PID.
        unsafe {
            PostMessageW(peer.hwnd, WM_APP + 51, std::process::id() as usize, 0);
        }
    }
}
fn worker(arg: &str) -> std::io::Result<()> {
    launch("kirizen.exe", Some(arg))
}
pub fn open_recorder() -> std::io::Result<()> {
    launch("kirizen-recorder.exe", None)
}
fn launch(exe: &str, arg: Option<&str>) -> std::io::Result<()> {
    launch_args(exe, arg, false)
}

/// Only the checked companion receives the selection and audio preferences.
pub fn record_selection(
    start: bool,
    location: &str,
    gif: bool,
    playback: bool,
    mic: bool,
    autosave: bool,
) -> std::io::Result<()> {
    let flag = |on| if on && !gif { "1" } else { "0" };
    launch_args(
        "kirizen-recorder.exe",
        [
            if start { "--start" } else { "--capture" },
            location,
            if gif { "gif" } else { "mp4" },
            flag(playback),
            flag(mic),
            if autosave { "1" } else { "0" },
        ],
        start,
    )
}

fn launch_args<'a>(
    exe: &str,
    arg: impl IntoIterator<Item = &'a str>,
    start: bool,
) -> std::io::Result<()> {
    let path = env::current_exe()?.with_file_name(exe);
    let file = path.symlink_metadata()?;
    if !file.is_file() || file.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let mut command = Command::new(path);
    command.args(arg);
    if start {
        command.stdin(std::process::Stdio::piped());
    }
    let mut child = command.spawn()?;
    // SAFETY: offer foreground to this specific child.
    unsafe {
        AllowSetForegroundWindow(child.id());
    }
    // A command line copied from a running process remains inert on its
    // own. Only an explicit Start gesture sends the one-shot handoff.
    if let Some(mut pipe) = child.stdin.take() {
        use std::io::Write;
        pipe.write_all(b"KirizenStart1\n")?;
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
    local_listener(false)
}

fn local_listener(allow_foreign: bool) -> Result<Option<Peer>> {
    // SAFETY: class name is static, no title filter.
    let hwnd = unsafe { FindWindowW(w!("KirizenListener"), null()) };
    if hwnd.is_null() {
        return Ok(None);
    }
    let local = identify(hwnd, listener()?)?;
    if local.is_none() && !allow_foreign {
        return Err(unavailable());
    }
    Ok(local)
}

/// Never route an installed launcher to another portable profile, or vice versa.
/// The returned handle pins the process while the caller activates its window.
pub fn existing_ui(home: bool) -> Option<(HWND, OwnedHandle)> {
    let class = if home {
        w!("KirizenHome")
    } else {
        w!("KirizenSettings")
    };
    // SAFETY: class name is static, no title filter.
    let hwnd = unsafe { FindWindowW(class, null()) };
    if hwnd.is_null() {
        return None;
    }
    let p = identify(hwnd, env::current_exe().ok()?).ok()??;
    Some((p.hwnd, p._process))
}

fn identify(hwnd: HWND, expected: PathBuf) -> Result<Option<Peer>> {
    let (peer, path) = inspect_peer(hwnd)?;
    Ok((path == expected).then_some(peer))
}

fn inspect_peer(hwnd: HWND) -> Result<(Peer, PathBuf)> {
    // SAFETY: class name is static, PID and path buffers are caller-owned.
    // Keep the process pinned until after the command. No remote memory access.
    unsafe {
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
        let mut current = 0;
        if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) == 0
            || GetWindowThreadProcessId(hwnd, &mut current) == 0
            || pid != current
        {
            return Err(unavailable());
        }
        let path = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        Ok((
            Peer {
                hwnd,
                pid,
                _process: process,
            },
            path,
        ))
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

// Protocol v1 reports the committed ordinary binding, never a desired
// preference or a claim that Windows delivered a physical keypress.
const STATUS_V1: usize = 0x4b01_0000;

pub fn status_reply(hotkey: Hotkey) -> isize {
    (STATUS_V1 | ((hotkey.modifiers as usize) << 8) | hotkey.key as usize) as isize
}

fn decode_status(reply: usize) -> Result<Hotkey> {
    let hotkey = Hotkey {
        modifiers: ((reply >> 8) & 0xff) as u32,
        key: (reply & 0xff) as u32,
    };
    if reply & !0xffff == STATUS_V1 && hotkey.valid() {
        Ok(hotkey)
    } else {
        Err(unavailable())
    }
}

/// A stopped listener has no endpoint. An unverified, old, busy or exiting
/// peer is unknown, never assumed stopped or successfully registered.
pub fn listener_status() -> Result<Option<Hotkey>> {
    peer()?
        .map(|p| decode_status(p.request(STATUS, 150)?))
        .transpose()
}

#[derive(Debug, PartialEq, Eq)]
pub enum SnippingDiagnostic {
    Stopped,
    Local(SnippingMethod),
    Other {
        installed: bool,
        version: String,
        method: Option<SnippingMethod>,
    },
    Legacy,
    Unreachable,
}

// Only display numeric resource metadata. Never execute another installation
// or trust its path or version to authorize a command.
fn file_version(path: &std::path::Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: terminated filename, owned aligned buffer sized by Windows.
    // The returned root record is checked and copied before releasing storage.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        if !(1..=1048576).contains(&size) {
            return None;
        }
        let mut data = vec![0u32; (size as usize).div_ceil(4)];
        let mut ptr = std::ptr::null_mut();
        let mut len = 0;
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0
            || VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut ptr, &mut len) == 0
            || ptr.is_null()
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = ptr.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (hi, lo) = (info.dwProductVersionMS, info.dwProductVersionLS);
        (info.dwSignature == 0xfeef04bd)
            .then(|| format!("{}.{}.{}", hi >> 16, hi & 65535, lo >> 16))
    }
}

fn diagnose() -> Result<SnippingDiagnostic> {
    use SnippingDiagnostic::*;
    // SAFETY: constant class, no user-provided arguments.
    let hwnd = unsafe { FindWindowW(w!("KirizenListener"), null()) };
    if hwnd.is_null() {
        return Ok(Stopped);
    }
    let (p, path) = inspect_peer(hwnd)?;
    if path.file_name() != Some(std::ffi::OsStr::new("kirizen-listener.exe"))
        || !path
            .symlink_metadata()
            .is_ok_and(|f| f.is_file() && f.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
        || p.request(READY, 150)? != 1
    {
        return Ok(Unreachable);
    }
    decode_status(p.request(STATUS, 150)?)?;
    let reply = p.request(SNIPPING_STATUS, 150)?;
    let method = SnippingMethod::decode(reply).ok();
    if path
        == env::current_exe()
            .map_err(|_| unavailable())?
            .with_file_name("kirizen-listener.exe")
    {
        return Ok(match method {
            Some(m) => Local(m),
            None if reply == 0
                && file_version(&path).is_some_and(|s| matches!(s.as_str(), "0.2.0" | "0.1.7")) =>
            {
                Legacy
            }
            None => Unreachable,
        });
    }
    let installed = path.with_file_name("kirizen.installed").is_file();
    let version = file_version(&path).unwrap_or_default();
    if p.request(READY, 150)? != 1 {
        return Ok(Unreachable);
    }
    Ok(Other {
        installed,
        version,
        method,
    })
}

pub fn snipping_diagnostic() -> SnippingDiagnostic {
    diagnose().unwrap_or(SnippingDiagnostic::Unreachable)
}

// A per-process count of accepted requests, no keys, timestamps or history.
pub fn snipping_activity() -> Option<(u32, u32)> {
    let p = peer().ok()??;
    let value = p.request(SNIPPING_ACTIVITY, 150).ok()?;
    (value >> 32 == ACTIVITY_TAG).then_some((p.pid, value as u32))
}

/// Change this session only. Do not write settings or the sign-in entry.
pub fn set_running(enabled: bool) -> Result<()> {
    match (peer()?, enabled) {
        (Some(p), false) => p.send(STOP),
        (Some(p), true) => p.send(READY),
        (None, false) => Ok(()),
        (None, true) => start(true),
    }
}

fn conflict() -> &'static str {
    tr(key::SHORTCUT_UNAVAILABLE_CHOOSE_A_DIFFERENT)
}
impl Peer {
    fn request(&self, command: u32, timeout: u32) -> Result<usize> {
        let mut pid = 0;
        let mut reply = 0;
        // SAFETY: recheck the PID. Send no pointers, strings or capabilities.
        // On timeout re-read preferences and allow an explicit retry.
        unsafe {
            if GetWindowThreadProcessId(self.hwnd, &mut pid) == 0
                || pid != self.pid
                || SendMessageTimeoutW(
                    self.hwnd,
                    command,
                    0,
                    0,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                    timeout,
                    &mut reply,
                ) == 0
            {
                return Err(unavailable());
            }
        }
        Ok(reply)
    }

    fn send(&self, command: u32) -> Result<()> {
        let reply = self.request(command, 3000)?;
        // SAFETY: this is the pinned endpoint process, opened for synchronization.
        if command == STOP
            && reply == 1
            && unsafe { WaitForSingleObject(self._process.as_raw_handle(), 3500) } != WAIT_OBJECT_0
        {
            return Err(unavailable());
        }
        match reply {
            1 => Ok(()),
            2 => Err(conflict()),
            4 => Err(tr(key::SNIPPING_UNAVAILABLE)),
            _ => Err(unavailable()),
        }
    }
}

pub const PRINT_ERROR: crate::locale::Message = (
    "Print Screen is unavailable. Turn it off in Kirizen Settings to use the other shortcut.",
    "Клавиша Print Screen недоступна. Отключите её в настройках Kirizen, чтобы использовать другое сочетание.",
);

fn start_error(code: Option<u8>) -> &'static str {
    match code {
        Some(CAPTURE_BUSY) => tr((
            "Shortcut conflict. Choose another shortcut in Settings.",
            "Сочетание занято. Выберите другое в настройках.",
        )),
        Some(CAPTURE_UNAVAILABLE) => tr((
            "Capture shortcut unavailable. Try another shortcut in Settings.",
            "Сочетание для снимка недоступно. Выберите другое в настройках.",
        )),
        Some(EXIT_BUSY) => tr((
            "Ctrl+Alt+F9 is unavailable. Free this shortcut to start the listener.",
            "Ctrl+Alt+F9 недоступно. Освободите это сочетание для запуска фонового режима.",
        )),
        Some(PRINT_BUSY) => tr(PRINT_ERROR),
        Some(SNIPPING_BUSY) => tr((
            "Win+Shift+S is unavailable. Check Hotkeys in Settings.",
            "Win+Shift+S недоступно. Проверьте раздел «Горячие клавиши» в настройках.",
        )),
        Some(INVALID_SETTINGS) => tr(key::CANNOT_READ_KIRIZEN_SETTINGS_OPEN),
        _ => tr(key::CANNOT_START_THE_LISTENER),
    }
}

fn start(from_hub: bool) -> Result<()> {
    let mut child = Command::new(listener()?)
        .args(from_hub.then_some(FROM_HUB))
        .spawn()
        .map_err(|_| tr(key::CANNOT_START_THE_LISTENER))?;
    // SAFETY: live child handle. Wait only for this process to reach its
    // input queue. A conflict dialog may also satisfy this wait, so check PID.
    unsafe {
        WaitForInputIdle(child.as_raw_handle(), 3500);
    }
    // The endpoint can disappear during validation if the optional shortcut
    // fails. Preserve the child's exit diagnostic even if peer() itself fails.
    let result = peer().and_then(|endpoint| {
        let p = endpoint
            .filter(|p| p.pid == child.id())
            .ok_or_else(unavailable)?;
        // The optional keyboard thread can become idle before the listener
        // commits its bindings. Only the endpoint confirms listener startup.
        p.send(READY)
    });
    // SAFETY: wait only for the process this call launched. Registration can
    // fail before the endpoint exists or while the hook thread starts.
    if from_hub
        && result.is_err()
        && unsafe { WaitForSingleObject(child.as_raw_handle(), 250) } == WAIT_OBJECT_0
    {
        let code = child.try_wait().ok().flatten().and_then(|s| s.code());
        return Err(start_error(code.and_then(|n| u8::try_from(n).ok())));
    }
    result
}

/// A failed registration leaves the old binding live. Roll back saved preferences
/// using the same stale-write protection. Never infer startup consent from disk.
pub fn apply(previous: &Settings, next: &Settings, startup: Option<bool>) -> Result<()> {
    // A verified different installation does not own this nonresident
    // profile. Never stop or reload its listener. Unknown identities and
    // attempts to register a competing listener still fail closed.
    let active = local_listener(!next.resident)?;

    if next.resident && active.is_none() {
        listener()?;
    }
    let rollback = config::save_for_apply(previous, next).map_err(|e| match e {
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
            Some(p) => p.send(if next.resident { RELOAD } else { STOP }),
            None if next.resident => start(false),
            None => Ok(()),
        }
    })();
    if let Err(failure) = result {
        let disk = config::save(next, &rollback);
        let restored = changed.is_none_or(|value| logon::change(!value).is_ok());
        if disk.is_err() || !restored {
            return Err(tr(key::SOME_CHANGES_MAY_REMAIN_REOPEN));
        }
        if let Some(p) = active
            && next.resident
        {
            let _ = p.send(RELOAD);
        }
        return Err(failure);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "read-only check with the published v0.2.0 installed listener"]
    fn installed_listener_diagnosis() {
        assert_eq!(
            snipping_diagnostic(),
            SnippingDiagnostic::Other {
                installed: true,
                version: "0.2.0".into(),
                method: None
            }
        );
        assert!(peer().is_err());
        assert_eq!(snipping_activity(), None);
    }

    #[test]
    fn shortcut_method_rejects_busy_old_and_unrecognized_replies() {
        for reply in [0, 1, 2, 3, 4, 0x4b01_0377, 0x4b02_0006, usize::MAX] {
            assert!(SnippingMethod::decode(reply).is_err());
        }
        assert_eq!(
            SnippingMethod::decode(0x4b02_0001),
            Ok(SnippingMethod::Registered)
        );
        assert_eq!(
            SnippingMethod::decode(0x4b02_0002),
            Ok(SnippingMethod::Hook)
        );
    }

    #[test]
    fn hub_distinguishes_shortcut_failures_and_unknown_exit_codes() {
        let mut messages = std::collections::HashSet::new();
        for code in [
            CAPTURE_BUSY,
            CAPTURE_UNAVAILABLE,
            EXIT_BUSY,
            PRINT_BUSY,
            SNIPPING_BUSY,
            INVALID_SETTINGS,
        ] {
            assert!(messages.insert(start_error(Some(code))));
        }
        assert!(messages.insert(start_error(None)));
        assert_eq!(start_error(Some(1)), start_error(None));
        assert_eq!(start_error(Some(255)), start_error(None));
    }

    #[test]
    fn status_requires_a_versioned_valid_binding() {
        let hotkey = Settings::default().hotkey;
        assert_eq!(status_reply(hotkey), 0x4b01_0377);
        assert_eq!(decode_status(status_reply(hotkey) as usize), Ok(hotkey));
        for reply in [
            0,
            1,
            2,
            3,
            0x4b02_0377,
            0x4b01_0378,
            0x4b01_0877,
            usize::MAX,
        ] {
            assert!(decode_status(reply).is_err());
        }
    }
}
