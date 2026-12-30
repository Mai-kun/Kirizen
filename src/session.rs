//! One explicit desktop request. No dialog runs while the overlay or its source is live.

use crate::{error, mark, overlay, tr};
use kirizen::locale::key;
use kirizen::{
    clipboard::{self, ClipboardError, ClipboardFailure},
    config::{Action, CaptureFormat, Settings},
    export::{self, ExportError},
    image::ImageView,
    windows::{self, CaptureError},
};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE, SYSTEMTIME},
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            SystemInformation::GetSystemTime,
        },
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
    s, w,
};

type Status = Result<bool, &'static str>;

pub(crate) fn run(
    settings: &Settings,
    guard: std::os::windows::io::OwnedHandle,
    fullscreen: bool,
) -> (bool, bool, bool) {
    match request(settings, guard, fullscreen) {
        Ok(done) => done,
        Err(message) => {
            error(message);
            (false, false, false)
        }
    }
}

fn request(
    settings: &Settings,
    guard: std::os::windows::io::OwnedHandle,
    fullscreen: bool,
) -> Result<(bool, bool, bool), &'static str> {
    if settings.delay > 0
        && !crate::delay::wait(settings.delay)
            .map_err(|_| tr(key::COULD_NOT_COMPLETE_THE_SELECTION))?
    {
        return Ok((true, false, false));
    }
    mark("capture");
    let frozen = windows::capture().map_err(capture_message)?;
    #[cfg(feature = "timing")]
    for &(name, tick) in frozen.timing_events() {
        crate::timing::record(name, tick);
    }
    mark("pixels");
    let mut mode = "desktop";
    let selection = if fullscreen {
        let layout = frozen.view().layout();
        kirizen::image::Rect::new(0, 0, layout.width(), layout.height())
            .map(|rect| {
                Some((
                    rect,
                    overlay::completion(settings.capture_action(), settings.capture_auto_save()),
                    None,
                ))
            })
            .map_err(|_| ())
    } else {
        match overlay::select(&frozen, settings) {
            Ok(Some(overlay::Outcome::Capture(selection, name))) => {
                mode = name;
                Ok(Some(selection))
            }
            Ok(Some(request)) => {
                // Popup teardown and pointer release precede any child UI.
                let origin = frozen.source().origin();
                if matches!(request, overlay::Outcome::Recorder { area: Some(_), .. })
                    && windows::discover().as_ref() != Ok(frozen.source())
                {
                    return Err(capture_message(CaptureError::TopologyChanged));
                }
                frozen.close().map_err(capture_message)?;
                drop(guard);
                let launch = match request {
                    overlay::Outcome::Settings => kirizen::integration::preferences(false),
                    overlay::Outcome::Recorder {
                        options,
                        area,
                        start,
                    } => {
                        let location = if let Some(area) = area {
                            let [l, t, right, bottom] = area.bounds();
                            let x = origin.0 + l as i32;
                            let y = origin.1 + t as i32;
                            format!("{x},{y},{},{}", right - l, bottom - t)
                        } else {
                            "settings".to_owned()
                        };
                        kirizen::integration::record_selection(
                            start,
                            &location,
                            options.gif,
                            options.playback,
                            options.mic,
                            options.autosave,
                        )
                    }
                    overlay::Outcome::Capture(..) => unreachable!(),
                };
                launch.map_err(|_| tr((
                    "Could not open the companion. Keep all Kirizen programs together.",
                    "Не удалось открыть компонент. Все программы Kirizen должны быть в одной папке.",
                )))?;
                return Ok((true, false, false));
            }
            Ok(None) => Ok(None),
            Err(()) => Err(()),
        }
    };
    if let Ok(Some((rect, Action::Sample, _))) = selection {
        let [x, y, _, _] = rect.bounds();
        if windows::discover().as_ref() != Ok(frozen.source()) {
            return Err(capture_message(CaptureError::TopologyChanged));
        }
        let preview = crate::color::sample(frozen.view(), (x, y));
        frozen.close().map_err(capture_message)?;
        preview
            .and_then(crate::color::inspect)
            .map_err(|_| tr(("Cannot inspect that pixel.", "Не удалось прочитать цвет.")))?;
        return Ok((true, false, false));
    }
    if let Ok(Some((rect, Action::Scroll, ref mask))) = selection {
        if mask.is_some() {
            return Err(tr((
                "Scroll capture needs a rectangle.",
                "Для прокрутки нужен прямоугольник.",
            )));
        }
        let source = windows::discover().map_err(capture_message)?;
        if &source != frozen.source() {
            return Err(tr(key::COULD_NOT_COMPLETE_THE_SELECTION));
        }
        frozen.close().map_err(capture_message)?;
        let result = crate::scroll::run(&source, rect)?;
        drop(guard);
        if let Some(image) = result {
            crate::editor::run(settings, image, true).map_err(|_| tr(key::EDIT_FAILED))?;
        }
        return Ok((true, false, false));
    }
    let mut recall = None;
    let output = match selection {
        Ok(Some((rect, action, mask))) => {
            // A display change may have occurred during interaction.
            let current = windows::discover();
            if current.as_ref() != Ok(frozen.source()) {
                Err(capture_message(CaptureError::TopologyChanged))
            } else {
                mark("crop");
                let result = frozen.view().crop(rect);
                mark("cropped");
                result
                    .map_err(|_| ())
                    .and_then(|mut image| {
                        if let Some(mask) = mask {
                            mask.apply(&mut image)?;
                        } else if !fullscreen {
                            if matches!(action, Action::Copy | Action::Both) {
                                recall = current.ok().map(|desktop| (desktop, rect));
                            } else {
                                crate::previous::remember(frozen.source(), rect);
                            }
                        }
                        Ok(Some((image, action, mode)))
                    })
                    .map_err(|_| tr(key::COULD_NOT_CROP_THE_IMAGE))
            }
        }
        Ok(None) => Ok(None),
        Err(()) => Err(tr(key::COULD_NOT_COMPLETE_THE_SELECTION)),
    };
    frozen.close().map_err(capture_message)?;
    mark("closed");
    let Some((image, action, mode)) = output? else {
        return Ok((true, false, false));
    };
    if action == Action::Ocr {
        drop(guard);
        crate::ocr::show(image.view())?;
        return Ok((true, false, false));
    }
    // Keep listener IPC and optional history encoding off the clipboard
    // path. Other actions retain their original ordering and error behavior.
    let copied = matches!(action, Action::Copy | Action::Both)
        .then(|| publish(image.view(), action, settings, mode));
    if let Some((source, rect)) = recall {
        crate::previous::remember(&source, rect);
    }
    if crate::history::record(image.view(), settings).is_err() {
        error(tr((
            "Could not update local history. Check access and space.",
            "Не удалось обновить историю. Проверьте права и место.",
        )));
    }
    if action == Action::Edit {
        drop(guard);
        crate::editor::run(settings, image, true).map_err(|_| tr(key::EDIT_FAILED))?;
        return Ok((true, false, false));
    }
    let result = copied.unwrap_or_else(|| publish(image.view(), action, settings, mode));
    let (copy, save) = result.successes();
    drop(guard);
    if copy && settings.notifications {
        kirizen::integration::delivered();
        crate::notification::cache::notify(image.view());
    }
    drop(image);
    Ok((result.report(), copy, save))
}

