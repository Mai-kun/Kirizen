//! Settings reads the listener's own status and activation count. This
//! window never registers shortcuts or observes keyboard input globally.
use super::*;
use integration::{SnippingDiagnostic, SnippingMethod};

pub(super) const TIMER: usize = 22;
pub(super) const SAVED: i32 = 213;
pub(super) const TEST_TITLE: i32 = 214;
pub(super) const TEST_ICON: i32 = 215;
pub(super) const TEST_DETAIL: i32 = 216;
const SECONDS: u64 = 12;

pub(super) fn consent() -> bool {
    kirizen::notice::confirm(
        tr((
            "If Windows refuses registration, Kirizen receives keyboard events for all keys, including passwords. It checks only for Win+Shift+S and never logs or transmits keystrokes.\n\nInterception can conflict with other apps. Windows may disable it silently. To turn it off, select standard registration and apply.",
            "Если Windows откажет в регистрации, Kirizen получит события всех клавиш, включая ввод паролей. Программа проверяет только Win+Shift+S, не записывает и не передаёт нажатия.\n\nВозможны конфликты с другими программами. Windows может снять перехват без предупреждения. Чтобы отключить его, выберите обычную регистрацию и примените изменения.",
        )),
        "Win+Shift+S",
        tr(("Allow fallback", "Разрешить перехват")),
        tr(("Keep standard method", "Оставить регистрацию")),
    )
}

#[derive(Clone, Copy)]
pub(super) enum Trial {
    Waiting {
        started: Instant,
        pid: u32,
        count: u32,
        remaining: u64,
    },
    Received,
    TimedOut,
    Interrupted,
    Canceled,
}

#[derive(Clone, Copy)]
enum Mark {
    Neutral,
    Info,
    Warning,
    Error,
    Success,
}

struct Status {
    mark: Mark,
    title: String,
    detail: &'static str,
    testable: bool,
}

fn status(mark: Mark, title: &str, detail: &'static str) -> Status {
    Status {
        mark,
        title: title.into(),
        detail,
        testable: false,
    }
}

fn diagnostic(current: SnippingDiagnostic) -> Status {
    use Mark::*;
    use SnippingDiagnostic::*;
    use SnippingMethod::*;
    match current {
        Stopped => status(
            Neutral,
            tr(("Listener stopped", "Фоновый режим выключен")),
            tr((
                "To use shortcuts, enable background mode in General and apply your changes.",
                "Чтобы использовать сочетания, включите фоновый режим в разделе «Общие» и примените изменения.",
            )),
        ),
        Local(Disabled) => status(
            Neutral,
            tr((
                "Win+Shift+S is off in Kirizen",
                "Win+Shift+S выключено в Kirizen",
            )),
            tr((
                "Kirizen leaves Win+Shift+S to Windows. Your regular shortcut works independently.",
                "Kirizen оставляет Win+Shift+S в ведении Windows. Основное сочетание работает независимо.",
            )),
        ),
        Local(Registered) => Status {
            testable: true,
            ..status(
                Info,
                tr(("Registered with Windows", "Зарегистрировано в Windows")),
                tr((
                    "Standard registration is active. Windows may still handle the shortcut. Test it to check delivery.",
                    "Обычная регистрация активна. Windows всё ещё может перехватить сочетание. Проверьте его.",
                )),
            )
        },
        Local(Hook) => Status {
            testable: true,
            ..status(
                Warning,
                tr((
                    "Fallback interception installed",
                    "Резервный перехват установлен",
                )),
                tr((
                    "Registration was unavailable. Windows can remove interception silently. Test the shortcut or apply again.",
                    "Регистрация недоступна. Windows может снять перехват без предупреждения. Проверьте сочетание или примените снова.",
                )),
            )
        },
        Local(Conflict) => status(
            Error,
            tr(("Shortcut taken", "Сочетание занято")),
            tr((
                "Another app or Windows registered Win+Shift+S. Resolve the conflict and apply again, or use your regular shortcut.",
                "Windows или другая программа заняла Win+Shift+S. Устраните конфликт и примените снова или используйте основное сочетание.",
            )),
        ),
        Local(Unavailable) => status(
            Warning,
            tr(("Registration unavailable", "Регистрация недоступна")),
            tr((
                "Windows refused registration without reporting a conflict. Use your regular shortcut or try fallback interception.",
                "Windows отказала в регистрации без сообщения о конфликте. Используйте основное сочетание или разрешите перехват.",
            )),
        ),
        Local(Failed) => status(
            Error,
            tr(("Fallback failed", "Ошибка перехвата")),
            tr((
                "Kirizen could not keep interception active. Apply again or use your regular shortcut.",
                "Не удалось включить или сохранить перехват. Примените снова или используйте основное сочетание.",
            )),
        ),
        Other {
            installed,
            version,
            method,
        } => {
            let label = if installed {
                tr(("Installed Kirizen", "Установленная Kirizen"))
            } else {
                tr(("Portable Kirizen", "Переносная Kirizen"))
            };
            let route = tr(match method {
                None => ("running", "работает"),
                Some(Disabled) => ("shortcut off", "выключено"),
                Some(Registered) => ("standard registration", "регистрация"),
                Some(Hook) => ("fallback installed", "перехват установлен"),
                Some(Conflict) => ("shortcut taken", "занято"),
                Some(Unavailable) => ("unavailable", "недоступно"),
                Some(Failed) => ("fallback failed", "ошибка перехвата"),
            });
            let detail = if method.is_none() && version == "0.2.0" {
                tr((
                    "This older listener predates method reporting. Your changes here affect only this copy.",
                    "Старая версия ещё не умеет сообщать способ работы. Изменения здесь относятся только к этой копии.",
                ))
            } else {
                tr((
                    "Another copy runs in the background. Open its settings or stop it with Ctrl+Alt+F9 before enabling this copy.",
                    "Фоновый режим запущен другой копией. Откройте её настройки или нажмите Ctrl+Alt+F9 перед включением этой копии.",
                ))
            };
            status(Warning, &format!("{label} {version} · {route}"), detail)
        }
        Legacy => status(
            Warning,
            tr(("Older listener running", "Работает старая версия Kirizen")),
            tr((
                "This listener cannot report the active method. Stop it with Ctrl+Alt+F9 and restart from this version.",
                "Фоновая программа не сообщает способ работы. Остановите её через Ctrl+Alt+F9 и запустите эту версию.",
            )),
        ),
        Unreachable => status(
            Error,
            tr(("Cannot verify listener", "Нет данных о фоновом режиме")),
            tr((
                "Kirizen could not verify the listener or get a reply. Wait a moment and refresh the status. If this persists, restart Kirizen.",
                "Не удалось проверить фоновую программу или получить ответ. Подождите и обновите статус. Если это не поможет, перезапустите Kirizen.",
            )),
        ),
    }
}

