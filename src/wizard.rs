//! First run belongs to the Settings executable. Only Finish applies the draft.

use super::*;

pub(super) const WELCOME: i32 = 200;
pub(super) const STYLE_STEP: i32 = 201;
const LAUNCH: i32 = 202;
const KEYS: i32 = 203;
const OUTPUT: i32 = 204;
const PRIVACY_STEP: i32 = 205;
pub(super) const REVIEW: i32 = 206;
const BUTTON: u32 = WS_TABSTOP | BS_OWNERDRAW as u32;

#[derive(Clone)]
pub(super) struct Setup {
    pub(super) draft: Settings,
    startup: Option<bool>,
    tour: bool,
}

pub(super) fn focus(page: i32) -> i32 {
    match page {
        WELCOME => LANGUAGE,
        STYLE_STEP => THEME,
        LAUNCH => RESIDENT,
        KEYS => MODIFIER,
        OUTPUT => ACTION,
        PRIVACY_STEP => CLIP_HISTORY,
        _ => IDOK,
    }
}

fn steps() -> [&'static str; 7] {
    [
        tr(("Welcome", "Начало")),
        tr(key::APPEARANCE),
        tr(("Launch", "Запуск")),
        tr(key::HOTKEYS),
        tr(key::CAPTURE),
        tr(key::PRIVACY),
        tr(("Review", "Итоги")),
    ]
}

fn state(enabled: bool) -> &'static str {
    if enabled {
        tr(("On", "Вкл."))
    } else {
        tr(("Off", "Выкл."))
    }
}

impl Form {
    pub(super) fn open_setup(&mut self) -> Result<(), ()> {
        if !self.controls.is_empty() {
            let mut active = self.current.clone();
            active.resident = self.initial_resident;
            let dirty = self.read().as_ref() != Ok(&active)
                || self.startup.is_some_and(|s| s != self.checked(STARTUP));
            if dirty
                && !ask(
                    self.hwnd,
                    tr((
                        "Discard unsaved changes and start setup with saved preferences?",
                        "Отменить несохранённые изменения и начать настройку с сохранёнными параметрами?",
                    )),
                )
            {
                return Ok(());
            }
        }
        self.initial_resident = integration::running();
        let draft = Settings {
            resident: self.initial_resident,
            onboarded: true,
            ..self.current.clone()
        };
        self.show_setup(
            WELCOME,
            Setup {
                draft,
                startup: self.startup,
                tour: false,
            },
        )
    }

    fn skip_setup(&mut self) -> Result<(), ()> {
        if !self.current.onboarded {
            let next = Settings {
                onboarded: true,
                ..self.current.clone()
            };
            if config::save(&self.current, &next).is_err() {
                error(tr(key::CANNOT_SAVE_REOPEN_SETTINGS_AND));
                return Ok(());
            }
            self.current = next;
        }
        self.setup = None;
        self.rebuild(GENERAL)
    }

    pub(super) fn restore_shortcuts(&mut self) {
        let hotkey = Settings::default().hotkey;
        let Some(modifier) = MODIFIERS.iter().position(|v| v.0 == hotkey.modifiers) else {
            return;
        };
        let Some(key) = keys().position(|k| k == hotkey.key) else {
            return;
        };
        // SAFETY: this page owns both native combo boxes. All selection
        // indices refer to the displayed lists. No listener command yet.
        unsafe {
            SendDlgItemMessageW(self.hwnd, MODIFIER, CB_SETCURSEL, modifier, 0);
            SendDlgItemMessageW(self.hwnd, KEY, CB_SETCURSEL, key, 0);
            SendDlgItemMessageW(self.hwnd, PRINT, BM_SETCHECK, 0, 0);
            SendDlgItemMessageW(self.hwnd, SNIPPING, BM_SETCHECK, 0, 0);
            if let Some(setup) = &mut self.setup {
                setup.draft.resident = false;
            } else {
                SendDlgItemMessageW(self.hwnd, RESIDENT, BM_SETCHECK, 0, 0);
            }
            SetDlgItemTextW(
                self.hwnd,
                STATUS,
                wide(tr(("Reset pending", "Сброс при сохранении"))).as_ptr(),
            );
        }
    }

