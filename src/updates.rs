//! Settings-only discovery. GitHub descriptions are untrusted plain text.
//! There is deliberately no executable URL, installation or shell action here.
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

fn resolve(bytes: &[u8], early: bool, suffix: &str) -> Result<Option<(Version, String)>, ()> {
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
        if release["draft"] != false || release["prerelease"] != early {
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
            || (!early && !v.pre.is_empty())
            || !v.cmp_precedence(&current).is_gt()
            || matches!(tag, "0.1.1" | "0.1.2")
            || best
                .as_ref()
                .is_some_and(|(prev, _)| !v.cmp_precedence(prev).is_gt())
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
        best = Some((v, notes))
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
        "windows-x64-setup.exe"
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
        if std::env::var_os("APPIMAGE").is_some() {
            "experimental-linux-x86_64.AppImage"
        } else {
            "experimental-linux-x86_64.tar.xz"
        },
    ))
}

fn fetch() -> Result<Option<(Version, String)>, ()> {
    let (path, suffix) = client().ok_or(())?;
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    // No curlrc, credentials, redirects, file protocols or URL from a response.
    let mut child = cmd
        .env_remove("SSLKEYLOGFILE")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--connect-timeout",
            "4",
            "--max-time",
            "10",
            "--max-filesize",
            &LIMIT.to_string(),
            "--write-out",
            "%{http_code}",
            API,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| ())?;
    let mut bytes = Vec::new();
    let read = child.stdout.take().ok_or(()).and_then(|out| {
        out.take((LIMIT + 4) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| ())
    });
    if read.is_err() || bytes.len() > LIMIT + 3 {
        let _ = child.kill();
    }
    if !child.wait().map_err(|_| ())?.success() {
        return Err(());
    }
    read?;
    response(&bytes, suffix)
}
fn response(bytes: &[u8], suffix: &str) -> Result<Option<(Version, String)>, ()> {
    resolve(bytes.strip_suffix(b"200").ok_or(())?, true, suffix)
}
#[test]
fn only_complete_http_responses() {
    for body in [b"[]302", b"[]206", b"[]000"] {
        assert!(response(body, "test").is_err());
    }
    assert_eq!(response(b"[]200", "test"), Ok(None));
}

fn check(ru: bool, automatic: bool) -> String {
    let tr = |en, rus| if ru { rus } else { en };
    let info=match fetch(){
        Err(())=>tr("Could not check GitHub. Check your connection and system curl, then retry from Settings.","Не удалось проверить GitHub. Проверьте соединение и curl, повторите из настроек.").to_string(),
        Ok(None) if automatic=>return String::new(),
        Ok(None)=>tr("No newer early-access package found.","Новых пакетов раннего доступа нет.").to_string(),
        Ok(Some((v,notes)))=>format!("{} {v}\n{}\n\n{} {notes}",tr("Available","Доступна"),
         tr("Publisher unverified. Installation disabled.","Издатель не проверен. Установка отключена."),tr("GitHub notes (excerpt):","Описание на GitHub (фрагмент):"))
    };
    format!(
        "Kirizen {CURRENT} · {}\n\n{info}",
        tr("Early access", "Ранний доступ")
    )
}

#[cfg(windows)]
mod dialog {
    use super::*;
    use std::sync::Mutex;
    use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    pub const DONE: u32 = WM_APP + 28;
    static JOB: Mutex<Option<std::thread::JoinHandle<String>>> = Mutex::new(None);
    fn start(owner: HWND, ru: bool, auto: bool) {
        let addr = owner as usize;
        let mut job = JOB.lock().unwrap();
        if job.is_some() {
            drop(job);
            if !auto {
                crate::notice::show(
                    if ru {
                        "Проверка уже выполняется."
                    } else {
                        "Already checking GitHub."
                    },
                    MB_OK,
                );
            }
            return;
        }
        *job = std::thread::Builder::new()
            .spawn(move || {
                let result = check(ru, auto);
                // SAFETY: post a wakeup only, never pass pointers through the message.
                unsafe {
                    PostMessageW(addr as HWND, DONE, 0, 0);
                }
                result
            })
            .ok();
        if job.is_none() {
            drop(job);
            crate::notice::show(
                if ru {
                    "Не удалось начать проверку."
                } else {
                    "Could not start check."
                },
                MB_OK,
            );
        }
    }
    pub fn show(owner: HWND, ru: bool) {
        start(owner, ru, false)
    }
    pub fn opportunistic(owner: HWND, ru: bool, policy: u8) {
        if matches!(policy, 1 | 2) {
            start(owner, ru, true)
        }
    }
    pub fn finish(display: bool) {
        let job = JOB.lock().unwrap().take();
        if let Some(task) = job
            && let Ok(message) = task.join()
            && display
            && !message.is_empty()
        {
            crate::notice::show(&message, MB_OK);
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
    let text = std::panic::catch_unwind(|| check(ru != 0, auto != 0)).unwrap_or_default();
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
            release("0.2.0", false),
            draft,
            release("0.1.10-rc.2", true),
            release("0.1.10-rc.10", true),
            release("0.1.9", true),
        ])
        .unwrap();
        assert_eq!(
            resolve(&data, true, "test").unwrap().unwrap(),
            (Version::parse("0.1.10-rc.10").unwrap(), "Note".into())
        );
        assert_eq!(
            resolve(&data, false, "test")
                .unwrap()
                .unwrap()
                .0
                .to_string(),
            "0.2.0"
        );
        assert_eq!(resolve(&data, true, "other"), Ok(None));
    }
    #[test]
    fn private_old_and_invalid() {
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
