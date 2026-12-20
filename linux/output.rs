//! Same-filesystem no-replace publication in a trusted local directory.
//! Link the open inode through procfs. A substituted temporary pathname is
//! never the source of a publication. Keep the staging name private (0600).
//! Directory-relative creation, linking and cleanup stay on one open directory.
//! Cooperating writers only: cleanup's identity check and unlink are separate.
use super::*;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawFd, RawFd},
    },
    path::{Component, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
pub(crate) fn validate_extension(path: &Path, ext: &str) -> Result<File, Error> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        return Err(Error::InvalidPath);
    }
    parent(path)
}

// Anchor each open under an already opened directory. Never follow a symlink
// in the supplied path, even if an ancestor changes between components.
fn parent(path: &Path) -> Result<File, Error> {
    const DIRECTORY_NOFOLLOW: i32 = 0o200000 | 0o400000;
    let leaf = path.file_name().ok_or(Error::InvalidPath)?;
    if !path.is_absolute() || !path.as_os_str().as_bytes().ends_with(leaf.as_bytes()) {
        return Err(Error::InvalidPath);
    }
    let mut dir = File::open("/").map_err(Error::Create)?;
    for part in path.parent().ok_or(Error::InvalidPath)?.components() {
        match part {
            Component::RootDir | Component::CurDir => continue,
            Component::Normal(name) => {
                let next = child(&dir, Path::new(name))?;
                dir = OpenOptions::new()
                    .read(true)
                    .custom_flags(DIRECTORY_NOFOLLOW)
                    .open(next)
                    .map_err(Error::Create)?;
            }
            _ => return Err(Error::InvalidPath),
        }
    }
    Ok(dir)
}

// The caller must keep dir alive until the resulting name has been consumed.
pub(crate) fn child(dir: &File, path: &Path) -> Result<PathBuf, Error> {
    Ok(PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()))
        .join(path.file_name().ok_or(Error::InvalidPath)?))
}
pub(crate) fn validate(path: &Path) -> Result<File, Error> {
    validate_extension(path, "png")
}
unsafe extern "C" {
    fn linkat(oldfd: i32, old: *const i8, newfd: i32, new: *const i8, flags: i32) -> i32;
}
pub(crate) fn link(fd: RawFd, destination: &Path, dir: &File) -> Result<(), Error> {
    let source = format!("/proc/self/fd/{fd}");
    let meta = fs::metadata(&source).map_err(Error::Publish)?;
    let name = fs::read_link(&source).map_err(Error::Publish)?;
    let pinned =
        fs::read_link(format!("/proc/self/fd/{}", dir.as_raw_fd())).map_err(Error::Publish)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || name.parent() != Some(pinned.as_path())
        || destination.parent() != Some(pinned.as_path())
    {
        return Err(Error::InvalidPath);
    }
    let src = CString::new(source).map_err(|_| Error::InvalidPath)?;
    let leaf = destination.file_name().ok_or(Error::InvalidPath)?;
    let dest = CString::new(leaf.as_bytes()).map_err(|_| Error::InvalidPath)?;
    // SAFETY: both C strings and open descriptors live through the call.
    // AT_SYMLINK_FOLLOW dereferences only the procfs source. The destination
    // is a single component relative to dir. linkat never replaces it.
    if unsafe { linkat(-100, src.as_ptr(), dir.as_raw_fd(), dest.as_ptr(), 0x400) } != 0 {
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
    dir: File,
    file: File,
    path: PathBuf,
    published: bool,
}
impl Stage {
    pub(super) fn create(destination: &Path) -> Result<Self, Error> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = parent(destination)?;
        for _ in 0..64 {
            let name = format!(
                ".kirizen-{}-{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = child(&dir, Path::new(&name))?;
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => {
                    return Ok(Self {
                        dir,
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
        let a = self.dir.metadata().map_err(Error::Publish)?;
        let b = parent(path)?.metadata().map_err(Error::Publish)?;
        if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
            return Err(Error::InvalidPath);
        }
        link(self.file.as_raw_fd(), path, &self.dir)?;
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
    let mut collision = Stage::create(&path).unwrap();
    assert!(matches!(
        collision.publish(&path),
        Err(Error::AlreadyExists)
    ));
    assert!(matches!(
        collision.abort(Error::AlreadyExists),
        Error::AlreadyExists
    ));
    assert_eq!(fs::read(&stage.path).unwrap(), b"wrong");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn refuse_moved_parent_and_clean_up_only_original_directory() {
    let root = std::env::temp_dir().join(format!("kz-parent-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = root.join("original");
    let moved = root.join("moved");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("picture.png");
    let mut stage = Stage::create(&path).unwrap();
    stage.file().write_all(b"private").unwrap();
    fs::rename(&dir, &moved).unwrap();
    fs::create_dir(&dir).unwrap();
    let replacement = dir.join(stage.path.file_name().unwrap());
    fs::write(&replacement, b"preserve").unwrap();
    assert!(matches!(stage.publish(&path), Err(Error::InvalidPath)));
    assert!(matches!(
        stage.abort(Error::InvalidPath),
        Error::InvalidPath
    ));
    assert!(!path.exists() && fs::read_dir(&moved).unwrap().next().is_none());
    assert_eq!(fs::read(&replacement).unwrap(), b"preserve");
    std::os::unix::fs::symlink(&dir, root.join("alias")).unwrap();
    assert!(validate(&root.join("alias/picture.png")).is_err());
    assert!(validate(&dir.join("../picture.png")).is_err());
    assert!(validate(&dir.join("picture.png/")).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn refuse_secondary_link_to_sensitive_stage() {
    let dir = std::env::temp_dir().join(format!("kz-linked-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("picture.png");
    let mut stage = Stage::create(&path).unwrap();
    stage.file().write_all(b"actual").unwrap();
    let original = dir.join(stage.path.file_name().unwrap());
    fs::hard_link(original, dir.join("other")).unwrap();
    assert!(matches!(stage.publish(&path), Err(Error::InvalidPath)));
    assert!(matches!(
        stage.abort(Error::InvalidPath),
        Error::InvalidPath
    ));
    assert!(!path.exists());
    assert_eq!(fs::read(dir.join("other")).unwrap(), b"actual");
    fs::remove_dir_all(dir).unwrap();
}
