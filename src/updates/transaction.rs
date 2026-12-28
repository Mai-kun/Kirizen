//! Portable payload commit. The caller authenticates the bytes and holds an
//! exclusive application lease in a trusted, local, user-owned installation.
//! Each file is replaced whole. Put the update entry point last in the list.
//! On interruption, launch replays the authenticated intent. Never
//! promote or delete files found in a scratch directory from an earlier run.
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path},
};

const UNSAFE: &str = "unsafe update target";
const FAILED: &str = "update could not be staged or committed";
const REPAIR: &str = "incomplete update, recovery required";

pub(super) fn sync_dir(root: &Path) -> Result<(), &'static str> {
    #[cfg(unix)]
    File::open(root)
        .and_then(|d| d.sync_all())
        .map_err(|_| REPAIR)?;
    // On Windows each rename requests write-through instead.
    #[cfg(windows)]
    let _ = root;
    Ok(())
}

pub(super) fn replace(from: &Path, to: &Path, overwrite: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        if !overwrite {
            use std::ffi::CString;
            use std::os::unix::ffi::OsStrExt;
            unsafe extern "C" {
                fn renameat2(a: i32, old: *const i8, b: i32, new: *const i8, flags: u32) -> i32;
            }
            let a = CString::new(from.as_os_str().as_bytes())?;
            let b = CString::new(to.as_os_str().as_bytes())?;
            // SAFETY: absolute, terminated paths live through the synchronous
            // Linux rename. AT_FDCWD and RENAME_NOREPLACE create no handles.
            if unsafe { renameat2(-100, a.as_ptr(), -100, b.as_ptr(), 1) } != 0 {
                return Err(io::Error::last_os_error());
            }
            return Ok(());
        }
        fs::rename(from, to)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        };
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let flags = MOVEFILE_WRITE_THROUGH
            | if overwrite {
                MOVEFILE_REPLACE_EXISTING
            } else {
                0
            };
        // SAFETY: both owned NUL-terminated buffers live for this call.
        if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), flags) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

fn require(ok: bool) -> Result<(), &'static str> {
    ok.then_some(()).ok_or(UNSAFE)
}

fn safe_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    !stem.is_empty()
        && name.len() <= 100
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        && !(stem.len() == 4 && (stem.starts_with("LPT") || stem.starts_with("COM")))
        && !name.eq_ignore_ascii_case("kirizen.portable")
}

#[cfg(unix)]
fn metadata(path: &Path, directory: bool, ancestor: bool) -> Result<fs::Metadata, &'static str> {
    use std::os::unix::fs::MetadataExt;
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: libc's effective uid query has no arguments or ownership effects.
    let uid = unsafe { geteuid() };
    let info = path.symlink_metadata().map_err(|_| UNSAFE)?;
    require(info.uid() == uid || (ancestor && info.uid() == 0))?;
    // A sticky parent such as /tmp protects a child owned by this user.
    require(info.mode() & 0o022 == 0 || (ancestor && info.mode() & 0o1000 != 0))?;
    if directory {
        require(info.is_dir() && (ancestor || info.mode() & 0o300 == 0o300))?;
    } else {
        require(info.is_file() && info.nlink() == 1 && info.mode() & 0o6200 == 0o200)?;
    }
    Ok(info)
}

#[cfg(windows)]
fn metadata(path: &Path, directory: bool, _: bool) -> Result<fs::Metadata, &'static str> {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
    };
    let info = path.symlink_metadata().map_err(|_| UNSAFE)?;
    require(info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)?;
    if directory {
        require(info.is_dir())?;
    } else {
        require(info.is_file() && !info.permissions().readonly())?;
        let file = File::open(path).map_err(|_| UNSAFE)?;
        let mut details = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the live file owns the handle and the output is a writable,
        // aligned Win32 structure for the duration of this synchronous call.
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut details) };
        require(ok != 0 && details.nNumberOfLinks == 1)?;
    }
    Ok(info)
}

