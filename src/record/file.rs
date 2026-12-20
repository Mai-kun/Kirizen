//! Same-directory staging on a trusted local volume. Never replace a file.
//! A failed/aborted workflow deliberately leaves any partial file intact.
use kirizen::locale::tr;
use std::{
    fs::{File, OpenOptions},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::*;

pub fn failed() -> String {
    tr(("Check free space and choose a new local filename. An incomplete file may remain.","Проверьте свободное место и выберите новое локальное имя. Может остаться незавершённый файл.")).into()
}
pub struct Stage {
    _pins: Vec<File>,
    temp: PathBuf,
    destination: PathBuf,
    limit: u64,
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
            limit: if gif { 512 << 20 } else { 32u64 << 30 },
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
    pub fn publish(&self) -> Result<(), String> {
        self.check()?;
        let f = OpenOptions::new()
            .access_mode(windows_sys::Win32::Foundation::GENERIC_WRITE | DELETE)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
            .open(&self.temp)
            .map_err(|_| failed())?;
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
        kirizen::export::publish_recording(f, &self.destination).map_err(|_| failed())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn reject_short_or_aliased_staging() {
        let path = std::env::temp_dir().join(format!("kirizen-link-{}.gif", std::process::id()));
        let mut stage = super::Stage::new(&path, true).unwrap();
        drop(std::fs::File::create_new(stage.path()).unwrap());
        assert!(stage.publish().is_err());
        std::fs::write(stage.path(), b"one").unwrap();
        stage.limit = 2;
        assert!(stage.publish().is_err());
        stage.limit = 1024;
        let alias = stage.path().with_extension("alias");
        std::fs::hard_link(stage.path(), &alias).unwrap();
        assert!(stage.publish().is_err());
        assert!(!path.exists());
        std::fs::remove_file(alias).unwrap();
        std::fs::remove_file(stage.path()).unwrap();
    }
    #[test]
    fn destination_race() {
        let path = std::env::temp_dir().join(format!("kirizen-race-{}.gif", std::process::id()));
        let stage = super::Stage::new(&path, true).unwrap();
        std::fs::write(stage.path(), b"new").unwrap();
        let file = std::fs::File::create_new(&path).unwrap();
        assert!(stage.publish().is_err());
        assert_eq!(file.metadata().unwrap().len(), 0);
        drop(file);
        std::fs::remove_file(&path).unwrap();
        stage.publish().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        std::fs::remove_file(&path).unwrap();
    }
}
