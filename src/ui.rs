//! Minimal native feedback shared by the two Windows entry points.

use windows_sys::{
    Win32::{
        Globalization::GetUserDefaultUILanguage,
        UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    },
    core::w,
};

pub(crate) fn tr(en: &'static str, ru: &'static str) -> &'static str {
    // SAFETY: no arguments or resource ownership. LANGID's low ten bits
    // identify the primary language. Default to English outside Russian.
    if unsafe { GetUserDefaultUILanguage() } & 0x03ff == 0x19 {
        ru
    } else {
        en
    }
}

pub(crate) fn error(message: &str) {
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    // SAFETY: synchronous call, no owner, both strings remain NUL-terminated
    // and live throughout the dialog. Messages contain no captured content.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            w!("Kirizen"),
            MB_ICONERROR,
        )
    };
}
