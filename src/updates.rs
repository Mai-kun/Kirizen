//! GitHub discovery and authenticated portable delivery. Interactive launches check metadata only.
#[cfg(windows)]
mod launch;
#[cfg(windows)]
pub use launch::{LaunchCheck, check_on_launch};
mod archive;
mod delivery;
#[cfg(windows)]
mod helper;
#[cfg(windows)]
mod installed;
mod transaction;
use delivery::check;
#[cfg(windows)]
pub use delivery::commit;
pub use delivery::lease;
#[cfg(windows)]
pub use helper::dispatch;
#[cfg(windows)]
const AFTER_UPDATE: &str = "--after-update";
use semver::Version;
use serde_json::Value;
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LIMIT: usize = 2 * 1024 * 1024;
const API: &str = "https://api.github.com/repos/Mai-kun/Kirizen/releases?per_page=100";

fn resolve(bytes: &[u8], early: bool, suffix: &str) -> Result<Option<(Version, String, bool)>, ()> {
    if bytes.len() > LIMIT {
        return Err(());
    }
    let current = Version::parse(CURRENT).map_err(|_| ())?;
    let list: Value = serde_json::from_slice(bytes).map_err(|_| ())?;
    let mut best = None;
    let entries = list.as_array().ok_or(())?;
    // Never present a partial page as an authoritative latest version.
    if entries.len() >= 100 {
        return Err(());
    }
    for release in entries {
        let Some(pre) = release["prerelease"].as_bool() else {
            continue;
        };
        if release["draft"] != false || (!early && pre) {
            continue;
        }
        let Some(tag) = release["tag_name"]
            .as_str()
            .and_then(|v| v.strip_prefix('v'))
        else {
            continue;
        };
        if tag.len() > 96 {
            continue;
        }
        let Ok(v) = Version::parse(tag) else { continue };
        if !v.build.is_empty()
            || (!pre && !v.pre.is_empty())
            || !v.cmp_precedence(&current).is_gt()
            || tag == "0.1.2"
            || best
                .as_ref()
                .is_some_and(|(prev, _, _)| !v.cmp_precedence(prev).is_gt())
        {
            continue;
        }
        let name = format!("kirizen-{v}-{suffix}");
        let mut assets = release["assets"]
            .as_array()
            .ok_or(())?
            .iter()
            .filter(|a| a["name"] == name && a["state"] == "uploaded");
        if assets.next().is_none() || assets.next().is_some() {
            continue;
        }
        let notes = release["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| {
                !c.is_control()
                    && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{ffff}')
            })
            .take(140)
            .collect::<String>();
        best = Some((v, notes, pre))
    }
    Ok(best)
}

#[cfg(windows)]
fn client() -> Option<(PathBuf, &'static str)> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let mut dir = [0u16; 512];
    // SAFETY: the OS writes at most the supplied number of wide characters.
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            dir.as_mut_ptr(),
            dir.len() as u32,
        )
    } as usize;
    if n == 0 || n >= dir.len() {
        return None;
    }
    let suffix = if std::env::current_exe()
        .ok()?
        .with_file_name("kirizen.portable")
        .try_exists()
        .ok()?
    {
        "windows-x64-portable.zip"
    } else {
        "windows-x64-manual-setup.exe"
    };
    Some((
        PathBuf::from(OsString::from_wide(&dir[..n])).join("curl.exe"),
        suffix,
    ))
}

#[cfg(not(windows))]
fn client() -> Option<(PathBuf, &'static str)> {
    Some((
        "/usr/bin/curl".into(),
        if delivery::image_path().is_some() {
            "experimental-linux-x86_64.AppImage"
        } else {
            "experimental-linux-x86_64-full.tar.xz"
        },
    ))
}

