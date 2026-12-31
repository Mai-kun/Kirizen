//! A manual Setup is a user download, never an update transaction.
use super::{MANUAL, Release};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
use windows::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
};
use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE},
    Storage::FileSystem::{
        DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FileDispositionInfo, SetFileInformationByHandle,
    },
    UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balances the successful call in save on this same thread.
        unsafe { CoUninitialize() }
    }
}

fn downloads() -> Result<PathBuf, ()> {
    // SAFETY: request the current user's known folder. Copy the terminated
    // shell string before freeing its COM allocation exactly once.
    unsafe {
        let path =
            SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).map_err(|_| ())?;
        let folder = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(folder.into())
    }
}

fn reveal(path: &Path) -> bool {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: STA initialized. The pinned absolute file path is terminated.
    // Zero children selects this item. No execution verb or shell command.
    unsafe {
        let item = ILCreateFromPathW(wide.as_ptr());
        if item.is_null() {
            return false;
        }
        let result = SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0);
        ILFree(item);
        result >= 0
    }
}

fn verify_file(file: &mut File, bytes: &[u8]) -> Result<(), ()> {
    if file.metadata().map_err(|_| ())?.len() != bytes.len() as u64 {
        return Err(());
    }
    file.rewind().map_err(|_| ())?;
    let mut buffer = [0; 16384];
    for chunk in bytes.chunks(buffer.len()) {
        let part = &mut buffer[..chunk.len()];
        file.read_exact(part).map_err(|_| ())?;
        if part != chunk {
            return Err(());
        }
    }
    Ok(())
}

fn publish(destination: &Path, bytes: &[u8]) -> Result<File, ()> {
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).map_err(|_| ())?;
    let temp =
        destination.with_file_name(format!(".kirizen-{:032x}.tmp", u128::from_be_bytes(nonce)));
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
        .create_new(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&temp)
        .map_err(|_| ())?;
    let result = (|| {
        // Mark the download as Internet-origin before giving it an executable
        // name. Fail closed on volumes without named streams.
        let mut zone = temp.into_os_string();
        zone.push(":Zone.Identifier");
        let mut marker = File::create_new(zone).map_err(|_| ())?;
        marker
            .write_all(b"[ZoneTransfer]\r\nZoneId=3\r\n")
            .map_err(|_| ())?;
        marker.sync_all().map_err(|_| ())?;
        drop(marker);
        file.write_all(bytes).map_err(|_| ())?;
        file.sync_all().map_err(|_| ())?;
        verify_file(&mut file, bytes)?;
        if super::super::CANCEL.load(Ordering::Acquire) {
            return Err(());
        }
        crate::export::local::publish_recording(file.try_clone().map_err(|_| ())?, destination)
            .map_err(|_| ())
    })();
    if result.is_err() {
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: only delete our own, still-exclusive staging handle. No
        // pathname is reopened, and a preexisting destination stays intact.
        unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&info).cast(),
                size_of_val(&info) as u32,
            );
        }
        return Err(());
    }
    drop(file);
    let mut saved = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(destination)
        .map_err(|_| ())?;
    verify_file(&mut saved, bytes)?;
    Ok(saved)
}

#[cfg(test)]
#[test]
fn manual_download_is_marked_and_does_not_replace_existing_files() {
    let folder = std::env::temp_dir().join(format!("kirizen-download-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let destination = folder.join("inert.bin");
    let pins = crate::export::pin_local_parent(&destination).unwrap();
    drop(publish(&destination, b"verified fixture").unwrap());
    assert!(publish(&destination, b"replacement").is_err());
    assert_eq!(std::fs::read(&destination).unwrap(), b"verified fixture");
    assert_eq!(
        std::fs::read(folder.join("inert.bin:Zone.Identifier")).unwrap(),
        b"[ZoneTransfer]\r\nZoneId=3\r\n"
    );
    std::fs::remove_file(destination).unwrap();
    drop(pins);
    std::fs::remove_dir(folder).unwrap();
}

pub(super) fn save(release: &Release, bytes: &[u8], ru: bool) -> String {
    let t = |a, b| if ru { b } else { a };
    let checked = || -> Result<(PathBuf, bool), ()> {
        if release.name != format!("kirizen-{}-{MANUAL}", release.version) {
            return Err(());
        }
        // SAFETY: dedicated download thread. Balance S_OK and S_FALSE alike.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|_| ())?;
        let _apartment = Apartment;
        let path = downloads()?.join(&release.name);
        let _pins = crate::export::pin_local_parent(&path).map_err(|_| ())?;
        let _file = publish(&path, bytes)?;
        let selected = reveal(&path);
        Ok((path, selected))
    };
    match checked() {
        Ok((path, selected)) => format!(
            "{}\n{}\n\n{}",
            t(
                "Setup verified and saved.",
                "Установщик проверен и сохранён."
            ),
            path.display(),
            if selected {
                t(
                    "Close Kirizen, then run Setup manually.",
                    "Закройте Kirizen и запустите установщик вручную.",
                )
            } else {
                t(
                    "Explorer could not show the file. Close Kirizen, open the folder above and run Setup manually.",
                    "Проводник не смог показать файл. Закройте Kirizen, откройте указанную папку и запустите установщик вручную.",
                )
            }
        ),
        Err(()) => format!(
            "{}\n{}",
            release.name,
            t(
                "Could not save and confirm Setup. Check free space and permissions in your local Downloads folder. Move any existing file with this name before retrying.",
                "Не удалось сохранить и проверить установщик. Проверьте свободное место и права в локальной папке загрузок. Если файл с таким именем уже есть, переместите его перед повторной попыткой."
            )
        ),
    }
}
