//! Explicit offline OCR. No WinRT object is created until language selection.
//! Use a private apartment so the editor's message thread never changes COM mode.
use kirizen::{image::ImageView, locale::tr};
use std::{cell::RefCell, thread};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::GetActiveWindow, WindowsAndMessaging::*},
};

fn unavailable() -> &'static str {
    tr((
        "Windows OCR is unavailable here. Check the installed recognition language.",
        "Распознавание Windows недоступно. Проверьте установленный язык распознавания.",
    ))
}

fn failed() -> &'static str {
    tr((
        "Could not read the text. Try a smaller, clearer area.",
        "Не удалось прочитать текст. Выберите меньшую область с чётким текстом.",
    ))
}

/// Composite straight alpha on white before recognition. Gray8 avoids carrying
/// the desktop's reserved byte and needs only one byte per pixel in WinRT.
fn gray(image: ImageView<'_>) -> Result<Vec<u8>, &'static str> {
    let l = image.layout();
    let count = l.width() as usize * l.height() as usize;
    if count > 16 << 20 {
        return Err(failed());
    }
    let mut result = Vec::new();
    result.try_reserve_exact(count).map_err(|_| failed())?;
    for row in image.bytes().chunks_exact(l.stride()) {
        for &[b, g, r, x] in row[..l.width() as usize * 4].as_chunks::<4>().0 {
            let luma = (77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b) + 128) >> 8;
            let a = if image.has_alpha() { u32::from(x) } else { 255 };
            result.push(((luma * a + (255 - a) * 255 + 127) / 255) as u8);
        }
    }
    Ok(result)
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: constructed once on the same thread after RoInitialize
        // succeeds. All request-local interfaces have finished and dropped.
        unsafe { RoUninitialize() }
    }
}

fn run(image: ImageView<'_>, language: &str) -> Result<String, &'static str> {
    #[cfg(test)]
    let start = std::time::Instant::now();
    // SAFETY: fresh worker, no pre-existing COM initialization by Kirizen.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| unavailable())?;
    let _apartment = Apartment;
    let lang = Language::CreateLanguage(&HSTRING::from(language)).map_err(|_| unavailable())?;
    if !OcrEngine::IsLanguageSupported(&lang).map_err(|_| unavailable())? {
        return Err(unavailable());
    }
    let layout = image.layout();
    let max = OcrEngine::MaxImageDimension().map_err(|_| unavailable())?;
    if layout.width().max(layout.height()) > max {
        return Err(tr((
            "Image exceeds the Windows OCR dimension limit. Crop it first.",
            "Размер превышает предел распознавания Windows. Сначала обрежьте изображение.",
        )));
    }
    let engine = OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| unavailable())?;
    #[cfg(test)]
    let initialized = std::time::Instant::now();
    let bitmap = {
        let writer = DataWriter::new().map_err(|_| failed())?;
        writer.WriteBytes(&gray(image)?).map_err(|_| failed())?;
        let buffer = writer.DetachBuffer().map_err(|_| failed())?;
        SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Gray8,
            layout.width() as i32,
            layout.height() as i32,
        )
        .map_err(|_| failed())?
    };
    #[cfg(test)]
    let pixels = std::time::Instant::now();
    let result = engine.RecognizeAsync(&bitmap).and_then(|op| op.join());
    bitmap.Close().map_err(|_| failed())?;
    let lines = result.and_then(|out| out.Lines()).map_err(|_| failed())?;
    let n = lines.Size().map_err(|_| failed())?;
    if n > 4096 {
        return Err(failed());
    }
    let mut text = String::new();
    for i in 0..n {
        let line = lines
            .GetAt(i)
            .and_then(|line| line.Text())
            .map_err(|_| failed())?;
        if line.len() > 16384 || line.contains(&0) {
            return Err(failed());
        }
        if i != 0 {
            text.push_str("\r\n")
        }
        text.push_str(&line.to_string_lossy());
        if text.len() > 256 << 10 {
            return Err(failed());
        }
    }
    #[cfg(test)]
    println!(
        "ocr init_us={} bitmap_us={} recognition_us={}",
        (initialized - start).as_micros(),
        (pixels - initialized).as_micros(),
        pixels.elapsed().as_micros()
    );
    if text.trim().is_empty() {
        return Err(tr((
            "No text found. Check the language and selection.",
            "Текст не найден. Проверьте язык и выделенную область.",
        )));
    }
    Ok(text)
}

/// Synchronous at the caller boundary. Windows does not promise a deadline.
pub fn recognize(image: ImageView<'_>, language: &str) -> Result<String, &'static str> {
    if !matches!(language, "ru" | "en-US") {
        return Err(unavailable());
    }
    thread::scope(|s| {
        thread::Builder::new()
            .spawn_scoped(s, move || run(image, language))
            .map_err(|_| failed())?
            .join()
            .map_err(|_| failed())?
    })
}

// Keep recognized text out of window titles, diagnostics and raw callback
// pointers. A list box provides keyboard scrolling without an edit control's
// built-in clipboard publication, which would omit our privacy marker.
thread_local! { static RESULT:RefCell<String>=const{RefCell::new(String::new())}; }

unsafe extern "system" fn dialog(hwnd: HWND, msg: u32, wp: WPARAM, _: LPARAM) -> isize {
    // SAFETY: children belong to our modal template. LB_ADDSTRING copies
    // every NUL-terminated row synchronously. EndDialog uses scalar results.
    unsafe {
        match msg {
            WM_INITDIALOG => {
                let list = GetDlgItem(hwnd, 15);
                if list.is_null() {
                    return 1;
                }
                let ok = RESULT.with(|s| {
                    let mut extent = 0;
                    for line in s.borrow().lines() {
                        let label: Vec<_> = line.encode_utf16().chain([0]).collect();
                        extent = extent.max(label.len() * 32);
                        if SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as isize) < 0 {
                            return false;
                        }
                    }
                    SendMessageW(list, LB_SETHORIZONTALEXTENT, extent, 0);
                    true
                });
                if !ok {
                    EndDialog(hwnd, -1);
                }
            }
            WM_CLOSE => {
                EndDialog(hwnd, 2);
            }
            WM_COMMAND if matches!(wp, 2 | 10 | 11 | 12) => {
                EndDialog(hwnd, wp as isize);
            }
            _ => return 0,
        }
        1
    }
}

