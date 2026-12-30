//! Same-directory staging on a trusted local volume. Never replace a file.
//! A failed/aborted workflow deliberately leaves any partial file intact.
use kirizen::locale::tr;
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows_sys::Win32::{Foundation::GENERIC_WRITE, Storage::FileSystem::*};

pub fn failed() -> String {
    tr((
        "Check free space and choose a new local filename.",
        "Проверьте свободное место и выберите новое локальное имя.",
    ))
    .into()
}

pub fn create_error(error: std::io::Error) -> String {
    let message = match error.kind() {
        std::io::ErrorKind::PermissionDenied => tr((
            "Windows denied access when creating the recording file. Choose a writable folder.",
            "Windows запретила создание файла записи. Выберите папку с правом записи.",
        )),
        std::io::ErrorKind::AlreadyExists => tr((
            "The temporary recording name is already in use. Start again.",
            "Имя временного файла записи уже занято. Начните заново.",
        )),
        _ => tr((
            "Could not create the recording file. Check the destination and free space.",
            "Не удалось создать файл записи. Проверьте папку назначения и свободное место.",
        )),
    };
    match error.raw_os_error() {
        Some(code) => format!("{message} (Win32 {code})"),
        None => message.into(),
    }
}

/// Record only the generated basename and file ID, after exclusive creation.
/// A preflight, collision or other job's partial file cannot supply a hint.
#[derive(Default)]
pub struct Recovery(OnceLock<(OsString, FileId)>);

impl Recovery {
    pub fn created(&self, path: &Path, file: &File) {
        if let (Some(name), Ok(id)) = (path.file_name(), identity(file)) {
            let _ = self.0.set((name.to_owned(), id));
        }
    }

    /// The no-replace publication renames the original file in place.
    /// Recheck that identity before exposing its new path to consumers.
    pub fn matches(&self, file: &File) -> bool {
        self.0
            .get()
            .is_some_and(|(_, id)| identity(file).as_ref() == Ok(id))
    }

    /// Advisory only, after the writer has exited. Never open for playback,
    /// delete, or migrate a file based on this check.
    pub fn retained(&self, destination: &Path) -> Option<PathBuf> {
        let (name, id) = self.0.get()?;
        let path = destination.with_file_name(name);
        let gif = path.extension()?.eq_ignore_ascii_case("gif");
        let _pins = kirizen::export::recording_directory(&path, gif).ok()?;
        let file = Witness::open(&path).ok()?.0;
        let meta = file.metadata().ok()?;
        (identity(&file).ok()? == *id && meta.is_file() && meta.len() > 0).then_some(path)
    }
}

pub enum Finalized {
    Gif(File),
    Mp4(Witness),
}

const NO_FOLLOW: u32 = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;

/// Media Foundation owns the writer handle. Keep the original file alive
/// across its close so a recycled file ID cannot authenticate a replacement.
pub struct Witness(File);

impl Witness {
    /// Reserve the path first. DELETE access participates in sharing even
    /// before data is written. Deny rename until the encoder drops its pin.
    pub fn reserve(path: &Path) -> Result<File, String> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(NO_FOLLOW)
            .open(path)
            .map_err(create_error)
    }

    /// Take a second, metadata-only reference under the creation pin.
    /// This reference survives the encoder and permits exclusive reopen.
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(NO_FOLLOW)
            .open(path)
            .map_err(|_| failed())?;
        // Refuse an unsupported filesystem before recording starts.
        identity(&file)?;
        Ok(Self(file))
    }

    fn reopen(self, path: &Path) -> Result<File, String> {
        let file = OpenOptions::new()
            .access_mode(GENERIC_WRITE | DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(0)
            .custom_flags(NO_FOLLOW)
            .open(path)
            .map_err(|_| failed())?;
        // Compare both live handles and pass this very handle on to rename.
        if identity(&file)? != identity(&self.0)? {
            return Err(failed());
        }
        Ok(file)
    }
}

pub(super) type FileId = (u64, [u8; 16]);