fn testing(trial: Trial) -> Status {
    use Mark::*;
    match trial {
        Trial::Waiting { remaining, .. } => status(
            Info,
            &format!(
                "{} · {remaining} {}",
                tr(("Waiting for Win+Shift+S", "Ожидание Win+Shift+S")),
                tr(("s", "с"))
            ),
            tr((
                "Press Win+Shift+S now. If the capture overlay opens, press Esc to return here and see the result.",
                "Нажмите Win+Shift+S. Если откроется панель захвата, нажмите Esc, чтобы вернуться и увидеть результат.",
            )),
        ),
        Trial::Received => status(
            Success,
            tr((
                "Success! Win+Shift+S received",
                "Готово! Win+Shift+S сработало",
            )),
            tr((
                "This listener received Win+Shift+S during the test. This confirms one activation only.",
                "Эта копия получила Win+Shift+S во время проверки. Подтверждено одно срабатывание.",
            )),
        ),
        Trial::TimedOut => status(
            Warning,
            tr(("No activation observed", "Срабатывание не обнаружено")),
            tr((
                "No activation in 12 seconds. Check for conflicts, apply again or use your regular shortcut.",
                "За 12 секунд сочетание не сработало. Проверьте конфликты, примените снова или используйте основное сочетание.",
            )),
        ),
        Trial::Interrupted => status(
            Error,
            tr(("Test unavailable", "Проверка недоступна")),
            tr((
                "The listener changed or did not respond. Refresh the status before trying again.",
                "Фоновая программа изменилась или не отвечает. Обновите статус перед повторной проверкой.",
            )),
        ),
        Trial::Canceled => status(
            Neutral,
            tr(("Test canceled", "Проверка отменена")),
            tr((
                "Your shortcuts are unchanged. You can start another test at any time.",
                "Сочетания не изменены. Проверку можно запустить снова.",
            )),
        ),
    }
}

fn preference(cfg: &Settings) -> usize {
    if cfg.snipping_hook {
        2
    } else {
        usize::from(cfg.snipping_register_only)
    }
}