fn fetch(early: bool) -> Result<Option<(Version, String, bool)>, ()> {
    let (_, suffix) = client().ok_or(())?;
    resolve(&get(API, LIMIT, false)?, early, suffix)
}
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(windows)]
static PHASE: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
fn phase(n: usize) {
    PHASE.store(n, Ordering::Release);
    if n == 1 {
        RECEIVED.store(0, Ordering::Release);
    }
}
static CANCEL: AtomicBool = AtomicBool::new(false);
static RECEIVED: AtomicUsize = AtomicUsize::new(0);
static CURL: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
// Settings serializes jobs. A caller can cancel only the child it launched.
#[cfg_attr(target_os = "linux", unsafe(no_mangle))]
extern "C" fn kz_transfer(cancel: i32) -> usize {
    if cancel > 0 {
        CANCEL.store(true, Ordering::Release);
        if let Ok(mut slot) = CURL.lock()
            && let Some(proc) = slot.as_mut()
        {
            let _ = proc.kill();
        }
    } else if cancel < 0 {
        CANCEL.store(false, Ordering::Release);
        RECEIVED.store(0, Ordering::Release);
    }
    RECEIVED.load(Ordering::Acquire)
}
fn get(url: &str, limit: usize, redirect: bool) -> Result<Vec<u8>, ()> {
    if CANCEL.load(Ordering::Acquire) {
        return Err(());
    }
    #[cfg(all(windows, test))]
    if let Ok(exe) = std::env::current_exe()
        && exe.file_name().is_some_and(|n| n == "kirizen-settings.exe")
    {
        // A copied test harness never makes a network request. Only these
        // four fixed local inputs can supply responses to its release client.
        let read = |name: &str| std::fs::read(exe.with_file_name(name)).map_err(|_| ());
        let raw = read("update.json")?;
        let doc: Value = serde_json::from_slice(&raw).map_err(|_| ())?;
        let tag = doc["version"].as_str().ok_or(())?;
        let asset = format!("kirizen-{tag}-{}", client().ok_or(())?.1);
        let bytes = if url == API {
            serde_json::to_vec(&serde_json::json!([{"tag_name":format!("v{tag}"),"prerelease":true,"draft":false,"assets":[{"state":"uploaded","name":asset}]}])).map_err(|_| ())?
        } else {
            match url.rsplit('/').next().ok_or(())? {
                "update.json" => raw,
                "update.json.sig" => read("update.json.sig")?,
                file if file == asset => read("package")?,
                _ => return Err(()),
            }
        };
        return (bytes.len() <= limit).then_some(bytes).ok_or(());
    }
    let (path, _) = client().ok_or(())?;
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    // Only GitHub assets may redirect over HTTPS. No curlrc or shell.
    cmd.arg("-q");
    if redirect {
        cmd.args(["--location", "--max-redirs", "3", "--proto-redir", "=https"]);
    }
    let mut child = cmd
        .env_remove("SSLKEYLOGFILE")
        .args([
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--connect-timeout",
            "4",
            "--max-time",
            if redirect { "90" } else { "10" },
            "--max-filesize",
            &limit.to_string(),
            "--write-out",
            "%{http_code}",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| ())?;
    let mut bytes = Vec::new();
    let mut pipe = child.stdout.take().ok_or(())?;
    *CURL.lock().map_err(|_| ())? = Some(child);
    let read = (|| {
        let mut buf = [0; 16384];
        while bytes.len() <= limit + 3 && !CANCEL.load(Ordering::Acquire) {
            let n = pipe.read(&mut buf).map_err(|_| ())?;
            if n == 0 {
                return Ok(());
            }
            RECEIVED.fetch_add(n, Ordering::Relaxed);
            bytes.extend_from_slice(&buf[..n]);
        }
        Err(())
    })();
    drop(pipe);
    let mut child = CURL.lock().map_err(|_| ())?.take().ok_or(())?;
    if read.is_err() || bytes.len() > limit + 3 {
        let _ = child.kill();
    }
    if !child.wait().map_err(|_| ())?.success() {
        return Err(());
    }
    read?;
    bytes.strip_suffix(b"200").map(|v| v.to_vec()).ok_or(())
}
#[cfg(test)]
fn response(bytes: &[u8], suffix: &str) -> Result<Option<(Version, String, bool)>, ()> {
    resolve(bytes.strip_suffix(b"200").ok_or(())?, true, suffix)
}
#[test]
fn only_complete_http_responses() {
    for body in [b"[]302", b"[]206", b"[]000"] {
        assert!(response(body, "test").is_err());
    }
    assert_eq!(response(b"[]200", "test"), Ok(None));
}

#[cfg(windows)]
mod dialog {
    use super::*;
    use std::sync::Mutex;
    use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    pub const DONE: u32 = WM_APP + 28;
    type Job = (usize, bool, u8, std::thread::JoinHandle<String>);
    static JOB: Mutex<Option<Job>> = Mutex::new(None);
    fn start(owner: HWND, ru: bool, mode: u8) {
        let addr = owner as usize;
        let mut job = JOB.lock().unwrap();
        if job.is_some() {
            drop(job);
            if mode == 0 {
                let kb = kz_transfer(0) / 1024;
                let msg = if ru {
                    format!("Получено {kb} КиБ. Отменить обновление?")
                } else {
                    format!("Received {kb} KiB. Cancel this update?")
                };
                if crate::notice::show(&msg, MB_YESNO | MB_DEFBUTTON2) == IDYES {
                    kz_transfer(1);
                    delivery::discard();
                }
            }
            return;
        }
        phase(0);
        kz_transfer(-1);
        *job = std::thread::Builder::new()
            .spawn(move || {
                let result = check(ru, mode);
                // SAFETY: post a wakeup only, never pass pointers through the message.
                unsafe {
                    PostMessageW(addr as HWND, DONE, 0, 0);
                }
                result
            })
            .ok()
            .map(|task| (addr, ru, mode, task));
        if job.is_some() {
            // SAFETY: the owner thread removes this timer when the worker finishes.
            unsafe {
                SetTimer(owner, UPDATE_TIMER, 150, None);
            }
        } else {
            drop(job);
            crate::notice::show(
                if ru {
                    "Не удалось начать проверку."
                } else {
                    "Could not start check."
                },
                MB_ICONERROR,
            );
        }
    }
    pub const UPDATE_TIMER: usize = 21;
    pub fn progress(ru: bool) -> Option<String> {
        JOB.lock().ok()?.as_ref()?;
        let t = |a, b| if ru { b } else { a };
        Some(match PHASE.load(Ordering::Acquire) {
            1 => format!(
                "{} {} {}",
                t("Downloaded", "Загружено"),
                kz_transfer(0) / 1024,
                t("KiB", "КиБ")
            ),
            2 => t("Verifying package…", "Проверка пакета…").into(),
            3 => t("Preparing update…", "Подготовка обновления…").into(),
            _ => t("Checking for updates…", "Проверка обновлений…").into(),
        })
    }
    pub fn show(owner: HWND, ru: bool) {
        start(owner, ru, 0)
    }
    pub fn opportunistic(owner: HWND, ru: bool, policy: u8) {
        // The helper reopened Settings after a verified install. Don't chain
        // another automatic download on that launch. Manual checks still work.
        if matches!(policy, 1 | 2) && !std::env::args_os().skip(1).any(|arg| arg == AFTER_UPDATE) {
            start(owner, ru, policy)
        }
    }
    pub fn finish(display: bool) {
        let job = JOB.lock().unwrap().take();
        if !display && job.as_ref().is_some_and(|job| job.2 < 2) {
            kz_transfer(1);
        }
        if let Some((addr, ..)) = &job {
            // SAFETY: only remove the Settings-owned job timer.
            unsafe {
                KillTimer(*addr as HWND, UPDATE_TIMER);
            }
        }
        if let Some((addr, ru, mode, task)) = job
            && let Ok(message) = task.join()
            && (display || mode >= 2)
            && !message.is_empty()
        {
            if let Some(prompt) = message.strip_prefix('+') {
                if display
                    && crate::notice::confirm(
                        prompt,
                        if ru {
                            "Доступно обновление Kirizen"
                        } else {
                            "Kirizen update available"
                        },
                        if ru { "Обновить" } else { "Update" },
                        if ru { "Позже" } else { "Later" },
                    )
                {
                    start(addr as HWND, ru, 3)
                }
            } else {
                crate::notice::show(&message, MB_OK);
            }
        }
    }
}
#[cfg(windows)]
pub use dialog::*;

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
/// # Safety
/// Caller must supply a writable, exclusive 2048-byte output for this call.
unsafe extern "C" fn kz_update_check(ru: i32, auto: i32, out: *mut u8) {
    let text = std::panic::catch_unwind(|| check(ru != 0, u8::try_from(auto).unwrap_or(0)))
        .unwrap_or_default();
    let bytes = if text.len() < 2048 {
        text.as_bytes()
    } else {
        b""
    };
    // SAFETY: borrowed output is distinct from this thread's local string.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
        out.add(bytes.len()).write(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(v: &str, pre: bool) -> Value {
        serde_json::json!({"tag_name":format!("v{v}"),"prerelease":pre,"draft":false,"body":"Note\u{202e}\n","assets":[{"name":format!("kirizen-{v}-test"),"state":"uploaded"}]})
    }
    #[test]
    fn channels_and_precedence() {
        let mut draft = release("1.0.0", true);
        draft["draft"] = true.into();
        let data = serde_json::to_vec(&vec![
            release("0.3.0", false),
            draft,
            release("0.2.10-rc.2", true),
            release("0.2.10-rc.10", true),
            release("0.2.9", true),
        ])
        .unwrap();
        assert_eq!(
            resolve(&data, true, "test").unwrap().unwrap(),
            (Version::parse("0.3.0").unwrap(), "Note".into(), false)
        );
        assert_eq!(
            resolve(&data, false, "test")
                .unwrap()
                .unwrap()
                .0
                .to_string(),
            "0.3.0"
        );
        assert_eq!(resolve(&data, true, "other"), Ok(None));
        let bridge = serde_json::to_vec(&[
            release(CURRENT, false),
            release("0.3.0-rc.2", true),
            release("0.3.0-rc.10", true),
            release("0.4.0-rc.1", false),
        ])
        .unwrap();
        assert_eq!(resolve(&bridge, false, "test"), Ok(None));
        assert_eq!(
            resolve(&bridge, true, "test")
                .unwrap()
                .unwrap()
                .0
                .to_string(),
            "0.3.0-rc.10"
        );
    }
    #[test]
    fn private_old_and_invalid() {
        // Public 0.1.1 rejects itself through precedence. The original signed
        // 0.1.0 build also rejected it through an immutable private-version rule.
        for tag in [
            "0.1.1",
            "0.1.2",
            "0.0.9",
            "0.1.0",
            "0.1.0+build",
            "01.2.3",
            "../2.3.4",
        ] {
            assert_eq!(
                resolve(
                    &serde_json::to_vec(&[release(tag, true)]).unwrap(),
                    true,
                    "test"
                ),
                Ok(None)
            );
        }
        assert!(resolve(b"{}", true, "test").is_err());
        assert!(resolve(&vec![b' '; LIMIT + 1], true, "test").is_err());
    }
}