fn capture_message(cause: CaptureError) -> &'static str {
    match cause {
        CaptureError::UnsupportedLayout
        | CaptureError::UnknownColor(_)
        | CaptureError::AdvancedColor => tr(key::UNSUPPORTED_DISPLAY_CONFIGURATION_KIRIZEN_NEEDS),
        CaptureError::TopologyChanged => tr(key::THE_DISPLAY_CONFIGURATION_CHANGED_START),
        CaptureError::AccessDenied => tr(key::WINDOWS_DENIED_SCREEN_CAPTURE_RETURN),
        _ => tr(key::CAPTURE_FAILED_CHECK_YOUR_DISPLAYS),
    }
}

struct Outputs {
    copy: Option<Result<(), ClipboardError>>,
    // Ok(false) means unrequested or canceled. Only Ok(true) published a file.
    save: Status,
    copy_error_shown: bool,
}

pub(crate) fn edited_output(
    image: ImageView<'_>,
    action: Action,
    settings: &Settings,
) -> (bool, bool) {
    let result = publish(image, action, settings, "edited");
    let done = result.successes();
    result.report();
    done
}

pub(crate) fn confirm(message: &str) -> bool {
    kirizen::notice::show(message, MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING) == IDYES
}
// A long-lived document can outlive a policy change. Never expand its
// permissions or use consent that has since been revoked.
fn permitted(original: &Settings, current: Option<&Settings>) -> (bool, bool) {
    current.map_or((false, false), |s| {
        (
            original.clipboard_history && s.clipboard_history,
            original.clipboard_cloud && s.clipboard_cloud,
        )
    })
}
#[test]
fn revoked_or_unavailable_permissions_are_private() {
    let all = Settings {
        clipboard_history: true,
        clipboard_cloud: true,
        ..Settings::default()
    };
    let local = Settings {
        clipboard_history: true,
        ..Settings::default()
    };
    assert_eq!(permitted(&all, Some(&local)), (true, false));
    assert_eq!(permitted(&local, Some(&all)), (true, false));
    assert_eq!(permitted(&all, None), (false, false));
    assert_eq!(permitted(&all, Some(&Settings::default())), (true, false));
    let private = Settings {
        clipboard_history: false,
        ..Settings::default()
    };
    assert_eq!(permitted(&all, Some(&private)), (false, false));
    assert_eq!(permitted(&private, Some(&local)), (false, false));
}
fn publish(image: ImageView<'_>, action: Action, settings: &Settings, mode: &str) -> Outputs {
    let copy = (matches!(action, Action::Copy | Action::Both)
        // Direct freeform Copy advertises both formats before drawing.
        // The PNG preserves alpha. Editor output still confirms the fallback.
        && (mode == "freeform" || !image.has_alpha()
            || confirm(tr((
                "Copy a transparent PNG and a bitmap on white? Some apps paste only the bitmap.",
                "Скопировать прозрачный PNG и изображение на белом фоне? Некоторые приложения вставляют только второй вариант.",
            )))))
    .then(|| {
        let (history, cloud) = permitted(settings, kirizen::config::load().ok().as_ref());
        clipboard::publish_with_policy(image, history, cloud)
    });
    let mut copy_error_shown = false;
    let save = if matches!(action, Action::Save | Action::Both) {
        // Attempt the requested save regardless of the clipboard outcome.
        if mode != "edited" {
            automatic_save(image, settings, mode)
        } else {
            save(image, Some(settings), mode)
        }
    } else if let Some(Err(e @ ClipboardError::BeforeTransfer { .. })) = copy {
        let answer = offer_save(copy_error(e));
        copy_error_shown = answer != 0;
        if answer == IDYES {
            save(image, None, mode)
        } else {
            Ok(false)
        }
    } else {
        Ok(false)
    };
    Outputs {
        copy,
        save,
        copy_error_shown,
    }
}

