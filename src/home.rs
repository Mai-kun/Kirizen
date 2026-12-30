//! Short-lived launcher. Only this visible UI asks for live listener status.
use super::*;
use windows_sys::Win32::System::SystemServices::{SS_NOPREFIX, SS_RIGHT};

pub(super) const PAGE: i32 = 500;
pub(super) const REGION: i32 = 501;
const TOGGLE: i32 = 509;
const STATE: i32 = 510;
const SHORTCUT: i32 = 511;
const REGISTRATION: i32 = 512;
const SIGN_IN: i32 = 513;
pub(super) const WIDTH: i32 = 504;
pub(super) const HEIGHT: i32 = 444;

type Launch = fn() -> std::io::Result<()>;
// Native Segoe MDL2 glyphs are decorative. The accessible name of each
// pushbutton is its full localized text, independent of the installed font.
const ACTIONS: [(kirizen::locale::Message, u16, Launch); 8] = [
    (
        ("Take screenshot", "Сделать снимок"),
        0xe8c8,
        integration::capture,
    ),
    (
        ("Capture all screens", "Снимок всех экранов"),
        0xe740,
        integration::fullscreen,
    ),
    (
        ("Capture window", "Снимок окна"),
        0xe737,
        integration::isolated_window,
    ),
    (
        ("Record screen", "Запись экрана"),
        0xe714,
        integration::open_recorder,
    ),
    (
        ("Open in editor", "Открыть в редакторе"),
        0xe8e5,
        integration::open_png,
    ),
    (
        ("Screenshot history", "История снимков"),
        0xe81c,
        integration::open_history,
    ),
    (("Settings", "Настройки"), 0xe713, || {
        integration::preferences(false)
    }),
    (("Updates", "Обновления"), 0xe895, || {
        integration::preferences(true)
    }),
];

pub(super) fn muted(id: i32) -> bool {
    matches!(id, SIGN_IN | REGISTRATION)
}