impl Form {
    pub(super) fn snipping_controls(&mut self, page: i32, cfg: &Settings) -> Result<(), ()> {
        self.text(
            page,
            0,
            tr((
                "Win+Shift+S preference · experimental",
                "Режим Win+Shift+S · эксперимент",
            )),
            164,
            21,
        )?;
        self.combo(
            page,
            SNIPPING,
            &[
                tr((
                    "Do not replace Windows Snipping Tool",
                    "Не заменять «Ножницы» Windows",
                )),
                tr((
                    "Use standard hotkey registration",
                    "Использовать обычную регистрацию сочетания",
                )),
                tr((
                    "Allow fallback interception if registration is unavailable",
                    "Разрешить перехват, если регистрация недоступна",
                )),
            ],
            preference(cfg),
            236,
            186,
        )?;
        self.text(page, SNIPPING_HELP, "", 227, 40)?;
        let buttons = if page == BINDINGS {
            self.text(page, SAVED, "", 267, 22)?;
            for (icon, title, detail, y) in [
                (SNIPPING_ICON, SNIPPING_TITLE, SNIPPING_STATE, 301),
                (TEST_ICON, TEST_TITLE, TEST_DETAIL, 415),
            ] {
                self.child(page, icon, w!("STATIC"), "", 13, [248, y, 24, 24])?;
                self.child(page, title, w!("STATIC"), "", 0, [278, y, 420, 24])?;
                self.child(page, detail, w!("STATIC"), "", 0, [248, y + 29, 450, 57])?;
            }
            521
        } else {
            self.child(
                page,
                SNIPPING_ICON,
                w!("STATIC"),
                "",
                13,
                [236, 268, 24, 24],
            )?;
            self.child(
                page,
                SNIPPING_TITLE,
                w!("STATIC"),
                "",
                0,
                [260, 268, 450, 24],
            )?;
            self.text(page, SNIPPING_STATE, "", 294, 58)?;
            354
        };
        self.snipping_help();
        for (id, x, width, text) in [
            (TEST_SHORTCUT, 236, 164, tr(("Test shortcut", "Проверить"))),
            (
                REFRESH_SHORTCUT,
                408,
                155,
                tr(("Refresh status", "Обновить статус")),
            ),
            (OPTIONS, 571, 139, tr(("Details…", "Подробнее…"))),
        ] {
            self.child(
                page,
                id,
                w!("BUTTON"),
                text,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                [x, buttons, width, 36],
            )?;
        }
        Ok(())
    }

    pub(super) fn choose_snipping(&self, index: usize) {
        // SAFETY: this is our own native combo with three fixed choices.
        unsafe { SendDlgItemMessageW(self.hwnd, SNIPPING, CB_SETCURSEL, index, 0) };
        self.snipping_help();
    }

    pub(super) fn snipping_help(&self) {
        let text = tr(match self.selected(SNIPPING) {
            1 => (
                "Ask Windows for the shortcut. If Windows refuses, Kirizen leaves it alone.",
                "Запросить сочетание у Windows. Если Windows откажет, Kirizen не будет его перехватывать.",
            ),
            2 => (
                "Try registration first. If it fails, allow Kirizen to intercept the shortcut while running in the background.",
                "Сначала запросить регистрацию. При отказе разрешить Kirizen перехватывать сочетание в фоновом режиме.",
            ),
            _ => (
                "Leave Win+Shift+S to Windows. Your regular Kirizen shortcut works independently.",
                "Оставить Win+Shift+S в ведении Windows. Основное сочетание Kirizen работает независимо.",
            ),
        });
        // SAFETY: the static control copies this label synchronously.
        unsafe { SetDlgItemTextW(self.hwnd, SNIPPING_HELP, wide(text).as_ptr()) };
        if self.controls.iter().any(|c| c.id == SAVED) {
            let saved = preference(&self.current);
            let mut label = tr(match saved {
                1 => (
                    "Saved · Standard registration",
                    "Сохранено · Обычная регистрация",
                ),
                2 => ("Saved · Fallback allowed", "Сохранено · Перехват разрешён"),
                _ => ("Saved · Off", "Сохранено · Выключено"),
            })
            .to_owned();
            if self.selected(SNIPPING) != saved {
                label.push_str(tr((" · Unsaved changes", " · Есть изменения")));
            }
            // SAFETY: this live static copies the label before returning.
            unsafe { SetDlgItemTextW(self.hwnd, SAVED, wide(&label).as_ptr()) };
        }
    }