    fn show_setup(&mut self, page: i32, setup: Setup) -> Result<(), ()> {
        let cfg = &setup.draft;
        set_language(cfg.language);
        let labels = steps();
        let index = (page - WELCOME) as usize;
        let title = labels.get(index).ok_or(())?;
        self.clear_controls(tr(("Kirizen · Setup", "Kirizen · Настройка")));
        self.child(0, BRAND, w!("STATIC"), "Kirizen", 0, [32, 28, 155, 40])?;
        for (i, label) in labels.iter().enumerate() {
            self.child(
                0,
                WELCOME + i as i32,
                w!("BUTTON"),
                label,
                BUTTON,
                [20, 88 + i as i32 * 48, 164, 42],
            )?;
        }
        self.child(
            0,
            BRAND,
            w!("STATIC"),
            &format!("{:02}  /  {:02}", index + 1, labels.len()),
            0,
            [32, 441, 150, 36],
        )?;
        self.text(
            page,
            TITLE,
            match page {
                WELCOME => tr(("Welcome to Kirizen", "Добро пожаловать в Kirizen")),
                LAUNCH => tr(("How should Kirizen start?", "Как запускать Kirizen?")),
                OUTPUT => tr(("After a capture", "После захвата")),
                PRIVACY_STEP => tr(("Clipboard and updates", "Буфер обмена и обновления")),
                REVIEW => tr(("Review your choices", "Проверьте параметры")),
                _ => title,
            },
            27,
            42,
        )?;
        match page {
            WELCOME => {
                self.language(page, cfg)?;
                self.text(page, HELP, tr((
                    "New profiles allow copied images in Win+V. Cloud sync and Kirizen history start off. Skip keeps your current preferences. Reopen setup from General at any time.",
                    "В новом профиле для снимков разрешён журнал Win+V. Облако и история Kirizen выключены. Пропуск сохранит текущие настройки. Вернуться можно в разделе «Общие».",
                )), 168, 80)?;
                self.child(
                    page,
                    TOUR,
                    w!("BUTTON"),
                    if setup.tour {
                        tr(("Hide quick tour", "Скрыть обзор"))
                    } else {
                        tr(("Take a quick tour", "Краткий обзор"))
                    },
                    BUTTON,
                    [236, 256, 218, 38],
                )?;
                if setup.tour {
                    self.text(page, 0, tr((
                        "1   Choose Take screenshot on the General page.\r\n2   Drag a region. M monitor, A all, W window, F freeform.\r\n3   Ctrl+C copies, Ctrl+S saves, Ctrl+E opens the editor.\r\n      O reads text offline. P samples a color. Esc cancels.\r\n4   Choose Screen recorder for video or GIF.",
                        "1   В разделе «Общие» нажмите «Сделать снимок».\r\n2   Выделите область. M — экран, A — все, W — окно.\r\n3   Ctrl+C — копия, Ctrl+S — файл, Ctrl+E — редактор.\r\n      O — текст, P — цвет, F — контур, Esc — отмена.\r\n4   Для видео или GIF выберите «Запись экрана».",
                    )), 309, 116)?;
                }
            }
            STYLE_STEP => self.appearance(page, cfg)?,
            LAUNCH => {
                self.text(page, HELP, tr((
                    "Take screenshots from General at any time. Turn on background mode to use your shortcut when Settings is closed.",
                    "Сделать снимок можно в разделе «Общие». Включите фоновый режим, чтобы горячие клавиши работали и после закрытия настроек.",
                )), 83, 75)?;
                self.modes(page, cfg.resident, cfg.tray, setup.startup)?;
                self.text(page, HELP, tr((
                    "Finish starts or stops background mode now. Windows sign-in is independent and changes only after confirmation. Press Ctrl+Alt+F9 to quit the listener.",
                    "При завершении настройки фоновый режим включится или выключится. Изменение автозапуска требует отдельного подтверждения. Для выхода нажмите Ctrl+Alt+F9.",
                )), 305, 102)?;
            }
            KEYS => {
                self.bindings(page, cfg)?;
                self.child(page, STATUS, w!("STATIC"), "", 0, [523, 364, 192, 52])?;
            }
            OUTPUT => {
                self.action(page, cfg)?;
                self.text(page, HELP, tr((
                    "Enter confirms your selection. Copy replaces the clipboard, even if you later cancel saving. Choose Edit to review before sharing.",
                    "Enter подтверждает выделение. Копирование заменяет буфер обмена даже при последующей отмене сохранения. Для проверки выберите «Правка».",
                )), 168, 80)?;
                self.check(
                    page,
                    HISTORY,
                    tr((
                        "Keep local screenshot history in Kirizen",
                        "Хранить историю снимков в Kirizen на устройстве",
                    )),
                    263,
                    cfg.history,
                )?;
                self.text(page, HELP, tr((
                    "History keeps originals in Kirizen-History-v1 beside settings.ini, even after redaction or a canceled save. Turning it off keeps past images. Manage retention in History and files.",
                    "Оригиналы остаются в Kirizen-History-v1 рядом с settings.ini даже после скрытия данных или отмены сохранения. Отключение не очистит историю. Лимит снимков задаётся в разделе «История и файлы».",
                )), 313, 112)?;
            }
            PRIVACY_STEP => {
                self.clipboard(page, cfg, 79)?;
                self.updates(page, cfg, 272)?;
            }
            REVIEW => self.summary(&setup)?,
            _ => return Err(()),
        }
        self.child(
            0,
            SKIP,
            w!("BUTTON"),
            tr(("Skip setup", "Пропустить")),
            BUTTON,
            [236, 439, 145, 40],
        )?;
        if page != WELCOME {
            self.child(
                0,
                BACK,
                w!("BUTTON"),
                tr(("Back", "Назад")),
                BUTTON,
                [428, 439, 124, 40],
            )?;
        }
        let forward = if page == REVIEW {
            tr(("Finish", "Готово"))
        } else {
            tr(("Continue", "Далее"))
        };
        self.child(0, IDOK, w!("BUTTON"), forward, BUTTON, [566, 439, 144, 40])?;
        self.layout()?;
        self.colors(cfg.theme, cfg.accent);
        self.setup = Some(setup);
        self.navigate(page, false);
        Ok(())
    }