impl Outputs {
    fn successes(&self) -> (bool, bool) {
        (self.copy == Some(Ok(())), self.save == Ok(true))
    }

    fn report(self) -> bool {
        let (copied, saved) = self.successes();
        let copy_failure = self.copy.and_then(Result::err);
        let mut messages = Vec::new();
        if let Some(e) = copy_failure
            && !self.copy_error_shown
        {
            messages.push(copy_error(e));
            if saved {
                messages.push(tr(key::PNG_SAVED))
            }
        }
        if let Err(e) = self.save {
            if copied {
                messages.push(tr(key::IMAGE_COPIED))
            }
            messages.push(e);
        }
        if !messages.is_empty() {
            error(&messages.join("\n"))
        }

        copy_failure.is_none() && self.save.is_ok()
    }
}

fn copy_error(failure: ClipboardError) -> &'static str {
    match failure {
        ClipboardError::PartialTransfer { .. } => tr((
            "Windows received the PNG but rejected the bitmap. Check the paste result in an app that accepts PNG.",
            "Windows приняла PNG, но отклонила растровую копию. Проверьте вставку в приложении с поддержкой PNG.",
        )),
        ClipboardError::AfterTransfer { .. } => tr(key::WINDOWS_RECEIVED_THE_IMAGE_BUT),
        ClipboardError::BeforeTransfer { cause, .. } => match cause {
            ClipboardFailure::BudgetExceeded | ClipboardFailure::Allocation(_) => tr((
                "This image needs more memory to copy. Save a PNG or copy a smaller selection.",
                "Для копирования не хватает памяти. Сохраните PNG или скопируйте меньшую область.",
            )),
            ClipboardFailure::EncodePng | ClipboardFailure::RegisterPng(_) => tr((
                "Could not prepare a transparent PNG. The clipboard is unchanged.",
                "Не удалось подготовить прозрачный PNG. Буфер обмена не изменён.",
            )),
            ClipboardFailure::RegisterMarker(_) => tr((
                "Could not apply clipboard privacy preferences. The clipboard is unchanged.",
                "Не удалось применить настройки приватности. Буфер обмена не изменён.",
            )),
            ClipboardFailure::Unavailable(_) => tr(key::THE_CLIPBOARD_IS_BUSY),
            ClipboardFailure::SetMarker(_) | ClipboardFailure::SetImage(_) => {
                tr(key::COPY_FAILED_AFTER_CLEARING_THE)
            }
            _ => tr(key::COULD_NOT_COPY_THE_IMAGE),
        },
    }
}