    fn shortcut_status(&self, test: bool, view: &Status) {
        let (icon, title, detail) = if test {
            (TEST_ICON, TEST_TITLE, TEST_DETAIL)
        } else {
            (SNIPPING_ICON, SNIPPING_TITLE, SNIPPING_STATE)
        };
        // SAFETY: the three native static controls are owned by this form.
        // GWLP_USERDATA holds only a scalar paint marker. Repaint the padding
        // on the parent as well as each child when the marker changes.
        unsafe {
            let mut changed = false;
            for id in [icon, title, detail] {
                let control = GetDlgItem(self.hwnd, id);
                let mark = view.mark as isize;
                changed |= SetWindowLongPtrW(control, GWLP_USERDATA, mark) != mark;
            }
            if changed {
                InvalidateRect(self.hwnd, null(), 1);
                InvalidateRect(GetDlgItem(self.hwnd, icon), null(), 1);
            }
            SetDlgItemTextW(self.hwnd, title, wide(&view.title).as_ptr());
            SetDlgItemTextW(self.hwnd, detail, wide(view.detail).as_ptr());
        }
    }

    pub(super) fn refresh_snipping(&self, section: i32) {
        if !self
            .controls
            .iter()
            .any(|c| c.section == section && c.id == SNIPPING_STATE)
        {
            return;
        }
        self.snipping_help();
        let current = integration::snipping_diagnostic();
        let other = matches!(current, SnippingDiagnostic::Other { .. });
        let stopped = matches!(current, SnippingDiagnostic::Stopped);
        let mut view = diagnostic(current);
        if stopped && preference(&self.current) != 0 {
            view.detail = tr((
                "Your choice is saved for the next start. Enable background mode in General and apply to use it now.",
                "Выбор сохранён до следующего запуска. Чтобы включить сейчас, разрешите фоновый режим в разделе «Общие».",
            ));
        }
        if section == BINDINGS {
            self.shortcut_status(false, &view);
            let test = match self.shortcut_test {
                Some(trial) => testing(trial),
                None if view.testable => status(
                    Mark::Neutral,
                    tr(("Ready to test", "Можно проверить")),
                    tr((
                        "Hide private content first. The test checks the active method for 12 seconds and may open the capture overlay.",
                        "Скройте личные данные. Проверка текущего способа длится 12 секунд. Может открыться панель захвата.",
                    )),
                ),
                None if other => status(
                    Mark::Neutral,
                    tr(("Test unavailable", "Проверка недоступна")),
                    tr((
                        "To test this copy, stop the other listener with Ctrl+Alt+F9. Enable background mode here in General and apply.",
                        "Остановите другую копию через Ctrl+Alt+F9. Здесь включите фоновый режим в разделе «Общие» и примените.",
                    )),
                ),
                None => status(
                    Mark::Neutral,
                    tr(("Test unavailable", "Проверка недоступна")),
                    tr((
                        "This copy needs an active Win+Shift+S registration or fallback. Check the status above, then refresh it.",
                        "Для проверки этой копии нужна регистрация Win+Shift+S или перехват. Проверьте и обновите статус выше.",
                    )),
                ),
            };
            self.shortcut_status(true, &test);
        } else if let Some(trial) = self.shortcut_test {
            self.shortcut_status(false, &testing(trial));
        } else {
            self.shortcut_status(false, &view);
        }
        let waiting = matches!(self.shortcut_test, Some(Trial::Waiting { .. }));
        let label = if waiting {
            tr(("Cancel test", "Отменить тест"))
        } else {
            tr(("Test shortcut", "Проверить"))
        };
        // SAFETY: both native buttons belong to this page. Cancel stays
        // available even if the listener goes away while waiting.
        unsafe {
            SetDlgItemTextW(self.hwnd, TEST_SHORTCUT, wide(label).as_ptr());
            EnableWindow(GetDlgItem(self.hwnd, REFRESH_SHORTCUT), (!waiting) as i32);
            EnableWindow(
                GetDlgItem(self.hwnd, TEST_SHORTCUT),
                (view.testable || waiting) as i32,
            );
        }
    }

    pub(super) fn stop_shortcut_test(&mut self) {
        if matches!(self.shortcut_test.take(), Some(Trial::Waiting { .. })) {
            // SAFETY: this window owns the temporary message-only timer.
            unsafe { KillTimer(self.hwnd, TIMER) };
        }
    }

    pub(super) fn toggle_shortcut_test(&mut self) {
        let trial = if matches!(self.shortcut_test, Some(Trial::Waiting { .. })) {
            self.stop_shortcut_test();
            Trial::Canceled
        } else if let Some((pid, count)) = integration::snipping_activity()
            // SAFETY: WM_TIMER only, no callback or pointers retained.
            && unsafe { SetTimer(self.hwnd, TIMER, 250, None) } != 0
        {
            Trial::Waiting {
                started: Instant::now(),
                pid,
                count,
                remaining: SECONDS,
            }
        } else {
            Trial::Interrupted
        };
        self.shortcut_test = Some(trial);
        self.refresh_snipping(PAINT.get().section);
    }

