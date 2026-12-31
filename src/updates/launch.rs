//! Short-lived Windows discovery. Only Settings can request a package.
use crate::{config, export::pin_local_parent};
use ring::digest::{SHA256, digest};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_OPEN_REPARSE_POINT, GetFileInformationByHandle,
};

const RETRY: u64 = 3600;
const SUCCESS: u64 = 24 * RETRY;

fn now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

fn state_path(early: bool) -> Option<PathBuf> {
    // Both companions share one slot. Keep state outside immutable packages,
    // separate for each installation and channel.
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let root = exe.parent()?.to_str()?;
    let key = digest(
        &SHA256,
        format!("Kirizen.Update.v1\0{root}\0{early}").as_bytes(),
    );
    let id = u128::from_be_bytes(key.as_ref()[..16].try_into().ok()?);
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Kirizen");
    let _pins = pin_local_parent(&dir).ok()?;
    if !dir.try_exists().ok()? {
        fs::create_dir(&dir).ok()?;
    }
    Some(dir.join(format!("update-{id:032x}.state")))
}

/// A non-blocking, exclusive check shared by automatic Settings and capture
/// launch requests. Dropping before finish leaves the shorter retry interval.
pub struct LaunchCheck {
    file: File,
    announced: String,
}

impl LaunchCheck {
    pub fn begin(early: bool) -> Option<Self> {
        Self::claim(&state_path(early)?, now()?)
    }

    fn claim(path: &Path, time: u64) -> Option<Self> {
        let _pins = pin_local_parent(path).ok()?;
        let mut file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(0)
            .open(path)
            .ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: this exclusive handle stays live throughout the query and
        // write. No links or directory substitutions are accepted.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
            || info.nNumberOfLinks != 1
            || info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)
                != 0
            || file.metadata().ok()?.len() > 256
        {
            return None;
        }
        let mut text = String::new();
        file.read_to_string(&mut text).ok()?;
        let mut announced = String::new();
        if !text.is_empty() {
            let mut fields = text.split(' ');
            let local = fields.next()?;
            let checked = fields.next()?.parse::<u64>().ok()?;
            let interval = match fields.next()? {
                "ok" => SUCCESS,
                "retry" => RETRY,
                _ => return None,
            };
            announced = fields.next()?.to_owned();
            if fields.next().is_some()
                || semver::Version::parse(local).is_err()
                || (!announced.is_empty() && semver::Version::parse(&announced).is_err())
                || (local == super::CURRENT
                    && time.checked_sub(checked).is_some_and(|age| age < interval))
            {
                return None;
            }
        }
        let mut check = Self { file, announced };
        check.record(time, false)?;
        Some(check)
    }

    fn record(&mut self, time: u64, success: bool) -> Option<()> {
        let status = if success { "ok" } else { "retry" };
        let data = format!("{} {time} {status} {}", super::CURRENT, self.announced);
        self.file.rewind().ok()?;
        self.file.write_all(data.as_bytes()).ok()?;
        self.file.set_len(data.len() as u64).ok()
    }

    pub fn finish(mut self, success: bool) {
        if let Some(time) = now() {
            let _ = self.record(time, success);
        }
    }
}

/// Run only in the interactive launch companion. No listener or Settings
/// window is involved in checking authenticated metadata.
pub fn check_on_launch(show: impl FnOnce(&str) -> bool) {
    let Ok(settings) = config::load() else { return };
    if settings.updates == 0 {
        return;
    }
    let early = settings.early_access;
    let Some(mut check) = LaunchCheck::begin(early) else {
        return;
    };
    let Ok(offer) = super::delivery::available_version(early) else {
        return;
    };
    if let Some(version) = offer
        && check.announced != version
        && config::load().is_ok_and(|s| s.updates != 0 && s.early_access == early)
        && show(&version)
    {
        check.announced = version;
    }
    check.finish(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_claim_excludes_concurrent_checks_and_survives_exit() {
        let path = std::env::temp_dir().join(format!("kirizen-check-{}", std::process::id()));
        File::create_new(&path).unwrap();
        let mut check = LaunchCheck::claim(&path, 100).unwrap();
        assert!(LaunchCheck::claim(&path, 100 + SUCCESS).is_none());
        check.announced = "99.0.0".into();
        check.record(100, true).unwrap();
        drop(check);
        assert!(LaunchCheck::claim(&path, 99 + SUCCESS).is_none());
        let next = LaunchCheck::claim(&path, 100 + SUCCESS).unwrap();
        assert_eq!(next.announced, "99.0.0");
        drop(next);
        assert!(LaunchCheck::claim(&path, 99 + SUCCESS + RETRY).is_none());
        assert!(LaunchCheck::claim(&path, 100 + SUCCESS + RETRY).is_some());
        fs::remove_file(path).unwrap();
    }
}