pub(super) fn validate(root: &Path) -> Result<(), &'static str> {
    require(root.is_absolute() && root.parent().is_some())?;
    require(
        !root
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir)),
    )?;
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let Some(Component::Prefix(prefix)) = root.components().next() else {
            return Err(UNSAFE);
        };
        let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
            return Err(UNSAFE);
        };
        let volume = [drive as u16, 58, 92, 0];
        // SAFETY: volume is a live NUL-terminated drive root, borrowed only.
        let kind =
            unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(volume.as_ptr()) };
        require(matches!(kind, 2 | 3))?;
    }
    for folder in root.ancestors() {
        metadata(folder, true, folder != root)?;
    }
    Ok(())
}

pub(super) fn regular(path: &Path) -> Result<(), ()> {
    metadata(path, false, false).map(|_| ()).map_err(|_| ())
}

fn matches_bytes(path: &Path, data: &[u8]) -> Result<(), &'static str> {
    require(metadata(path, false, false)?.len() == data.len() as u64)?;
    let mut file = File::open(path).map_err(|_| FAILED)?;
    let mut buf = [0; 16384];
    for block in data.chunks(buf.len()) {
        let buf = &mut buf[..block.len()];
        file.read_exact(buf).map_err(|_| FAILED)?;
        require(buf == block)?;
    }
    Ok(())
}

fn stage(source: &Path, backup: &Path, new: &Path, bytes: &[u8]) -> Result<(), &'static str> {
    let info = metadata(source, false, false)?;
    require(info.len() <= 64 << 20)?;
    let old = File::open(source).map_err(|_| FAILED)?;
    let mut copy = File::create_new(backup).map_err(|_| FAILED)?;
    require(io::copy(&mut old.take(info.len() + 1), &mut copy).map_err(|_| FAILED)? == info.len())?;
    copy.set_permissions(info.permissions())
        .map_err(|_| FAILED)?;
    copy.sync_all().map_err(|_| FAILED)?;
    let mut file = File::create_new(new).map_err(|_| FAILED)?;
    file.write_all(bytes).map_err(|_| FAILED)?;
    file.set_permissions(info.permissions())
        .map_err(|_| FAILED)?;
    file.sync_all().map_err(|_| FAILED)
}

pub(super) fn install(
    root: &Path,
    files: &[(&str, Vec<u8>)],
    expected: &[&str],
) -> Result<(), &'static str> {
    apply(root, files, expected, |_| Ok(()))
}

fn apply(
    root: &Path,
    files: &[(&str, Vec<u8>)],
    expected: &[&str],
    after_replace: impl Fn(usize) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    validate(root)?;
    require((1..=16).contains(&expected.len()) && expected.len() == files.len())?;
    let mut entries = Vec::new();
    let mut total = 0u64;
    for (i, &name) in expected.iter().enumerate() {
        require(safe_name(name) && !expected[..i].iter().any(|n| n.eq_ignore_ascii_case(name)))?;
        let bytes = &files.iter().find(|f| f.0 == name).ok_or(UNSAFE)?.1;
        require(!bytes.is_empty() && bytes.len() <= 64 << 20)?;
        let target = root.join(name);
        total = total
            .checked_add(metadata(&target, false, false)?.len())
            .ok_or(UNSAFE)?;
        require(total <= 128 << 20)?;
        total += bytes.len() as u64;
        require(total <= 128 << 20)?;
        entries.push((target, bytes));
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| FAILED)?
        .as_nanos();
    let scratch = root.join(format!(".kirizen-update-{}-{nonce}", std::process::id()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&scratch)
            .map_err(|_| FAILED)?;
    }
    #[cfg(windows)]
    fs::create_dir(&scratch).map_err(|_| FAILED)?;
    let old = |i| scratch.join(format!("old-{i}"));
    let new = |i| scratch.join(format!("new-{i}"));
    let mut replaced = 0;
    let result = (|| {
        for (i, (path, data)) in entries.iter().enumerate() {
            stage(path, &old(i), &new(i), data)?;
        }
        for (i, (path, data)) in entries.iter().enumerate() {
            metadata(path, false, false)?;
            matches_bytes(&new(i), data)?;
            #[cfg(test)]
            if std::env::var("KZ_KILL_AT").ok() == Some(format!("before-{i}")) {
                std::process::exit(87)
            }
            replace(&new(i), path, true).map_err(|_| FAILED)?;
            #[cfg(test)]
            if std::env::var("KZ_KILL_AT").ok() == Some(format!("after-{i}")) {
                std::process::exit(87)
            }
            replaced += 1;
            matches_bytes(path, data)?;
            after_replace(replaced)?;
        }
        #[cfg(test)]
        if matches!(
            std::env::var("KZ_KILL_AT").as_deref(),
            Ok("rollback" | "sync_failure")
        ) {
            return Err(REPAIR);
        }
        sync_dir(root)
    })();
    if result.is_err() {
        for i in (0..replaced).rev() {
            let (path, data) = &entries[i];
            // Never undo a subsequent unrelated modification.
            if matches_bytes(path, data).is_err()
                || metadata(&old(i), false, false).is_err()
                || replace(&old(i), path, true).is_err()
            {
                return Err(REPAIR);
            }
            #[cfg(test)]
            if std::env::var("KZ_KILL_AT").as_deref() == Ok("rollback") {
                std::process::exit(87)
            }
        }
    }
    // Only the newly reserved directory and exact names this run may have created.
    for i in 0..entries.len() {
        let _ = fs::remove_file(old(i));
        let _ = fs::remove_file(new(i));
    }
    let _ = fs::remove_dir(scratch);
    result
}

