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
const SUFFIX: &str = "experimental-linux-x86_64-full.tar.xz";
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
    "kirizen-recorder",
    "kirizen",
];

#[cfg(windows)]
const SINGLE: &str = "windows-x64-setup.exe";
#[cfg(target_os = "linux")]
const SINGLE: &str = "experimental-linux-x86_64.AppImage";
const MAX: usize = 32 << 20;
const SPKI: &[u8; 44] = include_bytes!("../release-1.der");
static OFFER: Mutex<Option<Offer>> = Mutex::new(None);
static READY: Mutex<Option<Staged>> = Mutex::new(None);
static LEASE: Mutex<Option<File>> = Mutex::new(None);
struct Offer {
    manifest: Vec<u8>,
    sig: Vec<u8>,
    recorder_only: bool,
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
    #[cfg(windows)]
    payload: Value,
    notes: String,
    #[cfg(target_os = "linux")]
    recorder_only: bool,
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
fn authenticate_for(
    raw: &[u8],
    sig: &[u8],
    key: &[u8],
    time: u64,
    suffix: &str,
    recorder_only: bool,
) -> Result<Release, ()> {
    authenticate_mode(raw, sig, key, time, suffix, recorder_only, false)
}
fn authenticate_mode(
    raw: &[u8],
    sig: &[u8],
    key: &[u8],
    time: u64,
    suffix: &str,
    recorder_only: bool,
    replay: bool,
) -> Result<Release, ()> {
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
        // An accepted intent is a local commit already in progress. Do not
        // strand a partially replaced tree if its network offer later expires.
        || issued >= expires
        || (!replay && time >= expires)
        || expires - issued > 180 * 86400
        || tag.len() > 96
        || tag == "0.1.2"
        || !version.build.is_empty()
        || if recorder_only {
            !cfg!(target_os = "linux") || suffix != SUFFIX || tag != CURRENT
        } else if replay && tag == CURRENT { false } else {
            !version
                .cmp_precedence(&Version::parse(CURRENT).map_err(|_| ())?)
                .is_gt()
        }
    {
        return Err(());
    }
    let count = match suffix {
        SUFFIX => MEMBERS.len(),
        SINGLE => 0,
        _ => return Err(()),
    };
    let name = format!("kirizen-{version}-{suffix}");
    let asset = m["assets"][&name].clone();
    if !(1..=MAX as u64).contains(&asset["size"].as_u64().ok_or(())?)
        || asset["files"].as_object().ok_or(())?.len() != count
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
    // Setup and the companion ZIP are built from the same seven files.
    // Bind post-install verification to that independent signed inventory.
    #[cfg(windows)]
    let payload = m["assets"][format!("kirizen-{version}-{SUFFIX}")]["files"].clone();
    #[cfg(windows)]
    if suffix == SINGLE
        && MEMBERS[..MEMBERS.len() - 1].iter().any(|name| {
            !payload[*name]
                .as_str()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        })
    {
        return Err(());
    }
    Ok(Release {
        #[cfg(windows)]
        payload,
        version,
        name,
        asset,
        notes,
        #[cfg(target_os = "linux")]
        recorder_only,
    })
}
fn authenticate(offer: &Offer) -> Result<Release, ()> {
    #[cfg(test)]
    let fixture = std::fs::read(root()?.join("fixture.pub")).ok();
    #[cfg(test)]
    let public = fixture.as_deref().unwrap_or(&SPKI[12..]);
    #[cfg(not(test))]
    let public = &SPKI[12..];
    authenticate_for(
        &offer.manifest,
        &offer.sig,
        public,
        now()?,
        client().ok_or(())?.1,
        offer.recorder_only,
    )
}
impl Release {
    fn verify(&self, bytes: &[u8]) -> Result<(), ()> {
        (self.asset["size"] == bytes.len() && self.asset["sha256"] == hash(bytes))
            .then_some(())
            .ok_or(())
    }
    fn install(&self, root: &Path, bytes: &[u8]) -> Result<(), ()> {
        self.verify(bytes)?;
        if self.name.ends_with(SINGLE) {
            #[cfg(windows)]
            {
                super::installed::upgrade(root, bytes, &self.version.to_string())?;
                let actual = journal::snapshot(root)?;
                return MEMBERS
                    .iter()
                    .zip(actual)
                    .all(|(name, digest)| self.payload[*name] == digest)
                    .then_some(())
                    .ok_or(());
            }
            #[cfg(target_os = "linux")]
            return Err(());
        }
        let mut files =
            archive::unpack(bytes, MEMBERS, self.name.strip_suffix(".tar.xz")).map_err(|_| ())?;
        for (name, data) in &files {
            if self.asset["files"][name] != hash(data) {
                return Err(());
            }
        }
        #[cfg(target_os = "linux")]
        if self.recorder_only {
            return transaction::add_recorder(root, &files).map_err(|_| ());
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
        // The published Linux launcher can only accept six named files.
        // On its first explicit check after migration, offer the signed
        // missing component separately. Never replace a same-version file.
        #[cfg(target_os = "linux")]
        let recorder_only = image_path().is_none()
            && !root()?
                .join("kirizen-recorder")
                .try_exists()
                .map_err(|_| ())?;
        #[cfg(windows)]
        let recorder_only = false;
        if recorder_only && mode != 0 {
            return Ok(t(
                "Choose Check for updates to add the recorder to this installation.",
                "Выберите проверку обновлений, чтобы добавить программу записи.",
            )
            .into());
        }
        let hint = if recorder_only {
            Some((Version::parse(CURRENT).map_err(|_| ())?, String::new()))
        } else {
            fetch()?
        };
        let Some((v, _)) = hint else {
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
        (
            Offer {
                manifest: download(&v, "update.json", LIMIT)?,
                sig: download(&v, "update.json.sig", 64)?,
                recorder_only,
            },
            Some(v),
        )
    };
    let release = authenticate(&offer)?;
    if hint.is_some_and(|v| v != release.version) {
        return Err(());
    }
    #[cfg(windows)]
    if release.name.ends_with(SINGLE) && super::installed::check(&root()?, CURRENT).is_err() {
        return Ok(format!(
            "Kirizen {CURRENT} → {}\n{}",
            release.version,
            t(
                "Use the signed Setup package manually. Only a registered per-user installation can upgrade here.",
                "Установите подписанный пакет вручную. Здесь обновляется только личная установка."
            )
        ));
    }
    #[cfg(target_os = "linux")]
    if release.name.ends_with(SINGLE) && image_runtime().is_err() {
        return Ok(t(
            "Cannot verify the running image. Reopen it from a private writable folder.",
            "Не удалось подтвердить образ. Запустите его снова из личной папки с правом записи.",
        )
        .into());
    }
    if mode <= 1 && offer.recorder_only {
        *OFFER.lock().map_err(|_| ())? = Some(offer);
        return Ok(t("+Download the signed package and add its missing recorder when Settings closes? Existing files must match exactly.","+Скачать подписанный пакет и установить недостающую программу записи при закрытии настроек? Остальные файлы должны совпадать.").into());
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
    // On Windows a nonempty result opens a modal notice, including while
    // Settings is closing. A successful unattended download needs no reply.
    // Keep diagnostics, explicit checks and GTK's status text unchanged.
    #[cfg(windows)]
    if mode == 2 {
        return Ok(String::new());
    }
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
    let portable = root.join("kirizen.portable").try_exists().map_err(|_| ())?;
    #[cfg(windows)]
    let path = root.join(if portable {
        "kirizen.portable"
    } else {
        "kirizen.installed"
    });
    #[cfg(not(windows))]
    let path = root;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let m = path.symlink_metadata().map_err(|_| ())?;
        if !m.is_file() || m.file_attributes() & 0x400 != 0 || (write && portable && m.len() != 0) {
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
#[cfg(target_os = "linux")]
pub(super) fn image_path() -> Option<PathBuf> {
    let appdir = PathBuf::from(std::env::var_os("APPDIR")?);
    let path = PathBuf::from(std::env::var_os("APPIMAGE")?);
    (path.is_absolute() && appdir.is_absolute() && root().ok()? == appdir.join("usr/bin"))
        .then_some(path)
}

#[cfg(target_os = "linux")]
#[path = "image.rs"]
mod image;
#[cfg(target_os = "linux")]
fn image_runtime() -> Result<PathBuf, ()> {
    image::runtime()
}

#[path = "journal.rs"]
mod journal;

/// Hold a shared, non-inheritable OS lock for this process's full lifetime.
pub fn lease() -> bool {
    let Ok(root) = root() else { return false };
    #[cfg(windows)]
    if matches!(root.join("kirizen.portable").try_exists(), Ok(false))
        && matches!(root.join("kirizen.installed").try_exists(), Ok(false))
    {
        return true;
    }
    #[cfg(target_os = "linux")]
    if let Some(path) = image_path() {
        use std::os::unix::fs::OpenOptionsExt;
        // Linux O_NOFOLLOW and O_NONBLOCK avoid symlinks and FIFO hangs.
        let Ok(file) = File::options()
            .read(true)
            .custom_flags(0o400000 | 0o4000)
            .open(&path)
        else {
            return false;
        };
        if !file.metadata().is_ok_and(|m| m.is_file())
            || file.try_lock_shared().is_err()
            || !image::matches_source(&path, &file)
        {
            return false;
        }
        *LEASE.lock().unwrap() = Some(file);
        return true;
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("KIRIZEN_APPIMAGE_PINNED").is_some() {
        return false;
    }
    let Ok(file) = lock(&root, false) else {
        return false;
    };
    match journal::pending(&root) {
        Ok(false) => {}
        Ok(true) => {
            drop(file);
            if journal::resume(&root).is_err() {
                #[cfg(all(windows, not(test)))]
                crate::locale::error(crate::locale::tr((
                    "Update recovery failed. Close other Kirizen windows and check folder permissions and free space.",
                    "Не удалось восстановить обновление. Закройте другие окна Kirizen и проверьте права на папку и свободное место.",
                )));
            }
            return false;
        }
        Err(()) => return false,
    }
    *LEASE.lock().unwrap() = Some(file);
    true
}
#[cfg(windows)]
fn windows_target(root: &Path) -> Result<(), ()> {
    if !root.join("kirizen.portable").try_exists().map_err(|_| ())? {
        return super::installed::check(root, CURRENT);
    }
    if root
        .join("kirizen.installed")
        .try_exists()
        .map_err(|_| ())?
    {
        return Err(());
    }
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
            .and_then(|r| windows_target(&r))
            .map_err(|_| "unrecognized installation")?;
        super::helper::spawn(&s.offer.manifest, &s.offer.sig, &s.bytes, s.auto)
            .map_err(|_| "handoff")?
    }
    Ok(())
}
#[cfg(windows)]
pub(super) fn retire_interrupted(
    meta: &[u8],
    sig: &[u8],
    bytes: &[u8],
    settings: &Path,
    pinned_image: &[u8],
    nonce: &[u8; 16],
) -> Result<(), ()> {
    let root = root()?;
    let _exclusive = lock(&root, true)?;
    super::installed::check(&root, CURRENT)?;
    let received = journal::Intent { meta, sig, bytes };
    journal::read(&root, |stored| {
        if settings != root.join("kirizen-settings.exe")
            || !stored.permits_retirement(&root, &received, pinned_image)
        {
            return Err(());
        }
        super::helper::retire_after_exit(settings, nonce, pinned_image);
        Ok(())
    })
}

#[cfg(windows)]
pub(super) fn apply_windows(
    meta: &[u8],
    sig: &[u8],
    bytes: &[u8],
    auto: bool,
    original: &[u8],
    nonce: &[u8; 16],
) -> Result<(), ()> {
    let root = root()?;
    // The Settings parent exits immediately after the handoff acknowledgement.
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        if let Ok(_exclusive) = lock(&root, true) {
            let replay = journal::pending(&root)?;
            if !replay || root.join("kirizen.portable").exists() {
                windows_target(&root)?;
            }
            let settings = root.join("kirizen-settings.exe");
            if settings.metadata().map_err(|_| ())?.len() > MAX as u64
                || digest::digest(&digest::SHA256, &std::fs::read(&settings).map_err(|_| ())?)
                    .as_ref()
                    != original
            {
                return Err(());
            }
            if auto && !crate::config::load().is_ok_and(|c| c.updates == 2) {
                return Err(());
            }
            let intent = journal::Intent { meta, sig, bytes };
            if replay {
                journal::read(&root, |stored| {
                    if intent != stored {
                        return Err(());
                    }
                    stored.complete(&root, true)
                })?;
            } else {
                intent.complete(&root, false)?;
            }
            // complete authenticated these exact metadata bytes, including
            // the companion ZIP inventory for Inno. Hold this same file
            // against modification and replacement across both launches.
            let manifest: Value = serde_json::from_slice(meta).map_err(|_| ())?;
            let version = manifest["version"].as_str().ok_or(())?;
            let asset = format!("kirizen-{version}-{SUFFIX}");
            let (_pinned, installed) = super::helper::image(&settings)?;
            if manifest["assets"][asset]["files"]["kirizen-settings.exe"] != hash(&installed) {
                return Err(());
            }
            super::helper::retire_after_exit(&settings, nonce, &installed);
            drop(_exclusive);
            // Only Settings initiates updates. Reopen its verified successor
            // once, including after an opted-in unattended install or replay.
            #[cfg(not(test))]
            if std::process::Command::new(settings)
                .arg(super::AFTER_UPDATE)
                .current_dir(&root)
                .spawn()
                .is_err()
            {
                // The authenticated transaction has already retired its journal.
                // Never suggest reinstalling or repeating a successful update.
                crate::locale::set_language(crate::config::load().unwrap_or_default().language);
                crate::locale::error(crate::locale::tr((
                    "Update installed. Could not reopen Settings. Open Kirizen Settings manually.",
                    "Обновление установлено. Не удалось повторно открыть настройки. Откройте настройки Kirizen вручную.",
                )));
            }
            return Ok(());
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
        let release = authenticate(&s.offer)?;
        if release.name.ends_with(SINGLE) {
            let path = image_runtime()?;
            let file = LEASE.lock().map_err(|_| ())?.take().ok_or(())?;
            file.try_lock().map_err(|_| ())?;
            release.verify(&s.bytes)?;
            return transaction::replace_image(&path, &file, &s.bytes).map_err(|_| ());
        }
        let root = root()?;
        LEASE.lock().map_err(|_| ())?.take();
        let _exclusive = lock(&root, true)?;
        use std::os::unix::fs::MetadataExt;
        let disk = root.join("kirizen").metadata().map_err(|_| ())?;
        let running = std::fs::metadata("/proc/self/exe").map_err(|_| ())?;
        if root.join("kirizen-recorder").try_exists().map_err(|_| ())? == s.offer.recorder_only
            || disk.uid() == 0
            || (running.dev(), running.ino()) != (disk.dev(), disk.ino())
        {
            return Err(());
        }
        if s.offer.recorder_only {
            return release.install(&root, &s.bytes);
        }
        journal::Intent {
            meta: &s.offer.manifest,
            sig: &s.offer.sig,
            bytes: &s.bytes,
        }
        .complete(&root, false)
    }
    i32::from(apply(policy).is_err())
}

#[cfg(test)]
#[path = "qualification.rs"]
mod qualification;