/// Standard Unicode DLGTEMPLATE, followed by aligned DLGITEMTEMPLATE records.
/// Only fixed localized labels enter the template. Units scale with the font.
fn prompt(result: bool) -> isize {
    let style = WS_POPUP
        | WS_CAPTION
        | WS_SYSMENU
        | ((DS_CENTER | DS_SETFONT | DS_MODALFRAME | DS_SETFOREGROUND) as u32);
    let y = if result { 163 } else { 12 };
    let mut t = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        if result { 5 } else { 3 },
        0,
        0,
        338,
        y + 32,
        0,
        0,
    ];
    t.extend(
        tr((
            "Kirizen · Local text recognition",
            "Kirizen · Распознавание текста",
        ))
        .encode_utf16(),
    );
    t.extend([0, 10]);
    t.extend("Segoe UI".encode_utf16().chain([0]));
    let mut item = |id: u16, kind: u16, extra: u32, rect: [u16; 4], text: &str| {
        if !t.len().is_multiple_of(2) {
            t.push(0)
        }
        let style = WS_VISIBLE | WS_CHILD | WS_TABSTOP | extra;
        t.extend([style as u16, (style >> 16) as u16, 0, 0]);
        t.extend(rect);
        t.extend([id, 0xffff, kind]);
        t.extend(text.encode_utf16().chain([0, 0]));
    };
    if result {
        item(
            15,
            0x83,
            WS_BORDER | WS_VSCROLL | WS_HSCROLL | (LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32,
            [10, 10, 318, 144],
            "",
        );
    }
    item(10, 0x80, 0, [10, y, 68, 20], "English");
    item(11, 0x80, 0, [82, y, 68, 20], "Русский");
    if result {
        item(
            12,
            0x80,
            0,
            [162, y, 94, 20],
            tr(("Copy text", "Копировать текст")),
        );
    }
    item(2, 0x80, 0, [260, y, 68, 20], tr(("Close", "Закрыть")));
    if !t.len().is_multiple_of(2) {
        t.push(0)
    }
    let aligned: Vec<u32> = t
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| u32::from(a) | (u32::from(b) << 16))
        .collect();
    // SAFETY: DWORD-aligned local template above includes all declared items
    // and terminators and lives through this modal call. Same-thread owner.
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(std::ptr::null()),
            aligned.as_ptr().cast(),
            GetActiveWindow(),
            Some(dialog),
            0,
        )
    }
}

pub fn show(image: ImageView<'_>) -> Result<(), &'static str> {
    let mut text = String::new();
    loop {
        let result = !text.is_empty();
        RESULT.set(text);
        let action = prompt(result);
        text = RESULT.take();
        match action {
            2 => return Ok(()),
            10 | 11 => match recognize(image, if action == 10 { "en-US" } else { "ru" }) {
                Ok(recognized) => text = recognized,
                Err(reason) => kirizen::locale::error(reason),
            },
            12 if result => {
                if crate::color::copy_text(&text).is_ok() {
                    return Ok(());
                }
                kirizen::locale::error(tr((
                    "Cannot copy text. Check the clipboard.",
                    "Не удалось скопировать текст. Проверьте буфер обмена.",
                )));
            }
            _ => return Err(failed()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kirizen::image::Layout;
    #[test]
    fn gray_handles_stride_and_alpha() {
        let bytes = [0, 0, 255, 0, 1, 1, 1, 1, 0, 255, 0, 255, 2, 2, 2, 2];
        let layout = Layout::new(1, 2, 8).unwrap();
        assert_eq!(
            gray(ImageView::new(layout, &bytes).unwrap()).unwrap(),
            [77, 149]
        );
        assert_eq!(
            gray(ImageView::bgra(layout, &bytes).unwrap()).unwrap(),
            [255, 149]
        );
    }
    #[test]
    #[ignore = "explicit local OCR language qualification using synthetic Segoe UI text"]
    fn installed_languages() {
        let mut errors = 0;
        for (lang, phrase) in [("en-US", "Summer garden"), ("ru", "Летний сад")] {
            let (w, h, coverage) = crate::editor::ocr_fixture(phrase);
            let layout = Layout::packed(w + 48, h + 48).unwrap();
            let mut image = vec![255; layout.byte_len()];
            for (i, c) in coverage.into_iter().enumerate() {
                let at = (i / w as usize + 24) * layout.stride() + (i % w as usize + 24) * 4;
                image[at..at + 3].fill(255 - c);
            }
            let view = ImageView::new(layout, &image).unwrap();
            for index in 0..3 {
                let start = std::time::Instant::now();
                let result = recognize(view, lang);
                let exact = result.as_deref() == Ok(phrase);
                println!(
                    "ocr language={lang} trial={index} total_us={} success={} exact={exact}",
                    start.elapsed().as_micros(),
                    result.is_ok()
                );
                errors += usize::from(result.is_err());
            }
        }
        assert_eq!(
            errors, 0,
            "Windows could not recognize one or more synthetic fixtures"
        );
    }
}