/// Complete a legacy six-file installation. Existing members must be byte
/// identical to this signed full package. Only add the one absent executable.
#[cfg(target_os = "linux")]
pub(super) fn add_recorder(root: &Path, files: &[(&str, Vec<u8>)]) -> Result<(), &'static str> {
    use std::os::unix::fs::OpenOptionsExt;
    validate(root)?;
    require(files.len() == 7)?;
    let mut recorder = None;
    for (name, data) in files {
        if *name == "kirizen-recorder" {
            recorder = Some(data);
        } else {
            require(safe_name(name))?;
            matches_bytes(&root.join(name), data)?;
        }
    }
    let bytes = recorder.ok_or(UNSAFE)?;
    let path = root.join("kirizen-recorder");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| FAILED)?
        .as_nanos();
    let stage = root.join(format!(".kirizen-recorder-{}-{nonce}", std::process::id()));
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(&stage)
        .map_err(|_| FAILED)?;
    let result = (|| {
        out.write_all(bytes).map_err(|_| FAILED)?;
        out.sync_all().map_err(|_| FAILED)?;
        matches_bytes(&stage, bytes)?;
        // Atomic no-replace. A racing file, link or directory blocks installation.
        replace(&stage, &path, false).map_err(|_| FAILED)
    })();
    if result.is_err() {
        let _ = fs::remove_file(stage);
    }
    result?;
    File::open(root)
        .and_then(|d| d.sync_all())
        .map_err(|_| REPAIR)
}

