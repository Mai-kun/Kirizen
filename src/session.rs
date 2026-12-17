//! One explicit desktop request. No dialog runs while the overlay or its source is live.

use crate::{
    error, mark,
    overlay::{self, Action},
    tr,
};
use kirizen::{
    clipboard::{self, ClipboardError, ClipboardFailure},
    export::{self, ExportError},
    image::ImageView,
    windows::{self, CaptureError},
};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::{
            Controls::Dialogs::*,
            WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW},
        },
    },
    s, w,
};

type Status = Result<bool, &'static str>;

pub(crate) fn run() -> bool {
    match request() {
        Ok(done) => done,
        Err(message) => {
            error(message);
            false
        }
    }
}

fn request() -> Status {
    mark("capture");
    let frozen = windows::capture().map_err(capture_message)?;
    mark("pixels");
    let selection = overlay::select(&frozen);
    let output = match selection {
        Ok(Some((rect, action))) => {
            // A display change may have occurred during interaction.
            if windows::discover().as_ref() != Ok(frozen.source()) {
                Err(capture_message(CaptureError::TopologyChanged))
            } else {
                mark("crop");
                let result = frozen.view().crop(rect);
                mark("cropped");
                result.map(|image| Some((image, action))).map_err(|_| {
                    tr(
                        "Could not crop the image. Try a smaller selection.",
                        "Не удалось вырезать область. Выберите область поменьше.",
                    )
                })
            }
        }
        Ok(None) => Ok(None),
        Err(()) => Err(tr(
            "Could not complete the selection. Try capturing again.",
            "Не удалось завершить выделение. Повторите захват.",
        )),
    };
    frozen.close().map_err(capture_message)?;
    mark("closed");
    match output? {
        None => Ok(true),
        Some((image, Action::Copy)) => copy(image.view()),
        Some((image, Action::Save)) => save(image.view()),
    }
}

fn capture_message(cause: CaptureError) -> &'static str {
    match cause {
        CaptureError::UnsupportedLayout
        | CaptureError::UnknownColor(_)
        | CaptureError::AdvancedColor => tr(
            "Unsupported display configuration. Kirizen needs a contiguous SDR desktop.",
            "Конфигурация экранов не поддерживается. Нужен единый рабочий стол SDR без разрывов.",
        ),
        CaptureError::TopologyChanged => tr(
            "The display configuration changed. Start a new capture.",
            "Конфигурация экранов изменилась. Повторите захват.",
        ),
        CaptureError::AccessDenied => tr(
            "Windows denied screen capture. Return to your ordinary desktop.",
            "Windows запретила захват экрана. Вернитесь на обычный рабочий стол.",
        ),
        _ => tr(
            "Capture failed. Check your displays and try again.",
            "Сбой захвата. Проверьте экраны и повторите попытку.",
        ),
    }
}

fn copy(image: ImageView<'_>) -> Status {
    let reason = match clipboard::publish(image) {
        Ok(()) => return Ok(true),
        Err(ClipboardError::AfterTransfer { .. }) => {
            return Err(tr(
                "Windows received the image but clipboard cleanup failed. Check whether you can paste it.",
                "Windows получила снимок, но произошла ошибка завершения операции. Проверьте вставку.",
            ));
        }
        Err(ClipboardError::BeforeTransfer { cause, .. }) => match cause {
            ClipboardFailure::Unavailable(_) => tr("The clipboard is busy.", "Буфер обмена занят."),
            ClipboardFailure::SetMarker(_) | ClipboardFailure::SetImage(_) => tr(
                "Copy failed after clearing the clipboard.",
                "Не удалось скопировать снимок после очистки буфера обмена.",
            ),
            _ => tr(
                "Could not copy the image.",
                "Не удалось скопировать снимок.",
            ),
        },
    };
    let question = tr("Save as PNG instead?", "Сохранить в PNG?");
    let text: Vec<u16> = format!("{reason}\n{question}\0").encode_utf16().collect();
    // SAFETY: No owner window. The terminated strings live through the modal call.
    let answer = unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            w!("Kirizen"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        )
    };
    match answer {
        IDYES => save(image),
        0 => Err(reason),
        _ => Ok(false), // The copy failure has already been shown.
    }
}

fn save(image: ImageView<'_>) -> Status {
    // Each iteration requires a fresh explicit confirmation. Never overwrite.
    while let Some(path) = destination().map_err(|_| {
        tr(
            "Could not open or complete the Save dialog.",
            "Не удалось выбрать файл для сохранения.",
        )
    })? {
        mark("save");
        let result = export::save_png(image, &path);
        match result {
            Ok(()) => {
                mark("saved");
                return Ok(true);
            }
            Err(ExportError::AlreadyExists) => error(tr(
                "File already exists. Choose a new name.",
                "Файл уже существует. Выберите другое имя.",
            )),
            Err(ExportError::InvalidPath | ExportError::Create(_) | ExportError::Publish(_)) => {
                error(tr(
                    "Choose a new .png file in a writable local folder.",
                    "Выберите новый файл .png в локальной папке с правом записи.",
                ))
            }
            Err(ExportError::Cleanup { .. }) => {
                return Err(tr(
                    "Save failed. A temporary image may remain in the selected folder.",
                    "Сбой сохранения. В выбранной папке мог остаться временный файл снимка.",
                ));
            }
            _ => {
                return Err(tr(
                    "Could not save PNG. Check available memory and disk space.",
                    "Не удалось сохранить PNG. Проверьте свободную память и место на диске.",
                ));
            }
        }
    }
    Ok(true)
}

struct DialogLibrary(HMODULE);

impl Drop for DialogLibrary {
    fn drop(&mut self) {
        // SAFETY: One successful load, all calls finished, no exported pointers escape.
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

fn destination() -> Result<Option<PathBuf>, ()> {
    let mut name = vec![0u16; 32_768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: w!("Kirizen — PNG"),
        lpstrFilter: w!("PNG (*.png)\0*.png\0"),
        nFilterIndex: 1,
        lpstrDefExt: w!("png"),
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | OFN_NOTESTFILECREATE
            | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    // SAFETY: Load the system DLL only on explicit save. The two signatures
    // match commdlg.h. Both procedures are used only within the module guard.
    // The single-selection buffer holds nMaxFile UTF-16 units. The filter
    // ends in two NULs. All pointers remain valid for the synchronous dialog.
    unsafe {
        let handle = LoadLibraryExW(w!("comdlg32.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if handle.is_null() {
            return Err(());
        }
        let library = DialogLibrary(handle);
        type Save = unsafe extern "system" fn(*mut OPENFILENAMEW) -> i32;
        type ExtendedError = unsafe extern "system" fn() -> u32;
        type Proc = unsafe extern "system" fn() -> isize;
        let show = std::mem::transmute::<Proc, Save>(
            GetProcAddress(library.0, s!("GetSaveFileNameW")).ok_or(())?,
        );
        let last_error = std::mem::transmute::<Proc, ExtendedError>(
            GetProcAddress(library.0, s!("CommDlgExtendedError")).ok_or(())?,
        );
        if show(&mut dialog) == 0 {
            return if last_error() == 0 { Ok(None) } else { Err(()) };
        }
    }
    let end = name.iter().position(|&unit| unit == 0).ok_or(())?;
    Ok(Some(OsString::from_wide(&name[..end]).into()))
}