fn offer_save(reason: &str) -> i32 {
    let question = tr(key::SAVE_AS_PNG_INSTEAD);
    kirizen::notice::show(
        &format!("{reason}\n{question}"),
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
    )
}

#[cfg(test)]
fn filename(utc: SYSTEMTIME) -> String {
    format!(
        "Kirizen-{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}Z.png",
        utc.wYear, utc.wMonth, utc.wDay, utc.wHour, utc.wMinute, utc.wSecond, utc.wMilliseconds
    )
}

/// Resolve the shell location only after clipboard ownership has transferred.
fn default_directory() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{CSIDL_MYPICTURES, SHGetFolderPathW};
    let mut buffer = [0u16; 260];
    // SAFETY: SHGetFolderPathW copies at most MAX_PATH units, with the
    // current user and current location. No shell allocation is retained.
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_MYPICTURES as i32,
            null_mut(),
            0,
            buffer.as_mut_ptr(),
        )
    } != 0
    {
        return None;
    }
    let pictures = PathBuf::from(OsString::from_wide(
        &buffer[..buffer.iter().position(|&c| c == 0)?],
    ));
    export::pictures_directory(&pictures).ok()
}

pub(crate) fn automatic_save(image: ImageView<'_>, settings: &Settings, mode: &str) -> Status {
    let failed = tr((
        "Auto-save failed. Check the local folder, image size and free space.",
        "Не удалось сохранить снимок. Проверьте локальную папку, размер снимка и свободное место.",
    ));
    let root = settings
        .directory
        .clone()
        .or_else(default_directory)
        .ok_or(failed)?;
    let ext = match settings.format {
        CaptureFormat::Png => "png",
        CaptureFormat::Jpeg => "jpg",
        CaptureFormat::Webp => "webp",
    };
    let mut utc = SYSTEMTIME::default();
    // SAFETY: UTC is a writable local SYSTEMTIME. Use one timestamp for all retries.
    unsafe { GetSystemTime(&mut utc) };
    let date = format!("{:04}{:02}{:02}", utc.wYear, utc.wMonth, utc.wDay);
    let time = format!(
        "{:02}{:02}{:02}-{:03}Z",
        utc.wHour, utc.wMinute, utc.wSecond, utc.wMilliseconds
    );
    mark("save");
    // The automatic JPEG policy uses the same white matte as editor JPEG.
    let encoded = (ext != "png")
        .then(|| crate::codecs::encode(image, ext, settings.quality))
        .transpose()
        .map_err(|_| failed)?;
    for seq in 1..=100 {
        let name = kirizen::naming::stem(
            &settings.template,
            &date,
            &time,
            image.layout().width(),
            image.layout().height(),
            mode,
            seq,
        )
        .ok_or(failed)?;
        let path = root.join(format!("{name}.{ext}"));
        let result = match &encoded {
            None => export::save_png(image, &path),
            Some(bytes) => export::save_encoded(bytes, &path, ext),
        };
        match result {
            Ok(()) => {
                mark("saved");
                return Ok(true);
            }
            Err(ExportError::AlreadyExists) if settings.template.contains("{seq}") => continue,
            Err(ExportError::AlreadyExists) => break,
            Err(ExportError::Cleanup { .. }) => return Err(tr(key::SAVE_FAILED_A_TEMPORARY_IMAGE)),
            Err(_) => return Err(failed),
        }
    }
    Err(tr((
        "Auto-save could not find a free filename. Use {seq} or change the template.",
        "Для автосохранения нет свободного имени. Добавьте {seq} или измените шаблон.",
    )))
}