    fn summary(&mut self, setup: &Setup) -> Result<(), ()> {
        let cfg = &setup.draft;
        let language = match cfg.language {
            Language::System => tr(key::SYSTEM),
            Language::English => "English",
            Language::Russian => "Русский",
        };
        let theme = match cfg.theme {
            Theme::System => tr(key::SYSTEM_LABEL),
            Theme::Light => tr(key::LIGHT),
            Theme::Dark => tr(key::DARK),
        };
        let action = action_labels()[ACTIONS.iter().position(|v| *v == cfg.action).ok_or(())?];
        let shortcut = cfg.hotkey.to_string();
        let appearance = format!("{theme}   #{:06X}", cfg.accent);
        let startup = setup
            .startup
            .map(state)
            .unwrap_or(tr(("Unavailable", "Недоступно")));
        let policy = update_labels()
            .get(cfg.updates as usize)
            .copied()
            .ok_or(())?;
        let rows = [
            (tr(key::LANGUAGE), language),
            (tr(key::THEME), appearance.as_str()),
            (tr(("Motion", "Анимация")), state(cfg.animations)),
            (tr(("Sound", "Звук")), state(cfg.sound)),
            (
                tr(("Background mode", "Фоновый режим")),
                state(cfg.resident),
            ),
            (tr(("Tray icon", "Значок в трее")), state(cfg.tray)),
            (tr(("Start at sign-in", "Автозапуск")), startup),
            (tr(("Shortcut", "Сочетание")), shortcut.as_str()),
            ("Print Screen", state(cfg.print_screen)),
            ("Win+Shift+S", state(cfg.snipping_hook)),
            ("Enter", action),
            (tr(("Local history", "История снимков")), state(cfg.history)),
            (
                tr(("Clipboard history", "Журнал буфера")),
                state(cfg.clipboard_history),
            ),
            (
                tr(("Cloud sync", "Синхронизация")),
                state(cfg.clipboard_cloud),
            ),
            (tr(("Updates", "Обновления")), policy),
        ];
        for (index, (name, value)) in rows.into_iter().enumerate() {
            let y = 78 + index as i32 * 23;
            self.child(REVIEW, HELP, w!("STATIC"), name, 0, [236, y, 184, 23])?;
            self.child(REVIEW, 0, w!("STATIC"), value, 0, [430, y, 282, 23])?;
        }
        Ok(())
    }

