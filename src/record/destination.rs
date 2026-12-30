//! Resolve a trusted local output before capture. The encoder still opens
//! its own private stage and is the only publisher of a completed recording.
use crate::{
    file::{Stage, failed},
    prefs::Preferences,
};
use kirizen::{export, locale::tr, naming};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{HWND, SYSTEMTIME},
    System::SystemInformation::GetSystemTime,
    UI::{
        Controls::Dialogs::*,
        Shell::{CSIDL_MYVIDEO, SHGetFolderPathW},
    },
};
use windows_sys::core::w;

fn writable(folder: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ADD_FILE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL,
        FILE_FLAG_OPEN_REPARSE_POINT,
    };
    // Test directory create permission while its parent chain is pinned.
    // Do not create a probe file. The encoder rechecks on exclusive create.
    std::fs::OpenOptions::new()
        .access_mode(FILE_ADD_FILE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT,
        )
        .open(folder)
        .is_ok()
}

pub fn videos_root() -> Result<PathBuf, String> {
    let mut buffer = [0; 260];
    // SAFETY: the shell copies at most MAX_PATH units for the current user.
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_MYVIDEO as i32,
            null_mut(),
            0,
            buffer.as_mut_ptr(),
        )
    } != 0
    {
        return Err(failed());
    }
    let n = buffer.iter().position(|&c| c == 0).ok_or_else(failed)?;
    Ok(PathBuf::from(OsString::from_wide(&buffer[..n])))
}

pub fn videos() -> Result<PathBuf, String> {
    let folder = videos_root()?;
    // The existing helper creates a checked Kirizen child of the given root.
    export::pictures_directory(&folder).map_err(|_| failed())
}

fn candidate(prefs: &Preferences, dimensions: (u32, u32), gif: bool) -> Result<PathBuf, String> {
    let mut utc = SYSTEMTIME::default();
    // SAFETY: system writes the supplied SYSTEMTIME.
    unsafe { GetSystemTime(&mut utc) };
    let date = format!("{:04}{:02}{:02}", utc.wYear, utc.wMonth, utc.wDay);
    let time = format!(
        "{:02}{:02}{:02}-{:03}Z",
        utc.wHour, utc.wMinute, utc.wSecond, utc.wMilliseconds
    );
    let filename = |seq| {
        let mut stem = naming::stem(
            &prefs.template,
            &date,
            &time,
            dimensions.0,
            dimensions.1,
            "record",
            seq,
        )
        .ok_or_else(failed)?;
        stem.push_str(if gif { ".gif" } else { ".mp4" });
        Ok::<_, String>(PathBuf::from(stem))
    };
    if prefs.manual {
        return filename(1);
    }
    let root = if prefs.directory.is_empty() {
        videos()?
    } else {
        PathBuf::from(&prefs.directory)
    };
    // Pin the entire chain before looking up the first name, including when
    // the configured directory contains a junction or was externally edited.
    let _pins = export::recording_directory(&root.join(filename(1)?), gif).map_err(|_| failed())?;
    if !writable(&root) {
        return Err(failed());
    }
    for seq in 1..=100 {
        let path = root.join(filename(seq)?);
        match path.symlink_metadata() {
            Ok(_) if prefs.template.contains("{seq}") => continue,
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Stage::new(&path, gif)?.check()?;
                return Ok(path);
            }
            Err(_) => return Err(failed()),
        }
    }
    Err(tr((
        "Recording name already in use. Add {seq} to the filename template.",
        "Имя записи уже занято. Добавьте {seq} в шаблон имени файла.",
    ))
    .into())
}

pub(super) fn choose(
    h: HWND,
    prefs: &Preferences,
    dimensions: (u32, u32),
    gif: bool,
) -> Result<Option<PathBuf>, String> {
    let suggested = match candidate(prefs, dimensions, gif) {
        Ok(path) if !prefs.manual => return Ok(Some(path)),
        Ok(path) => path,
        Err(_) => {
            if !kirizen::notice::confirm(
                tr((
                    "Check the local folder, free space and filename. Use {seq} to avoid collisions. Choose a new file for this recording?",
                    "Проверьте локальную папку, место на диске и имя файла. Используйте {seq} для нумерации. Выбрать другой файл для этой записи?",
                )),
                tr((
                    "Recording destination unavailable",
                    "Нельзя сохранить запись",
                )),
                tr(("Choose file", "Выбрать файл")),
                tr(("Cancel", "Отмена")),
            ) {
                return Ok(None);
            }
            candidate(
                &Preferences {
                    manual: true,
                    ..Preferences::default()
                },
                dimensions,
                gif,
            )?
        }
    };
    manual(h, &suggested, gif)
}

fn manual(h: HWND, suggested: &Path, gif: bool) -> Result<Option<PathBuf>, String> {
    let mut name = super::wide(suggested.to_str().ok_or_else(failed)?);
    name.resize(32768, 0);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: h,
        lpstrFilter: if gif {
            w!("GIF\0*.gif\0")
        } else {
            w!("MP4\0*.mp4\0")
        },
        lpstrDefExt: if gif { w!("gif") } else { w!("mp4") },
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as _,
        Flags: OFN_NODEREFERENCELINKS
            | OFN_NOTESTFILECREATE
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: dialog borrows HWND, static filter and writable 32K buffer synchronously.
    unsafe {
        if GetSaveFileNameW(&mut dialog) == 0 {
            return if CommDlgExtendedError() == 0 {
                Ok(None)
            } else {
                Err(failed())
            };
        }
    }
    let n = name.iter().position(|&v| v == 0).ok_or_else(failed)?;
    let path = PathBuf::from(OsString::from_wide(&name[..n]));
    Stage::new(&path, gif)?.check()?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_sequences_only_on_confirmed_collision_and_checks_destination() {
        let root = std::env::temp_dir().join(format!("kirizen-movie-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut prefs = Preferences {
            directory: root.to_str().unwrap().into(),
            template: "{mode}-{width}x{height}-{seq}".into(),
            ..Preferences::default()
        };
        let first = root.join("record-320x240-001.mp4");
        assert_eq!(candidate(&prefs, (320, 240), false).unwrap(), first);
        std::fs::write(&first, b"original").unwrap();
        assert_eq!(
            candidate(&prefs, (320, 240), false).unwrap(),
            root.join("record-320x240-002.mp4")
        );
        assert_eq!(
            candidate(&prefs, (320, 240), true).unwrap(),
            root.join("record-320x240-001.gif")
        );
        prefs.template = "record-320x240-001".into();
        assert!(candidate(&prefs, (320, 240), false).is_err());
        assert_eq!(std::fs::read(&first).unwrap(), b"original");
        std::fs::remove_file(first).unwrap();
        std::fs::remove_dir(root).unwrap();
        assert!(candidate(&prefs, (320, 240), false).is_err());
        prefs.manual = true;
        assert_eq!(
            candidate(&prefs, (320, 240), false).unwrap(),
            Path::new("record-320x240-001.mp4")
        );
    }
}