pub(crate) fn save(image: ImageView<'_>, settings: Option<&Settings>, mode: &str) -> Status {
    let mut automatic = None;
    let mut seq = 1u16;
    let mut utc = SYSTEMTIME::default();
    // SAFETY: Windows fills this writable stack value synchronously.
    unsafe { GetSystemTime(&mut utc) };
    let generated = |seq: u16| {
        let config = settings?;
        let root = config.directory.as_ref()?;
        let date = format!("{:04}{:02}{:02}", utc.wYear, utc.wMonth, utc.wDay);
        let time = format!(
            "{:02}{:02}{:02}-{:03}Z",
            utc.wHour, utc.wMinute, utc.wSecond, utc.wMilliseconds
        );
        let name = kirizen::naming::stem(
            &config.template,
            &date,
            &time,
            image.layout().width(),
            image.layout().height(),
            mode,
            seq,
        )?;
        Some(root.join(format!("{name}.png")))
    };
    if settings.is_some_and(|s| s.directory.is_some()) {
        automatic = generated(seq);
        if automatic.is_none() {
            return Err(tr(key::CHOOSE_A_NEW_PNG_FILE));
        }
    }
    loop {
        // Retry only confirmed name collisions using the no-replace publisher.
        let was_automatic = automatic.is_some();
        let path = match automatic.take() {
            Some(path) => path,
            None => match destination().map_err(|_| tr(key::COULD_NOT_OPEN_OR_COMPLETE))? {
                Some(path) => path,
                None => return Ok(false),
            },
        };
        mark("save");
        let result = export::save_png(image, &path);
        match result {
            Ok(()) => {
                mark("saved");
                return Ok(true);
            }
            Err(ExportError::AlreadyExists)
                if was_automatic
                    && seq < 100
                    && settings.is_some_and(|s| s.template.contains("{seq}")) =>
            {
                seq += 1;
                automatic = generated(seq);
            }
            Err(ExportError::AlreadyExists) => error(tr(key::FILE_ALREADY_EXISTS_CHOOSE_A)),
            Err(ExportError::InvalidPath | ExportError::Create(_) | ExportError::Publish(_)) => {
                error(tr(key::CHOOSE_A_NEW_PNG_FILE))
            }
            Err(ExportError::Cleanup { .. }) => {
                return Err(tr(key::SAVE_FAILED_A_TEMPORARY_IMAGE));
            }
            _ if was_automatic => error(tr(key::COULD_NOT_SAVE_PNG_CHOOSE)),
            _ => {
                return Err(tr(key::COULD_NOT_SAVE_PNG_CHECK));
            }
        }
    }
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
    picker(false)
}
pub(crate) fn picker(open: bool) -> Result<Option<PathBuf>, ()> {
    file_dialog(open, "png")
}
pub(crate) fn file_dialog(open: bool, ext: &str) -> Result<Option<PathBuf>, ()> {
    let mut name = vec![0u16; 32_768];
    let (title, filter, extension) = match ext {
        "jpg" => (w!("Kirizen — JPEG"), w!("JPEG (*.jpg)\0*.jpg\0"), w!("jpg")),
        "webp" => (
            w!("Kirizen — WebP"),
            w!("WebP (*.webp)\0*.webp\0"),
            w!("webp"),
        ),
        _ => (w!("Kirizen — PNG"), w!("PNG (*.png)\0*.png\0"), w!("png")),
    };
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: title,
        lpstrFilter: filter,
        nFilterIndex: 1,
        lpstrDefExt: extension,
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as u32,
        Flags: (if open { OFN_FILEMUSTEXIST } else { 0 })
            | OFN_EXPLORER
            | OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | OFN_NOTESTFILECREATE
            | OFN_NODEREFERENCELINKS,
        ..Default::default()
    };
    // SAFETY: Load the system DLL only on explicit save or open. The two signatures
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
            GetProcAddress(
                library.0,
                if open {
                    s!("GetOpenFileNameW")
                } else {
                    s!("GetSaveFileNameW")
                },
            )
            .ok_or(())?,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_outcomes_and_cancellation() {
        let failed = Err(ClipboardError::BeforeTransfer {
            cause: ClipboardFailure::Unavailable(5),
            cleanup: None,
        });
        let uncertain = Err(ClipboardError::AfterTransfer {
            cleanup: ClipboardFailure::Close(5),
        });
        let partial = Err(ClipboardError::PartialTransfer {
            cause: ClipboardFailure::SetBitmapAfterPng(8),
            cleanup: None,
        });
        for (copy, save, expected) in [
            (None, Ok(false), (false, false)),
            (Some(Ok(())), Ok(true), (true, true)),
            (Some(Ok(())), Ok(false), (true, false)),
            (Some(Ok(())), Err("write"), (true, false)),
            (Some(failed), Ok(true), (false, true)),
            (Some(uncertain), Ok(true), (false, true)),
            (Some(uncertain), Err("write"), (false, false)),
            (Some(partial), Ok(true), (false, true)),
            (Some(partial), Ok(false), (false, false)),
        ] {
            let results = Outputs {
                copy,
                save,
                copy_error_shown: false,
            };
            assert_eq!(results.successes(), expected);
        }
    }

    #[test]
    fn timestamp_is_a_single_utc_basename() {
        let utc = SYSTEMTIME {
            wYear: 2026,
            wMonth: 9,
            wDay: 3,
            wHour: 5,
            wMinute: 7,
            wSecond: 23,
            wMilliseconds: 31,
            ..Default::default()
        };
        assert_eq!(filename(utc), "Kirizen-20260903-050723-031Z.png");
    }
}
