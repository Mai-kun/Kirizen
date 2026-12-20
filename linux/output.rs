//! Same-filesystem no-replace publication in a trusted local directory.
//! Link the open inode through procfs. A substituted temporary pathname is
//! never the source of a publication. Keep the staging name private (0600).
use super::*;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawFd, RawFd},
    },
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
pub(crate) fn validate_extension(path: &Path, ext: &str) -> Result<File, Error> {
    let parent = path.parent().ok_or(Error::InvalidPath)?;
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        || parent
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || parent
            .ancestors()
            .any(|p| !fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()))
    {
        return Err(Error::InvalidPath);
    }
    File::open(parent).map_err(Error::Create)
}
pub(crate) fn validate(path: &Path) -> Result<File, Error> {
    validate_extension(path, "png")
}
unsafe extern "C" {
    fn linkat(oldfd: i32, old: *const i8, newfd: i32, new: *const i8, flags: i32) -> i32;
}
pub(crate) fn link(fd: RawFd, destination: &Path) -> Result<(), Error> {
    let src = CString::new(format!("/proc/self/fd/{fd}")).map_err(|_| Error::InvalidPath)?;
    let dest = CString::new(destination.as_os_str().as_bytes()).map_err(|_| Error::InvalidPath)?;
    // SAFETY: both absolute paths live through the call. AT_SYMLINK_FOLLOW
    // dereferences only the source. linkat never replaces a destination.
    if unsafe { linkat(-100, src.as_ptr(), -100, dest.as_ptr(), 0x400) } != 0 {
        let e = io::Error::last_os_error();
        return Err(if e.kind() == io::ErrorKind::AlreadyExists {
            Error::AlreadyExists
        } else {
            Error::Publish(e)
        });
    }
    Ok(())
}
pub(super) struct Stage {
    file: File,
    path: PathBuf,
    published: bool,
}
impl Stage {
    pub(super) fn create(destination: &Path) -> Result<Self, Error> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let path = destination.with_file_name(format!(
                ".kirizen-{}-{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => {
                    return Ok(Self {
                        file,
                        path,
                        published: false,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Error::Create(e)),
            }
        }
        Err(Error::AlreadyExists)
    }
    pub(super) fn file(&mut self) -> &mut File {
        &mut self.file
    }
    pub(super) fn publish(&mut self, path: &Path) -> Result<(), Error> {
        self.file.sync_all().map_err(Error::Write)?;
        link(self.file.as_raw_fd(), path)?;
        self.published = true;
        self.cleanup().map_err(Error::PublishedCleanup)
    }
    fn cleanup(&self) -> io::Result<()> {
        let a = self.file.metadata()?;
        let b = fs::symlink_metadata(&self.path)?;
        if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
            return Err(io::Error::other("stage changed"));
        }
        fs::remove_file(&self.path)
    }
    pub(super) fn abort(&mut self, original: Error) -> Error {
        if !self.published
            && let Err(cleanup) = self.cleanup()
        {
            return Error::Cleanup {
                original: Box::new(original),
                cleanup,
            };
        }
        original
    }
}
#[test]
fn no_replace_even_when_stage_changes() {
    use std::io::Read;
    let dir = std::env::temp_dir().join(format!("kz-stage-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("picture.png");
    let mut stage = Stage::create(&path).unwrap();
    stage.file().write_all(b"actual").unwrap();
    fs::rename(&stage.path, dir.join("old")).unwrap();
    fs::write(&stage.path, b"wrong").unwrap();
    assert!(matches!(
        stage.publish(&path),
        Err(Error::PublishedCleanup(_))
    ));
    let mut data = Vec::new();
    File::open(&path).unwrap().read_to_end(&mut data).unwrap();
    assert_eq!(data, b"actual");
    assert!(matches!(
        link(stage.file.as_raw_fd(), &path),
        Err(Error::AlreadyExists)
    ));
    assert_eq!(fs::read(&stage.path).unwrap(), b"wrong");
    fs::remove_dir_all(dir).unwrap();
}
