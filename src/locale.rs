//! Embedded English and Russian catalog for every Windows entry point.

use windows_sys::{
    Win32::{
        Globalization::GetUserDefaultUILanguage,
        UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    },
    core::w,
};

use crate::config::Language;
use std::sync::atomic::{AtomicBool, Ordering};
static RUSSIAN: AtomicBool = AtomicBool::new(false);

pub fn set_language(language: Language) {
    // SAFETY: no arguments or native resources. Other locales fall back to English.
    let russian = match language {
        Language::System => unsafe { GetUserDefaultUILanguage() & 0x03ff == 0x19 },
        Language::English => false,
        Language::Russian => true,
    };
    RUSSIAN.store(russian, Ordering::Relaxed);
}

pub type Message = (&'static str, &'static str);
#[inline]
pub fn tr((en, ru): Message) -> &'static str {
    if RUSSIAN.load(Ordering::Relaxed) && !ru.is_empty() {
        ru
    } else {
        en
    }
}

pub fn error(message: &str) {
    crate::notice::show(message, MB_ICONERROR);
}

/// Avoid retaining the UI stack after a transient listener error.
pub fn listener_error(message: &str) {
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

// Constants allow the linker to omit messages unrelated to each executable.
macro_rules! catalog {
    ($($name:ident => ($en:literal, $ru:literal)),+ $(,)?) => {
        pub mod key {
            $(pub const $name:super::Message=($en,$ru);)+
        }
        #[test]
        fn translations_are_complete() {
            for (en,ru) in [$(key::$name,)+] {
                assert!(!en.trim().is_empty() && ru.chars().any(|c| ('А'..='я').contains(&c)));
                assert!(!en.contains('\0') && !ru.contains('\0'));
            }
        }
    }
}

catalog! {
    EDIT_LABEL => ("Edit","Правка"),
    NO_PREVIOUS => ("No previous area on these displays","Нет прошлой области для этих экранов"),
    NO_WINDOW => ("No window area here","Здесь нет окна"),
    DELAY => ("Delay in seconds","Задержка в секундах"),
    NO_DELAY => ("None","Без задержки"),
    WAIT => ("Capture in","До снимка"),
    OPEN_PNG => ("Open PNG","Открыть PNG"),
    BAD_PNG => ("Cannot open this file. Choose a valid, local PNG within the editor limits.","Не удалось открыть файл. Выберите локальный PNG допустимого размера."),
    EDIT_FAILED => ("Could not open the editor. Try a smaller image.","Не удалось открыть редактор. Попробуйте изображение поменьше."),
    CANNOT_START_A_CAPTURE_SESSION => ("Cannot start a capture session. Check whether Kirizen is already running.","Не удалось начать захват. Проверьте, не запущен ли уже Kirizen."),
    CANNOT_READ_PHYSICAL_DISPLAY_COORDINATES => ("Cannot determine screen coordinates. Check your display settings.","Не удалось определить координаты экрана. Проверьте параметры дисплеев."),
    CANNOT_READ_SETTINGS_OPEN_KIRIZEN => ("Cannot read settings. Run kirizen-settings.exe to check them.","Не удалось прочитать настройки. Для проверки запустите kirizen-settings.exe."),
    COULD_NOT_CROP_THE_IMAGE => ("Could not crop the image. Try a smaller selection.","Не удалось вырезать область. Выберите область поменьше."),
    COULD_NOT_COMPLETE_THE_SELECTION => ("Could not complete the selection. Try capturing again.","Не удалось завершить выделение. Повторите захват."),
    UNSUPPORTED_DISPLAY_CONFIGURATION_KIRIZEN_NEEDS => ("Unsupported display configuration. Kirizen needs a contiguous SDR desktop.","Конфигурация экранов не поддерживается. Нужен единый рабочий стол SDR без разрывов."),
    THE_DISPLAY_CONFIGURATION_CHANGED_START => ("The display configuration changed. Start a new capture.","Конфигурация экранов изменилась. Повторите захват."),
    WINDOWS_DENIED_SCREEN_CAPTURE_RETURN => ("Windows denied screen capture. Return to your ordinary desktop.","Windows запретила захват экрана. Вернитесь на обычный рабочий стол."),
    CAPTURE_FAILED_CHECK_YOUR_DISPLAYS => ("Capture failed. Check your display settings and try again.","Не удалось сделать снимок. Проверьте параметры экранов и повторите попытку."),
    COULD_NOT_OPEN_THE_ACTION => ("Could not open the action menu.","Не удалось открыть меню действий."),
    COPY => ("&Copy","&Копировать"),
    SAVE_PNG => ("&Save PNG","&Сохранить PNG"),
    COPY_AN_D_SAVE => ("Copy and sa&ve","Копировать и со&хранить"),
    C_ANCEL => ("C&ancel","&Отмена"),
    PNG_SAVED => ("Image saved.","Изображение сохранено."),
    IMAGE_COPIED => ("Image copied.","Изображение скопировано."),
    WINDOWS_RECEIVED_THE_IMAGE_BUT => ("Windows received the image, but an error occurred afterward. Try pasting it.","Снимок передан в буфер обмена, но при завершении операции возникла ошибка. Попробуйте вставить снимок."),
    THE_CLIPBOARD_IS_BUSY => ("The clipboard is busy.","Буфер обмена занят."),
    COPY_FAILED_AFTER_CLEARING_THE => ("The clipboard was cleared, but the image could not be copied.","Буфер обмена очищен, но скопировать снимок не удалось."),
    COULD_NOT_COPY_THE_IMAGE => ("Could not copy the image.","Не удалось скопировать снимок."),
    SAVE_AS_PNG_INSTEAD => ("Save as PNG instead?","Сохранить снимок в формате PNG?"),
    COULD_NOT_OPEN_OR_COMPLETE => ("Could not open or complete the Save dialog.","Не удалось выбрать файл для сохранения."),
    FILE_ALREADY_EXISTS_CHOOSE_A => ("File already exists. Choose a new name.","Файл уже существует. Выберите другое имя."),
    CHOOSE_A_NEW_PNG_FILE => ("Choose a new .png filename in a local folder you can write to.","Укажите новое имя файла .png в локальной папке, доступной для записи."),
    SAVE_FAILED_A_TEMPORARY_IMAGE => ("Save failed. A temporary image may remain in the selected folder.","Сбой сохранения. В выбранной папке мог остаться временный файл снимка."),
    COULD_NOT_SAVE_PNG_CHOOSE => ("Could not save PNG. Choose another local destination or cancel.","Не удалось сохранить PNG. Выберите другую локальную папку или отмените сохранение."),
    COULD_NOT_SAVE_PNG_CHECK => ("Could not save PNG. Check available memory and disk space.","Не удалось сохранить PNG. Проверьте свободную память и место на диске."),
    COPY_LABEL => ("Copy","Копировать"),
    SAVE => ("Save","Сохранить"),
    COPY_SAVE => ("Copy + save","Копировать + PNG"),
    CHOOSE_ACTION => ("Actions","Действия"),
    COPIED_AND_SAVED_AS_PNG => ("Copied and saved","Скопировано и сохранено"),
    IMAGE_COPIED_LABEL => ("Image copied","Снимок скопирован"),
    PNG_SAVED_LABEL => ("Image saved","Изображение сохранено"),
    KEEP_KIRIZEN_LISTENER_EXE_BESIDE => ("Keep kirizen-listener.exe and kirizen-settings.exe in the same trusted folder.","Поместите kirizen-listener.exe и kirizen-settings.exe в одну доверенную папку."),
    CANNOT_CONTACT_THIS_INSTALLATION_S => ("Cannot reach the hotkey listener. Check for another copy of Kirizen.","Нет связи с kirizen-listener.exe. Проверьте, не запущена ли другая копия Kirizen."),
    SHORTCUT_UNAVAILABLE_CHOOSE_A_DIFFERENT => ("Shortcut unavailable. Disable Print Screen or choose a different combination.","Сочетание занято. Отключите Print Screen или выберите другое."),
    SNIPPING_UNAVAILABLE => ("Win+Shift+S is unavailable. Try applying again or disable Win+Shift+S and use your ordinary shortcut. Check for other shortcut utilities.","Win+Shift+S недоступно. Примените настройки ещё раз или отключите Win+Shift+S и используйте обычное сочетание. Проверьте другие программы горячих клавиш."),
    CHECK_THE_SHORTCUT_COLOR_AND => ("Check the shortcut, color and local save folder.","Проверьте сочетание клавиш, цвет и локальную папку."),
    CANNOT_SAVE_REOPEN_SETTINGS_AND => ("Cannot save. Reopen Settings and check write access.","Не удалось сохранить. Откройте настройки заново и проверьте доступ на запись."),
    SOME_CHANGES_MAY_REMAIN_REOPEN => ("Some changes may have taken effect. Reopen Settings to check startup and hotkeys.","Некоторые изменения могли сохраниться. Откройте настройки заново и проверьте автозапуск и горячие клавиши."),
    CANNOT_ACCESS_WINDOWS_STARTUP_CHECK => ("Cannot access Windows startup. Check your account permissions.","Нет доступа к автозапуску Windows. Проверьте права учётной записи."),
    THE_KIRIZEN_STARTUP_ENTRY_CHANGED => ("The Kirizen startup entry changed or belongs to another installation. Check it before trying again.","Запись автозапуска Kirizen изменилась или принадлежит другой установке. Проверьте её перед повторной попыткой."),
    USE_A_SHORTER_ABSOLUTE_PATH => ("Use a shorter full path to kirizen-listener.exe.","Сократите полный путь к kirizen-listener.exe."),
    LISTENING => ("Hotkeys active","Горячие клавиши включены"),
    KIRIZEN_LISTENING => ("Kirizen · Hotkeys active","Kirizen · Горячие клавиши включены"),
    CAPTURE_REGION => ("&Take screenshot","&Сделать снимок"),
    SETTINGS => ("&Settings…","&Настройки…"),
    E_XIT_TCTRL_ALT_F9 => ("E&xit\tCtrl+Alt+F9","Вы&ход\tCtrl+Alt+F9"),
    THE_TRAY_ICON_IS_UNAVAILABLE => ("The tray icon is unavailable. Shortcuts still work. Press Ctrl+Alt+F9 to quit.","Значок недоступен. Сочетания клавиш работают. Для выхода нажмите Ctrl+Alt+F9."),
    COULD_NOT_OPEN_SETTINGS_KEEP => ("Cannot open settings. Keep kirizen-settings.exe and kirizen-listener.exe in the same folder.","Не удалось открыть настройки. Поместите kirizen-settings.exe и kirizen-listener.exe в одну папку."),
    COULD_NOT_START_CAPTURE_PLACE => ("Could not start capture. Place kirizen.exe next to kirizen-listener.exe and try again.","Не удалось запустить захват. Поместите kirizen.exe рядом с kirizen-listener.exe и повторите попытку."),
    CANNOT_READ_KIRIZEN_SETTINGS_OPEN => ("Cannot read Kirizen settings. Open kirizen-settings.exe to review them.","Не удалось прочитать настройки Kirizen. Проверьте их в kirizen-settings.exe."),
    THE_CAPTURE_SHORTCUT_OR_CTRL => ("The capture shortcut or Ctrl+Alt+F9 is in use. Check for another listener or change the shortcut in Settings.","Сочетание для захвата или Ctrl+Alt+F9 уже занято. Проверьте, не запущена ли другая копия Kirizen, или измените сочетание в настройках."),
    CANNOT_START_THE_LISTENER => ("Cannot start the hotkey listener.","Не удалось включить фоновый режим."),
    HOTKEY_HANDLING_STOPPED_RESTART_KIRIZEN => ("Hotkey handling stopped. Restart kirizen-listener.exe.","Обработка горячих клавиш остановлена. Перезапустите kirizen-listener.exe."),
    GENERAL => ("General","Общие"),
    CAPTURE => ("Capture","Захват"),
    HOTKEYS => ("Hotkeys","Горячие клавиши"),
    APPEARANCE => ("Appearance","Оформление"),
    PRIVACY => ("Privacy","Приватность"),
    ABOUT => ("About","О программе"),
    LANGUAGE => ("Language","Язык"),
    SYSTEM => ("System","Системный"),
    KEEP_THE_HOTKEY_LISTENER_RUNNING => ("Keep hotkeys active in the background","Включить горячие клавиши в фоновом режиме"),
    SHOW_A_TRAY_ICON_WHILE => ("Show a tray icon in background mode","Показывать значок в трее в фоновом режиме"),
    START_THE_LISTENER_WHEN_I => ("Start in background mode when I sign in","Включать фоновый режим при входе в Windows"),
    APPLY_STARTS_OR_STOPS_THE => ("Take screenshot uses your saved settings and minimizes this window. Select Apply to change background mode. Sign-in startup is separate.","Кнопка «Сделать снимок» сворачивает окно и использует сохранённые настройки. Чтобы изменить фоновый режим, нажмите «Применить». Автозапуск настраивается отдельно."),
    LISTENER_ACTIVE => ("Background mode on","Фоновый режим включён"),
    LISTENER_STOPPED => ("Background mode off","Фоновый режим выключен"),
    DEFAULT_ACTION => ("Default action","Действие по умолчанию"),
    REMEMBER_CAPTURE_ACTION => ("Remember the last action chosen on the toolbar","Запоминать последнее действие на панели"),
    SAVE_PNG_LABEL => ("Save PNG","Сохранить PNG"),
    COPY_AND_SAVE => ("Copy and save","Копировать и сохранить"),
    ASK_EVERY_TIME => ("Ask every time","Всегда спрашивать"),
    LOCAL_PNG_FOLDER => ("Local PNG folder","Локальная папка для PNG"),
    LEAVE_BLANK_TO_CHOOSE_A => ("Enter a full folder path for automatic saving. Leave blank to choose a file each time.","Для автосохранения укажите полный путь к папке. Оставьте поле пустым, чтобы каждый раз выбирать файл."),
    SHOW_SHORTCUT_HINTS_DURING_SELECTION => ("Show toolbar tips on hover","Показывать подсказки панели при наведении"),
    NOTIFY_AFTER_CAPTURE => ("Show notification after capture","Показывать уведомление после снимка"),
    CAPTURE_SHORTCUT => ("Capture shortcut","Сочетание для захвата"),
    DURING_SELECTION => ("Capture controls","Управление захватом"),
    SELECTION_SHORTCUTS => ("1 Screenshot · 2 Recording · Ctrl+, Settings.\r\nChoose an action before drawing.\r\nCtrl+C to copy, Ctrl+E to edit, Ctrl+S to toggle auto-save for Copy.\r\nRelease the mouse to finish. Esc cancels.\r\n\r\nFor fine adjustment, press Space before drawing. Use the arrows to move, Shift+arrows to resize, then Enter to finish.\r\n\r\nTab moves through the toolbar. Enter or Space activates the focused button.","1 Снимок · 2 Запись · Ctrl+, Настройки.\r\nВыберите действие до выделения.\r\nCtrl+C — копия, Ctrl+E — правка, Ctrl+S — автосохранение копии.\r\nОтпустите кнопку мыши для захвата. Esc — отмена.\r\n\r\nДля точной настройки нажмите пробел до выделения. Стрелки смещают область, Shift со стрелками меняет размер. Enter завершает захват.\r\n\r\nTab перемещает фокус по панели. Enter или пробел нажимает выбранную кнопку."),
    SYSTEM_LABEL => ("System","Системная"),
    THEME => ("Theme","Тема"),
    LIGHT => ("Light","Светлая"),
    DARK => ("Dark","Тёмная"),
    ACCENT_COLOR_RRGGBB => ("Accent color  ·  #RRGGBB","Цвет акцента  ·  #RRGGBB"),
    ANIMATE_SETTINGS_NAVIGATION => ("Animate settings navigation","Анимация переходов в настройках"),
    PLAY_A_SYSTEM_SOUND_AFTER => ("Play a system sound after copying or saving","Звуковой сигнал после копирования или сохранения"),
    ANIMATIONS_RESPECT_REDUCED_MOTION_IN => ("Animations also need to be enabled in Windows. Your next capture will use the new appearance.","Анимация работает, если она включена и в Windows. Новое оформление появится при следующем захвате."),
    YOUR_IMAGES_STAY_LOCAL => ("Local processing","Локальная обработка"),
    KIRIZEN_FREEZES_ALL_VISIBLE_DISPLAYS => ("Kirizen freezes all visible displays and processes images on this device. Only the selected area is copied or saved. Local history is optional. No telemetry or automatic uploads.","Kirizen делает снимок всех экранов на этом устройстве. Копируется или сохраняется только выбранная область. История по выбору. Нет телеметрии и автоматической отправки."),
    CLIPBOARD_ACCESS => ("Clipboard access","Доступ к буферу обмена"),
    KIRIZEN_ASKS_WINDOWS_TO_EXCLUDE => ("Kirizen asks Windows to exclude images from clipboard history and device sync. Other apps can still read the clipboard. Avoid saving private images in synced folders.","Kirizen просит Windows не добавлять снимки в журнал буфера обмена и не синхронизировать их. Другие приложения могут читать буфер. Не храните личные снимки в синхронизируемых папках."),
    A_LOCAL_SCREENSHOT_UTILITY_FOR => ("A local screenshot utility for Windows 11. Select a region of the visible SDR desktop to copy or save it as a lossless PNG.","Приложение для снимков экрана в Windows 11. Выделите область рабочего стола в режиме SDR, чтобы скопировать её или сохранить в PNG без потерь."),
    APPLY => ("Apply","Применить"),
    CLOSE => ("Close","Закрыть"),
    CHOOSE_A_VALUE_FOR_EACH => ("Choose a value for each setting.","Выберите значение для каждого параметра."),
    USE_TWO_MODIFIERS_WITH_LETTERS => ("Use at least two modifiers with letters or digits. Alt+F4 and Ctrl+Alt+F9 are reserved.","Для букв и цифр нужны как минимум две клавиши-модификатора. Alt+F4 и Ctrl+Alt+F9 зарезервированы."),
    ENTER_A_FULL_LOCAL_FOLDER => ("Enter a full local folder path or leave the field blank.","Укажите полный путь к локальной папке или оставьте поле пустым."),
    ENTER_SIX_HEXADECIMAL_DIGITS_FOR => ("Enter six hexadecimal digits, for example #14796C.","Введите шесть шестнадцатеричных цифр, например #14796C."),
    ALLOW_WINDOWS_TO_START_THE => ("Start Kirizen in background mode each time you sign in to Windows?","Запускать Kirizen в фоновом режиме при каждом входе в Windows?"),
    REMOVE_THE_KIRIZEN_LISTENER_FROM => ("Remove Kirizen from Windows startup?","Убрать Kirizen из автозапуска Windows?"),
    SAVED => ("Saved","Сохранено"),
    KIRIZEN_SETTINGS => ("Kirizen  ·  Settings","Kirizen  ·  Настройки"),
    SETTINGS_ARE_DAMAGED_KEEP_A => ("Settings are damaged. Keep a backup and restore defaults? This allows images in Win+V and turns off cloud sync and Kirizen history.","Настройки повреждены. Сохранить резервную копию и вернуть исходные настройки? Для снимков будет разрешён журнал Win+V. Облако и история Kirizen будут отключены."),
    CANNOT_READ_SETTINGS_CHECK_THE => ("Cannot read settings. Check the file version and access permissions.","Не удалось прочитать настройки. Проверьте версию файла и права доступа."),
    CANNOT_OPEN_SETTINGS_CHECK_THE => ("Cannot open settings. Check the configuration file and try again.","Не удалось открыть настройки. Проверьте файл настроек и повторите попытку."),
}
