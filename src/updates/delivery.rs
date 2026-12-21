//! Signed early-access releases. API metadata is only an untrusted version hint.
use super::{CURRENT, LIMIT, archive, client, fetch, get, transaction};
use ring::{digest, signature};
use semver::Version;
use serde_json::Value;
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
const SUFFIX: &str = "windows-x64-portable.zip";
#[cfg(not(windows))]
const SUFFIX: &str = "experimental-linux-x86_64.tar.xz";
#[cfg(windows)]
const MEMBERS: &[&str] = &[
    "LICENSE",
    "THIRD_PARTY_NOTICES.txt",
    "USAGE.md",
    "kirizen.exe",
    "kirizen-listener.exe",
    "kirizen-recorder.exe",
    "kirizen-settings.exe",
    "kirizen.portable",
];
#[cfg(not(windows))]
const MEMBERS: &[&str] = &[
    "LICENSE",
    "THIRD_PARTY_NOTICES.txt",
    "USAGE.md",
    "DEPENDENCIES.md",
    "check-runtime.sh",
    "kirizen",
];

const MAX: usize = 32 << 20;
const SPKI: &[u8; 44] = include_bytes!("../release-1.der");
static OFFER: Mutex<Option<Offer>> = Mutex::new(None);
static READY: Mutex<Option<Staged>> = Mutex::new(None);
static LEASE: Mutex<Option<File>> = Mutex::new(None);
struct Offer {
    manifest: Vec<u8>,
    sig: Vec<u8>,
}
struct Staged {
    offer: Offer,
    bytes: Vec<u8>,
    auto: bool,
}
struct Release {
    version: Version,
    name: String,
    asset: Value,
    notes: String,
}
fn now() -> Result<u64, ()> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ())?
        .as_secs())
}
fn hash(data: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for b in digest::digest(&digest::SHA256, data).as_ref() {
        write!(out, "{b:02x}").unwrap()
    }
    out
}
fn authenticate(raw: &[u8], sig: &[u8], key: &[u8], time: u64) -> Result<Release, ()> {
    if raw.len() > LIMIT {
        return Err(());
    }
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(raw, sig)
        .map_err(|_| ())?;
    let m: Value = serde_json::from_slice(raw).map_err(|_| ())?;
    let issued = m["issued"].as_u64().ok_or(())?;
    let expires = m["expires"].as_u64().ok_or(())?;
    let tag = m["version"].as_str().ok_or(())?;
    let version = Version::parse(tag).map_err(|_| ())?;
    if m["schema"] != 1
        || m["project"] != "Mai-kun/Kirizen"
        || m["channel"] != "early-access"
        || issued > time
        || time >= expires
        || expires - issued > 180 * 86400
        || tag.len() > 96
        || matches!(tag, "0.1.1" | "0.1.2")
        || !version.build.is_empty()
        || !version
            .cmp_precedence(&Version::parse(CURRENT).map_err(|_| ())?)
            .is_gt()
    {
        return Err(());
    }
    let name = format!("kirizen-{version}-{SUFFIX}");
    let asset = m["assets"][&name].clone();
    if !(1..=MAX as u64).contains(&asset["size"].as_u64().ok_or(())?)
        || asset["files"].as_object().ok_or(())?.len() != MEMBERS.len()
    {
        return Err(());
    }
    let notes = m["notes"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    Ok(Release {
        version,
        name,
        asset,
        notes,
    })
}
impl Release {
    fn verify(&self, bytes: &[u8]) -> Result<(), ()> {
        (self.asset["size"] == bytes.len() && self.asset["sha256"] == hash(bytes))
            .then_some(())
            .ok_or(())
    }
    fn install(&self, root: &Path, bytes: &[u8]) -> Result<(), ()> {
        self.verify(bytes)?;
        let mut files =
            archive::unpack(bytes, MEMBERS, self.name.strip_suffix(".tar.xz")).map_err(|_| ())?;
        for (name, data) in &files {
            if self.asset["files"][name] != hash(data) {
                return Err(());
            }
        }
        if cfg!(windows) {
            files.pop();
        }
        transaction::install(root, &files, &MEMBERS[..files.len()]).map_err(|_| ())
    }
}
fn download(v: &Version, name: &str, limit: usize) -> Result<Vec<u8>, ()> {
    get(
        &format!("https://github.com/Mai-kun/Kirizen/releases/download/v{v}/{name}"),
        limit,
        true,
    )
}
fn run(ru: bool, mode: u8) -> Result<String, ()> {
    let t = |a, b| if ru { b } else { a };
    if READY.lock().map_err(|_| ())?.is_some() {
        return Ok(t(
            "Already staged. Close Settings to apply.",
            "Уже загружено. Закройте настройки для установки.",
        )
        .into());
    }
    let (offer, hint) = if mode == 3 {
        (OFFER.lock().map_err(|_| ())?.take().ok_or(())?, None)
    } else {
        *OFFER.lock().map_err(|_| ())? = None;
        let Some((v, _)) = fetch()? else {
            return Ok(if mode == 0 {
                format!(
                    "Kirizen {CURRENT}\n{}",
                    t(
                        "No newer early-access package found.",
                        "Новых пакетов раннего доступа нет."
                    )
                )
            } else {
                String::new()
            });
        };
        if client().ok_or(())?.1 != SUFFIX {
            return Ok(format!(
                "Kirizen {CURRENT} → {v}\n{}",
                t(
                    "Use a verified manual installer for this format.",
                    "Установите проверенный пакет вручную."
                )
            ));
        }
        (
            Offer {
                manifest: download(&v, "update.json", LIMIT)?,
                sig: download(&v, "update.json.sig", 64)?,
            },
            Some(v),
        )
    };
    let release = authenticate(&offer.manifest, &offer.sig, &SPKI[12..], now()?)?;
    if hint.is_some_and(|v| v != release.version) {
        return Err(());
    }
    if mode <= 1 {
        *OFFER.lock().map_err(|_| ())? = Some(offer);
        return Ok(format!(
            "+Kirizen {CURRENT} → {}\n{}\n\n{}",
            release.version,
            release.notes,
            t(
                "Download this signed update and apply when Settings closes? Exit other Kirizen processes first.",
                "Скачать подписанное обновление и применить при закрытии настроек? Сначала завершите другие процессы Kirizen."
            )
        ));
    }
    if !matches!(mode, 2 | 3) {
        return Err(());
    }
    let bytes = download(
        &release.version,
        &release.name,
        release.asset["size"].as_u64().ok_or(())? as usize,
    )?;
    release.verify(&bytes)?;
    *READY.lock().map_err(|_| ())? = Some(Staged {
        offer,
        bytes,
        auto: mode == 2,
    });
    Ok(t("Update verified. Exit other Kirizen processes, then close Settings to apply.","Обновление проверено. Завершите другие процессы Kirizen и закройте настройки для установки.").into())
}
pub(super) fn check(ru: bool, mode: u8) -> String {
    let result = run(ru, mode);
    if super::CANCEL.load(std::sync::atomic::Ordering::Acquire) {
        if let Ok(mut stage) = READY.lock() {
            stage.take();
        }
        return if ru {
            "Обновление отменено."
        } else {
            "Update canceled."
        }
        .into();
    }
    result.unwrap_or_else(|_|if ru{"Проверка или загрузка не удалась. Проверьте соединение, часы и curl. Повторите из настроек. Ничего не установлено."}else{"Check, download or signature verification failed. Check connectivity, clock and curl, then retry in Settings. Nothing installed."}.into())
}
fn root() -> Result<PathBuf, ()> {
    std::env::current_exe()
        .map_err(|_| ())?
        .parent()
        .map(Path::to_owned)
        .ok_or(())
}
fn lock(root: &Path, write: bool) -> Result<File, ()> {
    #[cfg(windows)]
    let path = root.join("kirizen.portable");
    #[cfg(not(windows))]
    let path = root;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let m = path.symlink_metadata().map_err(|_| ())?;
        if !m.is_file() || m.file_attributes() & 0x400 != 0 || (write && m.len() != 0) {
            return Err(());
        }
    }
    let file = File::open(path).map_err(|_| ())?;
    if write {
        file.try_lock()
    } else {
        file.try_lock_shared()
    }
    .map_err(|_| ())?;
    Ok(file)
}
/// Hold a shared, non-inheritable OS lock for this process's full lifetime.
pub fn lease() -> bool {
    let Ok(root) = root() else { return false };
    #[cfg(windows)]
    if matches!(root.join("kirizen.portable").try_exists(), Ok(false)) {
        return true;
    }
    let Ok(file) = lock(&root, false) else {
        return false;
    };
    *LEASE.lock().unwrap() = Some(file);
    true
}
#[cfg(windows)]
fn portable(root: &Path) -> Result<(), ()> {
    transaction::validate(root).map_err(|_| ())?;
    if root
        .join("kirizen.portable")
        .symlink_metadata()
        .map_err(|_| ())?
        .len()
        != 0
    {
        return Err(());
    }
    for entry in root.read_dir().map_err(|_| ())? {
        let n = entry
            .map_err(|_| ())?
            .file_name()
            .to_string_lossy()
            .to_ascii_lowercase();
        if n.starts_with("unins") && (n.ends_with(".exe") || n.ends_with(".dat")) {
            return Err(());
        }
    }
    Ok(())
}
#[cfg(windows)]
pub(super) fn discard() {
    READY.lock().unwrap().take();
}
#[cfg(windows)]
pub fn commit() -> Result<(), &'static str> {
    if let Some(s) = READY.lock().unwrap().take() {
        if s.auto && !crate::config::load().is_ok_and(|c| c.updates == 2) {
            return Ok(());
        }
        root()
            .and_then(|r| portable(&r))
            .map_err(|_| "not portable")?;
        super::helper::spawn(&s.offer.manifest, &s.offer.sig, &s.bytes, s.auto)
            .map_err(|_| "handoff")?
    }
    Ok(())
}
#[cfg(windows)]
pub(super) fn apply_windows(
    meta: &[u8],
    sig: &[u8],
    bytes: &[u8],
    auto: bool,
    original: &[u8],
) -> Result<(), ()> {
    let root = root()?;
    // The Settings parent exits immediately after the handoff acknowledgement.
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        if let Ok(_exclusive) = lock(&root, true) {
            portable(&root)?;
            let settings = root.join("kirizen-settings.exe");
            if settings.metadata().map_err(|_| ())?.len() > MAX as u64
                || digest::digest(&digest::SHA256, &std::fs::read(settings).map_err(|_| ())?)
                    .as_ref()
                    != original
            {
                return Err(());
            }
            if auto && !crate::config::load().is_ok_and(|c| c.updates == 2) {
                return Err(());
            }
            #[cfg(test)]
            let test = std::fs::read(root.join("fixture.pub")).ok();
            #[cfg(test)]
            let key = test.as_deref().unwrap_or(&SPKI[12..]);
            #[cfg(not(test))]
            let key = &SPKI[12..];
            return authenticate(meta, sig, key, now()?)?.install(&root, bytes);
        }
    }
    Err(())
}
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
extern "C" fn kz_lease() -> i32 {
    i32::from(!lease())
}
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
extern "C" fn kz_update_commit(policy: i32) -> i32 {
    fn apply(policy: i32) -> Result<(), ()> {
        let Some(s) = READY.lock().map_err(|_| ())?.take() else {
            return Ok(());
        };
        if super::CANCEL.load(std::sync::atomic::Ordering::Acquire) || s.auto && policy != 2 {
            return Ok(());
        }
        if client().ok_or(())?.1 != SUFFIX {
            return Err(());
        }
        let root = root()?;
        LEASE.lock().map_err(|_| ())?.take();
        let _exclusive = lock(&root, true)?;
        use std::os::unix::fs::MetadataExt;
        let disk = root.join("kirizen").metadata().map_err(|_| ())?;
        let running = std::fs::metadata("/proc/self/exe").map_err(|_| ())?;
        if root.join("kirizen-recorder").try_exists().map_err(|_| ())?
            || disk.uid() == 0
            || (running.dev(), running.ino()) != (disk.dev(), disk.ino())
        {
            return Err(());
        }
        authenticate(&s.offer.manifest, &s.offer.sig, &SPKI[12..], now()?)?.install(&root, &s.bytes)
    }
    i32::from(apply(policy).is_err())
}

#[cfg(test)]
#[path = "qualification.rs"]
mod qualification;