/// The runtime may mount a different directory for every invocation.
/// Serialize on the actual image inode, including extract-and-run mode.
#[cfg(target_os = "linux")]
pub(super) fn replace_image(
    path: &Path,
    original: &File,
    bytes: &[u8],
) -> Result<(), &'static str> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    #[cfg(test)]
    fn checkpoint(point: &str) {
        if std::env::var("KZ_IMAGE_STOP").as_deref() == Ok(point) {
            std::process::exit(87);
        }
    }
    let parent = path.parent().ok_or(UNSAFE)?;
    validate(parent)?;
    let dir = File::open(parent).map_err(|_| UNSAFE)?;
    let identity = original.metadata().map_err(|_| UNSAFE)?;
    let check = || {
        let disk = metadata(path, false, false)?;
        require(
            disk.uid() != 0
                && disk.mode() & 0o100 != 0
                && (
                    disk.dev(),
                    disk.ino(),
                    disk.len(),
                    disk.mtime(),
                    disk.mtime_nsec(),
                ) == (
                    identity.dev(),
                    identity.ino(),
                    identity.len(),
                    identity.mtime(),
                    identity.mtime_nsec(),
                ),
        )
    };
    check()?;
    require(bytes.get(0..4) == Some(b"\x7fELF") && bytes.get(8..11) == Some(b"AI\x02"))?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| FAILED)?
        .as_nanos();
    let stage = parent.join(format!(".kirizen-image-{}-{nonce}", std::process::id()));
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&stage)
        .map_err(|_| FAILED)?;
    #[cfg(test)]
    checkpoint("created");
    let result = (|| {
        out.write_all(bytes).map_err(|_| FAILED)?;
        #[cfg(test)]
        checkpoint("written");
        out.set_permissions(identity.permissions())
            .map_err(|_| FAILED)?;
        out.sync_all().map_err(|_| FAILED)?;
        #[cfg(test)]
        checkpoint("flushed");
        let staged = out.metadata().map_err(|_| FAILED)?;
        // An open writer can make a concurrent exec of the newly published
        // path fail with ETXTBSY. Finish and close it before the rename.
        drop(out);
        matches_bytes(&stage, bytes)?;
        let verified = metadata(&stage, false, false)?;
        require(
            (verified.dev(), verified.ino(), verified.mode())
                == (staged.dev(), staged.ino(), staged.mode()),
        )?;
        check()?;
        #[cfg(test)]
        checkpoint("verified");
        // Never unlink the old image first. A crash can strand a stage, but
        // the launcher is always a whole old or new executable.
        fs::rename(&stage, path).map_err(|_| FAILED)?;
        #[cfg(test)]
        {
            checkpoint("renamed");
            if std::env::var("KZ_IMAGE_STOP").as_deref() == Ok("sync-error") {
                return Err(REPAIR);
            }
        }
        dir.sync_all().map_err(|_| REPAIR)?;
        #[cfg(test)]
        checkpoint("synced");
        Ok(())
    })();
    if result == Err(FAILED) || result == Err(UNSAFE) {
        let _ = fs::remove_file(stage);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    const FILES: &[&str] = &["bin", "settings"];
    fn fixture(case: &str, check: impl FnOnce(&Path, &[(&str, Vec<u8>)])) {
        let root =
            std::env::temp_dir().join(format!("kirizen-upgrade-{}-{case}", std::process::id()));
        fs::create_dir(&root).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let files = FILES
            .iter()
            .map(|&name| {
                fs::write(root.join(name), b"previous").unwrap();
                #[cfg(unix)]
                fs::set_permissions(root.join(name), fs::Permissions::from_mode(0o755)).unwrap();
                (name, b"upgrade".to_vec())
            })
            .collect::<Vec<_>>();
        for name in ["settings.ini", "kirizen.portable", "history.png"] {
            fs::write(root.join(name), b"preserve").unwrap();
        }
        check(&root, &files);
        for name in ["settings.ini", "kirizen.portable", "history.png"] {
            assert_eq!(fs::read(root.join(name)).unwrap(), b"preserve");
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rollback_and_retry() {
        fixture("rollback", |root, files| {
            assert_eq!(apply(root, files, FILES, |_| Err(FAILED)), Err(FAILED));
            for name in FILES {
                assert_eq!(fs::read(root.join(name)).unwrap(), b"previous");
            }
            install(root, files, FILES).unwrap();
            for name in FILES {
                assert_eq!(fs::read(root.join(name)).unwrap(), b"upgrade");
                #[cfg(unix)]
                assert_eq!(
                    root.join(name).metadata().unwrap().permissions().mode() & 0o777,
                    0o755
                );
            }
        });
    }
    #[test]
    fn interrupted_reapplication() {
        fixture("interrupt", |root, files| {
            // Simulate process loss after a complete file rename, before rollback.
            let interrupted = std::panic::catch_unwind(|| {
                let _ = apply(root, files, FILES, |_| panic!("injected interruption"));
            });
            assert!(interrupted.is_err());
            assert_eq!(fs::read(root.join("bin")).unwrap(), b"upgrade");
            assert_eq!(fs::read(root.join("settings")).unwrap(), b"previous");
            install(root, files, FILES).unwrap();
            assert_eq!(fs::read(root.join("settings")).unwrap(), b"upgrade");
        });
    }
    #[test]
    fn refuses_unsafe_or_incomplete_trees() {
        fixture("unsafe", |root, files| {
            assert!(install(root, &files[..1], FILES).is_err());
            for name in [
                "../bin",
                "C:app",
                "CON",
                "bin.",
                ".hidden",
                "kirizen.portable",
            ] {
                assert!(!safe_name(name));
            }
            fs::hard_link(root.join("bin"), root.join("alias")).unwrap();
            assert!(install(root, files, FILES).is_err());
            fs::remove_file(root.join("alias")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::symlink;
                let path = root.join("bin");
                fs::set_permissions(&path, fs::Permissions::from_mode(0o555)).unwrap();
                assert!(install(root, files, FILES).is_err());
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
                fs::set_permissions(root, fs::Permissions::from_mode(0o777)).unwrap();
                assert!(install(root, files, FILES).is_err());
                fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
                symlink(root, root.join("redirect")).unwrap();
                assert!(install(&root.join("redirect"), files, FILES).is_err());
                fs::remove_file(root.join("redirect")).unwrap();
            }
            assert_eq!(fs::read(root.join("bin")).unwrap(), b"previous");
        });
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn appimage_lease_and_permissions() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    // Two small host ELF programs make distinct, launchable test payloads.
    // Stamp the AppImage header only in the private copy.
    let prior = fs::read("/usr/bin/false").unwrap();
    let mut next = fs::read("/usr/bin/true").unwrap();
    assert_eq!(&next[..4], b"\x7fELF");
    next[8..11].copy_from_slice(b"AI\x02");
    if let Ok(point) = std::env::var("KZ_IMAGE_STOP") {
        let target = std::env::current_dir().unwrap().join("My program.AppImage");
        assert_eq!(fs::read(&target).unwrap(), prior);
        let lock = File::open(&target).unwrap();
        lock.try_lock().unwrap();
        let result = replace_image(&target, &lock, &next);
        assert_eq!(point, "sync-error");
        assert_eq!(result, Err(REPAIR));
        std::process::exit(88);
    }
    let parent = std::env::temp_dir().join(format!("kirizen-image-{}", std::process::id()));
    fs::create_dir(&parent).unwrap();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
    let image = parent.join("My program.AppImage");
    let new = b"\x7fELF1234AI\x02replacement";
    fs::write(&image, b"prior").unwrap();
    fs::set_permissions(&image, fs::Permissions::from_mode(0o750)).unwrap();
    let old = File::open(&image).unwrap();
    old.try_lock_shared().unwrap();
    assert!(File::open(&image).unwrap().try_lock().is_err());
    old.try_lock().unwrap();
    assert!(replace_image(&image, &old, b"bad").is_err());
    assert_eq!(fs::read(&image).unwrap(), b"prior");
    replace_image(&image, &old, new).unwrap();
    assert_eq!(
        image.metadata().unwrap().permissions().mode() & 0o777,
        0o750
    );
    assert!(replace_image(&image, &old, new).is_err());
    assert_eq!(fs::read(&image).unwrap(), new);
    drop(old);
    fs::write(parent.join("settings.ini"), b"preserve").unwrap();
    for (point, committed) in [
        ("created", false),
        ("written", false),
        ("flushed", false),
        ("verified", false),
        ("renamed", true),
        ("sync-error", true),
        ("synced", true),
    ] {
        fs::write(&image, &prior).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["appimage_lease_and_permissions", "--quiet"])
            .current_dir(&parent)
            .env("KZ_IMAGE_STOP", point)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(
            status.code(),
            Some(if point == "sync-error" { 88 } else { 87 })
        );
        let expected = if committed { &next } else { &prior };
        assert_eq!(&fs::read(&image).unwrap(), expected);
        assert_eq!(
            image.metadata().unwrap().permissions().mode() & 0o777,
            0o750
        );
        assert_eq!(
            Command::new(&image).status().unwrap().code(),
            Some(if committed { 0 } else { 1 })
        );
        // No orphan stage participates in the next launch or retry.
        let retry = File::open(&image).unwrap();
        retry.try_lock().unwrap();
        replace_image(&image, &retry, &next).unwrap();
        assert!(fs::read(&image).unwrap() == next);
        assert_eq!(fs::read(parent.join("settings.ini")).unwrap(), b"preserve");
    }
    fs::remove_dir_all(parent).unwrap();
}
