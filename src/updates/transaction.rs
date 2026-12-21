//! Portable payload commit. The caller authenticates the bytes and holds an
//! exclusive application lease in a trusted, local, user-owned installation.
//! Each file is replaced whole. Put the update entry point last in the list.
//! On interruption, reapply a verified package to finish a mixed tree. Never
//! promote or delete files found in a scratch directory from an earlier run.
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path},
};

const UNSAFE: &str = "unsafe update target";
const FAILED: &str = "update could not be staged or committed";
const REPAIR: &str = "incomplete update, reapply a verified package";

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
            fs::rename(new(i), path).map_err(|_| FAILED)?;
            replaced += 1;
            matches_bytes(path, data)?;
            after_replace(replaced)?;
        }
        Ok(())
    })();
    if result.is_err() {
        for i in (0..replaced).rev() {
            let (path, data) = &entries[i];
            // Never undo a subsequent unrelated modification.
            if matches_bytes(path, data).is_err()
                || metadata(&old(i), false, false).is_err()
                || fs::rename(old(i), path).is_err()
            {
                return Err(REPAIR);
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
