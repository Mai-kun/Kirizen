//! Resolve preferences on demand. Only the settings window follows changes live.
use crate::config::Theme;
use windows_sys::{
    Win32::{
        Graphics::Gdi::{COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor},
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

/// Colors are COLORREF values, with red in the low byte.
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: u32,
    pub surface: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub dark: bool,
}
/// Pick the greater of black/white contrast ratios on an sRGB COLORREF.
pub fn ink(color: u32) -> u32 {
    let c = |shift: u32| {
        let v = ((color >> shift) & 255) as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    if 0.2126 * c(0) + 0.7152 * c(8) + 0.0722 * c(16) > 0.17913 {
        0
    } else {
        0xffffff
    }
}

/// Exchange red and blue to convert between RGB hex and a Windows COLORREF.
pub fn native(rgb: u32) -> u32 {
    (rgb & 0x00ff00) | ((rgb & 255) << 16) | ((rgb >> 16) & 255)
}

fn system_dark() -> bool {
    let mut light = 1u32;
    let mut len = 4;
    // SAFETY: predefined key, static NUL-terminated inputs, DWORD-sized output.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            std::ptr::from_mut(&mut light).cast(),
            &mut len,
        ) == 0
            && light == 0
    }
}

fn high_contrast() -> bool {
    let mut data = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: writable SPI structure with matching size. No scheme pointer is retained.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            data.cbSize,
            std::ptr::from_mut(&mut data).cast(),
            0,
        ) != 0
            && data.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

pub fn motion(enabled: bool) -> bool {
    if !enabled || high_contrast() {
        return false;
    }
    let mut allowed = 0i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION returns a BOOL, does not retain its address.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            std::ptr::from_mut(&mut allowed).cast(),
            0,
        ) != 0
            && allowed != 0
    }
}

pub fn palette(theme: Theme, accent: u32) -> Palette {
    if high_contrast() {
        // SAFETY: System-owned colors returned by value.
        let (bg, fg, mark) = unsafe {
            (
                GetSysColor(COLOR_WINDOW),
                GetSysColor(COLOR_WINDOWTEXT),
                GetSysColor(COLOR_HIGHLIGHT),
            )
        };
        return Palette {
            background: bg,
            surface: bg,
            text: fg,
            muted: fg,
            accent: mark,
            dark: bg & 255 < 128,
        };
    }
    let dark = theme == Theme::Dark || (theme == Theme::System && system_dark());
    let [base, card, ink, muted] = if dark {
        [0x15191c, 0x20262b, 0xf5f7fa, 0xb3c2ca]
    } else {
        [0xf2f5f5, 0xffffff, 0x172b32, 0x425960]
    };
    Palette {
        background: native(base),
        surface: native(card),
        text: native(ink),
        muted: native(muted),
        accent: native(accent),
        dark,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn color_order() {
        assert_eq!(super::ink(0x00f000), 0);
        assert_eq!(super::ink(0xff0000), 0xffffff);
        assert_eq!(super::native(0xa85901), 0x0159a8);
    }
}