    fn collect_step(&self, page: i32, setup: &mut Setup) -> Result<(), &'static str> {
        let invalid = tr(key::CHOOSE_A_VALUE_FOR_EACH);
        let cfg = &mut setup.draft;
        match page {
            WELCOME => cfg.language = *LANGUAGES.get(self.selected(LANGUAGE)).ok_or(invalid)?,
            STYLE_STEP => {
                cfg.theme = *THEMES.get(self.selected(THEME)).ok_or(invalid)?;
                cfg.accent = self
                    .accent()
                    .ok_or(tr(key::ENTER_SIX_HEXADECIMAL_DIGITS_FOR))?;
                cfg.animations = self.checked(ANIMATIONS);
                cfg.sound = self.checked(SOUND);
            }
            LAUNCH => {
                cfg.resident = self.checked(RESIDENT);
                cfg.tray = self.checked(TRAY);
                setup.startup = self.startup.map(|_| self.checked(STARTUP));
            }
            KEYS => {
                cfg.hotkey = self.hotkey()?;
                cfg.print_screen = self.checked(PRINT);
                cfg.snipping_hook = self.checked(SNIPPING);
            }
            OUTPUT => {
                cfg.action = *ACTIONS.get(self.selected(ACTION)).ok_or(invalid)?;
                cfg.history = self.checked(HISTORY);
            }
            PRIVACY_STEP => {
                cfg.clipboard_history = self.checked(CLIP_HISTORY);
                cfg.clipboard_cloud = self.checked(CLIP_CLOUD);
                cfg.updates = self.policy()?;
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn setup_command(&mut self, id: i32, event: u32) -> Result<bool, ()> {
        let page = PAINT.get().section;
        if event != 0 {
            // Let the native list finish its keyboard or pointer interaction.
            // Recreate translated controls only after the list has closed.
            if page == WELCOME && id == LANGUAGE && matches!(event, CBN_SELCHANGE | CBN_CLOSEUP) {
                // SAFETY: this page owns the combo. The query takes no pointers.
                let open =
                    unsafe { SendDlgItemMessageW(self.hwnd, LANGUAGE, CB_GETDROPPEDSTATE, 0, 0) };
                let mut next = self.setup.clone().ok_or(())?;
                if open == 0
                    && let Some(&language) = LANGUAGES.get(self.selected(LANGUAGE))
                    && language != next.draft.language
                {
                    next.draft.language = language;
                    self.show_setup(WELCOME, next)?;
                }
            }
            if page == STYLE_STEP
                && (id == THEME && event == CBN_SELCHANGE || id == ACCENT && event == EN_CHANGE)
            {
                self.preview();
            }
            return Ok(true);
        }
        let mut next = self.setup.clone().ok_or(())?;
        let target = match id {
            IDCANCEL => return Ok(false),
            SKIP => {
                self.skip_setup()?;
                return Ok(true);
            }
            BACK if page > WELCOME => page - 1,
            IDOK if page == REVIEW => {
                self.commit(next.draft, next.startup)?;
                return Ok(true);
            }
            IDOK => page + 1,
            TOUR if page == WELCOME => {
                next.tour = !next.tour;
                WELCOME
            }
            RESTORE if page == KEYS => {
                self.restore_shortcuts();
                return Ok(true);
            }
            WELCOME..=REVIEW => id,
            _ => return Ok(true),
        };
        if let Err(message) = self.collect_step(page, &mut next) {
            error(message);
            return Ok(true);
        }
        self.show_setup(target, next)?;
        if id == TOUR {
            // SAFETY: the rebuilt tour button belongs to this GUI thread.
            unsafe {
                SetFocus(GetDlgItem(self.hwnd, TOUR));
            }
        }
        Ok(true)
    }
}
