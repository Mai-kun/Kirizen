//! The pinned loader opens its running executable and payload directory
//! before exec in both launch modes. Environment paths are only candidates.
use super::{LEASE, image_path, transaction};
use std::{
    fs::{self, File, Metadata},
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt},
    },
    path::{Path, PathBuf},
};

fn same(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

fn check(
    path: &Path,
    lease: &File,
    pin: &Path,
    directory: &Path,
    exe: &Path,
) -> std::io::Result<bool> {
    let original = lease.metadata()?;
    let on_disk = path.symlink_metadata()?;
    let mut header = [0; 11];
    if !original.is_file()
        || !on_disk.is_file()
        || !same(&original, &on_disk)
        || !same(&original, &pin.metadata()?)
    {
        return Ok(false);
    }
    lease.read_exact_at(&mut header, 0)?;
    if &header[..4] != b"\x7fELF" || &header[8..] != b"AI\x02" {
        return Ok(false);
    }
    let Some(bin) = exe.parent() else {
        return Ok(false);
    };
    let Some(root) = bin.parent().and_then(Path::parent) else {
        return Ok(false);
    };
    let running = exe.symlink_metadata()?;
    Ok(running.is_file()
        && same(&running, &fs::metadata("/proc/self/exe")?)
        && same(&root.symlink_metadata()?, &directory.metadata()?)
        && bin == root.join("usr/bin")
        && matches!(
            exe.file_name().and_then(|n| n.to_str()),
            Some("kirizen" | "kirizen-recorder")
        ))
}

pub(super) fn matches_source(path: &Path, lease: &File) -> bool {
    !matches!(lease.as_raw_fd(), 6 | 7)
        && std::env::var_os("KIRIZEN_APPIMAGE_PINNED").as_deref() == Some("1".as_ref())
        && std::env::current_exe().is_ok_and(|exe| {
            check(
                path,
                lease,
                Path::new("/proc/self/fd/6"),
                Path::new("/proc/self/fd/7"),
                &exe,
            )
            .unwrap_or(false)
        })
}

pub(super) fn runtime() -> Result<PathBuf, ()> {
    let path = image_path().ok_or(())?;
    let guard = LEASE.lock().map_err(|_| ())?;
    let lease = guard.as_ref().ok_or(())?;
    if !matches_source(&path, lease) {
        return Err(());
    }
    transaction::validate(path.parent().ok_or(())?).map_err(|_| ())?;
    let m = lease.metadata().map_err(|_| ())?;
    if m.uid() == 0 || m.nlink() != 1 || m.mode() & 0o6322 != 0o300 {
        return Err(());
    }
    Ok(path)
}

/// Read-only diagnostic for the same eligibility check used before download.
#[unsafe(no_mangle)]
extern "C" fn kz_image_identity() -> i32 {
    i32::from(runtime().is_ok())
}