pub(super) fn identity(file: &File) -> Result<FileId, String> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: File owns the handle through the synchronous query. The aligned
    // output has exactly the size and layout requested by FileIdInfo.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 || info.FileId.Identifier == [0; 16] || info.FileId.Identifier == [0xff; 16] {
        return Err(failed());
    }
    Ok((info.VolumeSerialNumber, info.FileId.Identifier))
}

pub struct Stage {
    _pins: Vec<File>,
    temp: PathBuf,
    destination: PathBuf,
    limit: u64,
}
pub(super) fn size_limit(gif: bool) -> u64 {
    if gif { 512 << 20 } else { 32u64 << 30 }
}

impl Stage {
    pub fn new(path: &Path, gif: bool) -> Result<Self, String> {
        let pins = kirizen::export::recording_directory(path, gif).map_err(|_| failed())?;
        if !matches!(path.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            return Err(failed());
        }
        let ext = if gif { "gif" } else { "mp4" };
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| failed())?
            .as_nanos();
        let temp = path.with_file_name(format!("Kirizen-{id}.incomplete.{ext}"));
        Ok(Self {
            _pins: pins,
            temp,
            destination: path.to_owned(),
            limit: size_limit(gif),
        })
    }
    pub fn path(&self) -> &Path {
        &self.temp
    }
    pub fn check(&self) -> Result<(), String> {
        // File metadata can be locked until MF closes its byte stream. Check free space
        // independently and enforce the output limit again before publication.
        let mut free = 0;
        let directory: Vec<_> = self
            .temp
            .parent()
            .ok_or_else(failed)?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        // SAFETY: local pinned parent string and output are live until return.
        if unsafe {
            GetDiskFreeSpaceExW(
                directory.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
            || free < 64 << 20
            || self
                .temp
                .symlink_metadata()
                .is_ok_and(|m| m.len() > self.limit)
        {
            return Err(failed());
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn publish(&self, finalized: Finalized) -> Result<(), String> {
        self.publish_if(finalized, || true)
    }

    pub fn publish_if(
        &self,
        finalized: Finalized,
        permit: impl FnOnce() -> bool,
    ) -> Result<(), String> {
        self.check()?;
        let f = match finalized {
            Finalized::Gif(file) => file,
            Finalized::Mp4(witness) => witness.reopen(&self.temp)?,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let forbidden = FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
        // SAFETY: this exclusive handle stays live through the query and rename.
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
            || info.nNumberOfLinks != 1
            || info.dwFileAttributes & forbidden != 0
        {
            return Err(failed());
        }
        let meta = f.metadata().map_err(|_| failed())?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > self.limit {
            return Err(failed());
        }
        f.sync_all().map_err(|_| failed())?;
        // A timeout or missing audio during even a very slow flush must be
        // able to veto publication until immediately before the final rename.
        if !permit() {
            return Err(failed());
        }
        kirizen::export::publish_recording(f, &self.destination).map_err(|_| {
            tr((
                "Could not publish the recording. Check the destination and free space.",
                "Не удалось сохранить запись. Проверьте папку назначения и свободное место.",
            ))
            .into()
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    fn fixture(name: &str, test: impl FnOnce(Stage)) {
        let dir = std::env::temp_dir().join(format!("kirizen-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let stage = Stage::new(&dir.join(name), name.ends_with(".gif")).unwrap();
        test(stage);
        fs::remove_dir(dir).unwrap();
    }

    fn staged(stage: &Stage, bytes: &[u8]) -> Finalized {
        let mut writer = File::options()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(stage.path())
            .unwrap();
        let witness = Witness::open(stage.path()).unwrap();
        writer.write_all(bytes).unwrap();
        Finalized::Mp4(witness)
    }

    #[test]
    fn reject_empty_oversized_and_hard_linked_stages() {
        fixture("limits.mp4", |mut stage| {
            for bytes in [b"".as_slice(), b"one"] {
                stage.limit = 2;
                let finalized = staged(&stage, bytes);
                assert!(stage.publish(finalized).is_err());
                assert!(!stage.destination.exists());
                assert_eq!(fs::read(stage.path()).unwrap(), bytes);
                fs::remove_file(stage.path()).unwrap();
            }
            stage.limit = 1024;
            let finalized = staged(&stage, b"one");
            let alias = stage.path().with_extension("alias");
            fs::hard_link(stage.path(), &alias).unwrap();
            assert!(stage.publish(finalized).is_err());
            assert!(!stage.destination.exists());
            assert_eq!(fs::read(&alias).unwrap(), b"one");
            assert_eq!(fs::read(stage.path()).unwrap(), b"one");
            fs::remove_file(alias).unwrap();
            fs::remove_file(stage.path()).unwrap();
        });
    }

    #[test]
    #[ignore = "requires permission to create a Windows file symlink"]
    fn reject_redirect_even_to_original_file() {
        fixture("redirect.mp4", |stage| {
            let finalized = staged(&stage, b"one");
            let moved = stage.path().with_extension("moved");
            fs::rename(stage.path(), &moved).unwrap();
            std::os::windows::fs::symlink_file(&moved, stage.path()).unwrap();
            assert!(stage.publish(finalized).is_err());
            assert!(!stage.destination.exists());
            assert!(stage.path().is_symlink());
            assert_eq!(fs::read(&moved).unwrap(), b"one");
            fs::remove_file(stage.path()).unwrap();
            fs::remove_file(moved).unwrap();
        });
    }

    #[test]
    fn veto_keeps_the_complete_stage_private() {
        fixture("veto.mp4", |stage| {
            let finalized = staged(&stage, b"ready");
            assert!(stage.publish_if(finalized, || false).is_err());
            assert!(!stage.destination.exists());
            assert_eq!(fs::read(stage.path()).unwrap(), b"ready");
            fs::remove_file(stage.path()).unwrap();
        });
    }

    #[test]
    fn destination_race() {
        fixture("race.mp4", |stage| {
            let finalized = staged(&stage, b"new");
            fs::write(&stage.destination, b"existing").unwrap();
            assert!(stage.publish(finalized).is_err());
            assert_eq!(fs::read(&stage.destination).unwrap(), b"existing");
            assert_eq!(fs::read(stage.path()).unwrap(), b"new");
            fs::remove_file(&stage.destination).unwrap();
            fs::remove_file(stage.path()).unwrap();
        });
    }

    #[test]
    fn output_denial_preserves_the_win32_code_without_recovery_advice() {
        let error = create_error(std::io::Error::from_raw_os_error(5));
        assert!(error.ends_with("(Win32 5)"));
        assert!(!error.contains("incomplete") && !error.contains("незавершён"));
    }

    #[test]
    fn recovery_requires_this_jobs_own_nonempty_file() {
        fixture("recover.mp4", |stage| {
            let recovery = Recovery::default();
            let file = Witness::reserve(stage.path()).unwrap();
            assert!(recovery.retained(&stage.destination).is_none());
            recovery.created(stage.path(), &file);
            drop(file);
            assert!(recovery.retained(&stage.destination).is_none());
            fs::write(stage.path(), b"partial").unwrap();
            assert_eq!(
                recovery.retained(&stage.destination).as_deref(),
                Some(stage.path())
            );
            let moved = stage.path().with_extension("moved");
            fs::rename(stage.path(), &moved).unwrap();
            assert!(recovery.retained(&stage.destination).is_none());
            fs::write(stage.path(), b"other").unwrap();
            assert!(recovery.retained(&stage.destination).is_none());
            fs::remove_file(stage.path()).unwrap();
            fs::remove_file(moved).unwrap();
        });
    }

    #[test]
    fn gif_remains_exclusive_through_publication() {
        fixture("exclusive.gif", |stage| {
            let recovery = Recovery::default();
            let mut gif =
                crate::animation::Animation::open(stage.path(), 2, 2, false, &recovery).unwrap();
            gif.frame(&[0; 16], 0, 1_000_000).unwrap();
            let finalized = gif.finish().unwrap();
            assert!(fs::rename(stage.path(), stage.path().with_extension("moved")).is_err());
            stage.publish(finalized).unwrap();
            assert!(recovery.retained(&stage.destination).is_none());
            assert!(!stage.path().exists());
            let bytes = fs::read(&stage.destination).unwrap();
            assert!(bytes.starts_with(b"GIF89a") && bytes.ends_with(b";"));
            fs::remove_file(&stage.destination).unwrap();
        });
    }
}