    pub(super) fn poll_shortcut(&mut self) {
        let Some(Trial::Waiting {
            started,
            pid,
            count,
            remaining,
        }) = self.shortcut_test
        else {
            return;
        };
        let left = SECONDS.saturating_sub(started.elapsed().as_secs());
        let outcome = match integration::snipping_activity() {
            Some((owner, value)) if owner == pid => {
                if value != count {
                    Trial::Received
                } else if left == 0 {
                    Trial::TimedOut
                } else {
                    if left != remaining {
                        let trial = Trial::Waiting {
                            started,
                            pid,
                            count,
                            remaining: left,
                        };
                        self.shortcut_test = Some(trial);
                        let title = if PAINT.get().section == BINDINGS {
                            TEST_TITLE
                        } else {
                            SNIPPING_TITLE
                        };
                        // SAFETY: this active trial owns its page's timer.
                        // Only the heading changes once a second.
                        unsafe {
                            SetDlgItemTextW(self.hwnd, title, wide(&testing(trial).title).as_ptr())
                        };
                    }
                    return;
                }
            }
            _ => Trial::Interrupted,
        };
        self.stop_shortcut_test();
        self.shortcut_test = Some(outcome);
        self.refresh_snipping(PAINT.get().section);
    }
}

fn marker_color(mark: isize, style: Paint) -> u32 {
    if style.surface == style.background {
        return style.text;
    }
    let (light, dark) = if mark == Mark::Success as isize {
        (0x087147, 0x62dea2)
    } else if mark == Mark::Warning as isize {
        (0x905000, 0xffc159)
    } else if mark == Mark::Error as isize {
        (0xb12638, 0xff909c)
    } else if mark == Mark::Info as isize {
        (0x145da1, 0x83bfff)
    } else {
        return style.muted;
    };
    theme::native(if theme::ink(style.background) == 0 {
        light
    } else {
        dark
    })
}

pub(super) fn saved_color(style: Paint) -> u32 {
    marker_color(Mark::Success as isize, style)
}

pub(super) fn band(control: HWND, style: Paint) -> u32 {
    // The high-contrast palette uses the same system color for both.
    if style.surface == style.background {
        return style.background;
    }
    // SAFETY: the parent draws only its own live static children. The
    // returned marker is a scalar, never dereferenced.
    let mark = unsafe { GetWindowLongPtrW(control, GWLP_USERDATA) };
    if mark == Mark::Neutral as isize {
        return style.surface;
    }
    mix(style.surface, marker_color(mark, style), 14)
}

pub(super) fn icon(item: DRAWITEMSTRUCT, style: Paint) {
    let px = |n| scale(n, style.dpi.max(96));
    // SAFETY: the owning window handles WM_DRAWITEM synchronously and
    // lends this DC and child HWND only for the current drawing operation.
    unsafe {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        let band = band(item.hwndItem, style);
        SetDCBrushColor(dc, band);
        FillRect(dc, &item.rcItem, GetStockObject(DC_BRUSH));
        let mark = GetWindowLongPtrW(item.hwndItem, GWLP_USERDATA);
        let ink = marker_color(mark, style);
        let ring = RECT {
            left: px(2),
            top: px(2),
            right: px(22),
            bottom: px(22),
        };
        round(dc, ring, px(10), band, ink, px(2));
        if mark == Mark::Success as isize {
            line(
                dc,
                &[(px(7), px(12)), (px(11), px(16)), (px(17), px(8))],
                ink,
                px(2),
            );
        } else if mark == Mark::Error as isize {
            line(dc, &[(px(8), px(8)), (px(16), px(16))], ink, px(2));
            line(dc, &[(px(8), px(16)), (px(16), px(8))], ink, px(2));
        } else {
            let (top, bottom, dot) = if mark == Mark::Warning as isize {
                (7, 13, 16)
            } else {
                (11, 17, 8)
            };
            line(dc, &[(px(12), px(top)), (px(12), px(bottom))], ink, px(2));
            let dot = RECT {
                left: px(11),
                top: px(dot - 1),
                right: px(13),
                bottom: px(dot + 1),
            };
            round(dc, dot, px(1), ink, ink, 0);
        }
        RestoreDC(dc, saved);
    }
}
