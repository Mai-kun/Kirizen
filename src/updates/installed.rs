//! Per-user Inno only. Never infer an installed edition from a missing ZIP marker.
use super::{CURRENT, transaction};
use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt},
    path::Path,
    process::Command,
};
use windows_sys::{
    Win32::{Storage::FileSystem::FILE_SHARE_READ, System::Registry::*},
    core::w,
};

#[cfg(test)]
pub(super) static EXIT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

fn registered(name: *const u16) -> Result<OsString, ()> {
    let mut buffer = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: name is a static NUL-terminated value name from check. The
    // API writes at most bytes to the aligned buffer and borrows the key.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{CD913B3C-90FD-410E-B9A0-E2AB6366FC7B}_is1"
            ),
            name,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if result != 0 || bytes < 2 || !bytes.is_multiple_of(2) {
        return Err(());
    }
    let units = buffer.get(..bytes as usize / 2).ok_or(())?;
    let value = units.strip_suffix(&[0]).ok_or(())?;
    if value.contains(&0) {
        return Err(());
    }
    Ok(OsString::from_wide(value))
}

pub(super) fn check(root: &Path, version: &str) -> Result<(), ()> {
    transaction::validate(root).map_err(|_| ())?;
    if root.join("kirizen.portable").try_exists().map_err(|_| ())?
        || Path::new(&registered(w!("Inno Setup: App Path"))?) != root
        || registered(w!("DisplayVersion"))? != version
    {
        return Err(());
    }
    for name in ["unins000.exe", "unins000.dat", "kirizen.installed"] {
        transaction::regular(&root.join(name))?;
    }
    Ok(())
}

pub(super) fn upgrade(root: &Path, bytes: &[u8], version: &str) -> Result<(), ()> {
    use ring::rand::{SecureRandom, SystemRandom};
    if check(root, CURRENT).is_err() {
        // Inno can replace Settings before publishing its DisplayVersion.
        // Only a signed replay targeting this exact build may bridge that gap.
        let prior = registered(w!("DisplayVersion"))?
            .into_string()
            .map_err(|_| ())?;
        if version != CURRENT
            || semver::Version::parse(&prior).map_err(|_| ())?
                > semver::Version::parse(CURRENT).map_err(|_| ())?
        {
            return Err(());
        }
        check(root, &prior)?;
    }
    let mut nonce = [0u8; 16];
    SystemRandom::new().fill(&mut nonce).map_err(|_| ())?;
    let path = root.join(format!(
        ".kirizen-setup-{:032x}.exe",
        u128::from_le_bytes(nonce)
    ));
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&path)
        .map_err(|_| ())?;
    let result = (|| {
        out.write_all(bytes)
            .and_then(|_| out.sync_all())
            .map_err(|_| ())?;
        drop(out);
        let mut pinned = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .map_err(|_| ())?;
        if pinned.metadata().map_err(|_| ())?.len() != bytes.len() as u64 {
            return Err(());
        }
        let mut actual = vec![0; bytes.len()];
        pinned.read_exact(&mut actual).map_err(|_| ())?;
        if actual != bytes {
            return Err(());
        }
        // No /ALLUSERS, shell, elevation verb, restart or new task selection.
        // Inno independently checks the registered destination, version and busy state.
        let status = Command::new(&path)
            .current_dir(root)
            .args([
                "/CURRENTUSER",
                "/SP-",
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/NOCLOSEAPPLICATIONS",
                "/NORESTARTAPPLICATIONS",
                "/KIRIZENUPGRADE=1",
            ])
            .status()
            .map_err(|_| ())?;
        #[cfg(test)]
        EXIT.store(
            status.code().unwrap_or(-1),
            std::sync::atomic::Ordering::Release,
        );
        if !status.success() {
            return Err(());
        }
        check(root, version)
    })();
    let _ = fs::remove_file(path);
    result
}