// SAFETY: the caller holds this button's live drawing DC with colors set.
pub(super) unsafe fn icon(id: i32, dc: HDC, area: &mut RECT, dpi: u32) -> bool {
    let Some(&(_, glyph, _)) = ACTIONS.get((id - REGION) as usize) else {
        return false;
    };
    // SAFETY: use a local font only during this paint, restore the borrowed
    // original font before deleting ours. DrawText reads one UTF-16 unit.
    unsafe {
        let font = CreateFontW(
            -scale(18, dpi),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            w!("Segoe MDL2 Assets"),
        );
        if !font.is_null() {
            let old = SelectObject(dc, font);
            let mut glyph_box = *area;
            glyph_box.left += scale(14, dpi);
            glyph_box.right = glyph_box.left + scale(22, dpi);
            DrawTextW(
                dc,
                &glyph,
                1,
                &mut glyph_box,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            DeleteObject(font);
        }
    }
    area.left += scale(46, dpi);
    true
}

#[derive(Default)]
pub(super) struct Status {
    running: Option<bool>,
    failure: Option<&'static str>,
    labels: [String; 5],
}

fn registration(active: Option<Hotkey>, configured: Hotkey, failure: Option<&str>) -> String {
    if let Some(key) = active {
        if key == configured {
            tr(("Registered", "Зарегистрировано")).into()
        } else {
            format!(
                "{} · {key}",
                tr((
                    "Different shortcut registered",
                    "Зарегистрировано другое сочетание"
                ))
            )
        }
    } else if let Some(message) = failure {
        message.to_owned()
    } else {
        tr(("Not registered", "Не зарегистрировано")).into()
    }
}

impl Form {
    pub(super) fn home(&mut self, status: &mut Status) -> Result<(), ()> {
        PAINT.set(Paint {
            section: PAGE,
            ..PAINT.get()
        });
        let text = WS_VISIBLE | SS_NOPREFIX;
        let button = WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32;
        self.child(
            PAGE,
            TITLE,
            w!("STATIC"),
            "Kirizen",
            text,
            [24, 17, 210, 35],
        )?;
        self.child(
            PAGE,
            HELP,
            w!("STATIC"),
            concat!("v", env!("CARGO_PKG_VERSION")),
            text | SS_RIGHT,
            [352, 25, 128, 24],
        )?;
        for (i, &(message, _, _)) in ACTIONS.iter().enumerate() {
            let i = i as i32;
            self.child(
                PAGE,
                REGION + i,
                w!("BUTTON"),
                tr(message),
                button,
                [24 + i % 2 * 234, 64 + i / 2 * 54, 222, 44],
            )?;
        }
        self.child(PAGE, STATE, w!("STATIC"), "", text, [24, 294, 264, 26])?;
        self.child(PAGE, TOGGLE, w!("BUTTON"), "", button, [294, 286, 186, 40])?;
        self.child(PAGE, SHORTCUT, w!("STATIC"), "", text, [24, 334, 456, 24])?;
        self.child(PAGE, SIGN_IN, w!("STATIC"), "", text, [24, 362, 456, 24])?;
        self.child(
            PAGE,
            REGISTRATION,
            w!("STATIC"),
            "",
            text,
            [24, 389, 456, 50],
        )?;
        self.layout()?;
        self.colors(self.current.theme, self.current.accent);
        self.refresh_home(status);
        // SAFETY: window-scoped timer, no callback. DestroyWindow removes it.
        if unsafe { SetTimer(self.hwnd, 2, 1200, None) } == 0 {
            return Err(());
        }
        Ok(())
    }

    pub(super) fn refresh_home(&mut self, status: &mut Status) {
        let previous = status.running;
        let peer = integration::listener_status();
        status.running = peer.as_ref().ok().map(Option::is_some);
        let known = match config::load() {
            Ok(next) => {
                if next.hotkey != self.current.hotkey
                    || next.print_screen != self.current.print_screen
                    || next.snipping_hook != self.current.snipping_hook
                    || previous != status.running
                {
                    status.failure = None;
                }
                if next.language != self.current.language {
                    set_language(next.language);
                    status.failure = None;
                    for (i, &(message, _, _)) in ACTIONS.iter().enumerate() {
                        // SAFETY: the live child copies the supplied text before returning.
                        unsafe {
                            SetDlgItemTextW(
                                self.hwnd,
                                REGION + i as i32,
                                wide(tr(message)).as_ptr(),
                            );
                        }
                    }
                }
                if next.theme != self.current.theme || next.accent != self.current.accent {
                    self.colors(next.theme, next.accent);
                }
                self.current = next;
                true
            }
            Err(_) => false,
        };
        let (state, toggle) = match status.running {
            Some(true) => (
                tr(("Listener · Running", "Фоновый режим включён")),
                tr(("Stop listener", "Остановить")),
            ),
            Some(false) => (
                tr(("Listener · Stopped", "Фоновый режим выключен")),
                tr(("Start listener", "Запустить")),
            ),
            None => (
                tr(("Listener · Unknown", "Состояние неизвестно")),
                tr(("Unavailable", "Недоступно")),
            ),
        };
        let sign_in = match integration::startup() {
            integration::Startup::Owned => tr(("On", "Вкл.")),
            integration::Startup::Off => tr(("Off", "Выкл.")),
            integration::Startup::Foreign => tr(("Other entry", "Другая запись")),
            integration::Startup::Unavailable => tr(("Unavailable", "Недоступно")),
        };
        let key = if known {
            self.current.hotkey.to_string().replace('+', " + ")
        } else {
            "—".to_owned()
        };
        let detail = match peer {
            Err(reason) => reason.into(),
            Ok(_) if !known => tr(key::CANNOT_READ_SETTINGS_OPEN_KIRIZEN).into(),
            Ok(active) => registration(active, self.current.hotkey, status.failure),
        };
        let labels = [
            toggle.to_owned(),
            state.to_owned(),
            format!("{}   {key}", tr(key::CAPTURE_SHORTCUT)),
            detail,
            format!(
                "{}: {sign_in}",
                tr(("Start at sign-in", "Запуск при входе"))
            ),
        ];
        // SAFETY: our own children copy each string synchronously. Leave
        // unchanged text alone to avoid repaint and accessibility events.
        unsafe {
            for (i, label) in labels.iter().enumerate() {
                if *label != status.labels[i] {
                    SetDlgItemTextW(self.hwnd, TOGGLE + i as i32, wide(label).as_ptr());
                }
            }
            let button = GetDlgItem(self.hwnd, TOGGLE);
            let enabled = status.running.is_some() && (known || status.running == Some(true));
            if (IsWindowEnabled(button) != 0) != enabled {
                EnableWindow(button, enabled.into());
            }
        }
        status.labels = labels;
    }

    pub(super) fn home_command(&mut self, wp: usize, status: &mut Status) -> bool {
        if wp == IDCANCEL as usize {
            return false;
        }
        if wp == TOGGLE as usize {
            if let Some(running) = status.running {
                status.failure = integration::set_running(!running).err();
                if running && let Some(message) = status.failure.take() {
                    error(message);
                }
                self.refresh_home(status);
            }
            return true;
        }
        let Some((_, _, launch)) = ACTIONS.get(wp.wrapping_sub(REGION as usize)) else {
            return true;
        };
        // SAFETY: withdraw only our own launcher before any child can freeze
        // the desktop. On launch failure restore it for a retry.
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
            DwmFlush();
        }
        if launch().is_ok() {
            return false;
        }
        // SAFETY: the thread still owns the hidden, live window.
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
        }
        error(tr((
            "Could not open this tool. Keep all four Kirizen programs together.",
            "Не удалось открыть инструмент. Храните все четыре программы Kirizen вместе.",
        )));
        true
    }
}

#[test]
fn live_registration_wins_over_preferences_and_old_errors() {
    let key = Settings::default().hotkey;
    let other = Hotkey { key: 0x76, ..key };
    assert_eq!(registration(None, key, Some("conflict")), "conflict");
    assert!(registration(Some(other), key, None).contains(&other.to_string()));
    assert_eq!(
        registration(Some(key), key, Some("conflict")),
        registration(Some(key), key, None)
    );
    assert_ne!(
        registration(None, key, None),
        registration(Some(key), key, None)
    );
    assert_eq!(REGION + ACTIONS.len() as i32, TOGGLE);
}
