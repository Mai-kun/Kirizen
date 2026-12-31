//! Small, bounded UTF-8 settings file. Reads never create files. Writers
//! serialize a compare-and-replace under a sibling lock in a trusted directory.
//! The file contains preferences only, never commands or startup consent.

use std::{fmt, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Language {
    System,
    English,
    Russian,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Copy,
    Save,
    Both,
    Ask,
    Edit,
    Ocr,
    Scroll,
    Sample,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureMode {
    Region,
    Window,
    Monitor,
    All,
    Lasso,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureFormat {
    Png,
    Jpeg,
    Webp,
}

/// Persist only the user chord. MOD_NOREPEAT is a registration flag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Hotkey {
    pub fn valid(self) -> bool {
        // ALT=1, CONTROL=2, SHIFT=4. Reserve the listener's exit chord and
        // exclude the Windows key, Print Screen and the debugger's F12.
        self.modifiers & !7 == 0
            && self.modifiers & 3 != 0
            && (self.key >= 0x70 || self.modifiers.count_ones() >= 2)
            && !(self.key == 0x73 && self.modifiers == 1)
            && matches!(self.key, 0x30..=0x39 | 0x41..=0x5a | 0x70..=0x7a)
            && !(self.modifiers == 3 && self.key == 0x78)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.valid() {
            return out.write_str("—");
        }
        for (flag, label) in [(2, "Ctrl+"), (1, "Alt+"), (4, "Shift+")] {
            if self.modifiers & flag != 0 {
                out.write_str(label)?;
            }
        }
        if self.key >= 0x70 {
            write!(out, "F{}", self.key - 0x6f)
        } else {
            write!(out, "{}", self.key as u8 as char)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    /// 0xRRGGBB, independent of any native drawing API's channel order.
    pub accent: u32,
    /// Configured default, independent of temporary toolbar choices.
    pub action: Action,
    pub remember_action: bool,
    pub last_action: Option<Action>,
    pub auto_save: bool,
    pub remember_auto_save: bool,
    pub last_auto_save: Option<bool>,
    pub mode: CaptureMode,
    pub format: CaptureFormat,
    pub delay: u8,
    pub onboarded: bool,
    pub print_screen: bool,
    /// Explicit consent for the Win+Shift+S fallback on this installation.
    pub snipping_hook: bool,
    pub snipping_register_only: bool,
    pub early_access: bool,
    /// Round-trip older profiles without treating the old panel as opt-in.
    pub action_panel: bool,
    pub clipboard_history: bool,
    pub clipboard_cloud: bool,
    /// 0 manual, 1 notify, 2 opt in to unattended service when qualified.
    pub updates: u8,
    pub history: bool,
    pub history_limit: u16,
    pub quality: u8,
    pub template: String,
    pub hotkey: Hotkey,
    pub resident: bool,
    pub tray: bool,
    pub hints: bool,
    pub notifications: bool,
    pub animations: bool,
    pub sound: bool,
    pub directory: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            theme: Theme::System,
            accent: 0x14796c,
            action: Action::Copy,
            remember_action: false,
            last_action: None,
            auto_save: false,
            remember_auto_save: false,
            last_auto_save: None,
            mode: CaptureMode::Region,
            format: CaptureFormat::Png,
            delay: 0,
            onboarded: false,
            print_screen: false,
            snipping_hook: false,
            snipping_register_only: false,
            early_access: false,
            action_panel: false,
            clipboard_history: true,
            clipboard_cloud: false,
            updates: u8::from(cfg!(windows)),
            history: false,
            history_limit: 20,
            quality: 90,
            template: crate::naming::DEFAULT.into(),
            hotkey: Hotkey {
                modifiers: 3,
                key: 0x77,
            },
            resident: false,
            tray: false,
            hints: true,
            notifications: true,
            animations: true,
            sound: false,
            directory: None,
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    Invalid,
    UnsupportedVersion,
    Changed,
    Busy,
    Io(io::Error),
}

use ConfigError::{Busy, Changed, Invalid, UnsupportedVersion};

impl From<io::Error> for ConfigError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<io::ErrorKind> for ConfigError {
    fn from(kind: io::ErrorKind) -> Self {
        Self::Io(kind.into())
    }
}

const LIMIT: usize = 32 * 1024;

enum Choice {
    Action(Action),
    AutoSave(bool),
}

impl Settings {
    /// Resolve the initial overlay choice without any extra disk access.
    pub fn capture_action(&self) -> Action {
        let action = if self.remember_action {
            self.last_action.unwrap_or(self.action)
        } else {
            self.action
        };
        match action {
            Action::Edit => Action::Edit,
            _ => Action::Copy,
        }
    }

    pub fn capture_auto_save(&self) -> bool {
        if self.remember_auto_save {
            self.last_auto_save.unwrap_or(self.auto_save)
        } else {
            self.auto_save
        }
    }

    /// A deliberate toolbar choice, before drawing. Never persist one-off tools.
    /// The caller can still complete this capture if storage is unavailable.
    #[cfg(windows)]
    pub fn remember_capture_action(&self, action: Action) -> io::Result<()> {
        if !self.remember_action || !matches!(action, Action::Copy | Action::Edit) {
            return Ok(());
        }
        self.remember(Choice::Action(action))
    }

    #[cfg(windows)]
    pub fn remember_capture_auto_save(&self, enabled: bool) -> io::Result<()> {
        if !self.remember_auto_save {
            return Ok(());
        }
        self.remember(Choice::AutoSave(enabled))
    }

    #[cfg(windows)]
    fn remember(&self, choice: Choice) -> io::Result<()> {
        storage::path()
            .and_then(|path| storage::remember(&path, self, choice))
            .map_err(|error| match error {
                ConfigError::Io(e) => e,
                Busy => io::ErrorKind::WouldBlock.into(),
                Changed => io::ErrorKind::Interrupted.into(),
                Invalid | UnsupportedVersion => io::ErrorKind::InvalidData.into(),
            })
    }

    fn validate(&self) -> Result<(), ConfigError> {
        if self.updates > 2
            || (self.snipping_hook && self.snipping_register_only)
            || !matches!(self.action, Action::Copy | Action::Edit)
            || self.last_action.is_some_and(|action| {
                !self.remember_action || !matches!(action, Action::Copy | Action::Edit)
            })
            || self.last_auto_save.is_some() && !self.remember_auto_save
            || !(1..=200).contains(&self.history_limit)
            || !(1..=100).contains(&self.quality)
            || !crate::naming::valid(&self.template)
        {
            return Err(Invalid);
        }
        if !matches!(self.delay, 0 | 3 | 5 | 10) || !self.hotkey.valid() || self.accent > 0xffffff {
            return Err(Invalid);
        }
        if let Some(path) = &self.directory {
            // Validate syntax without touching removable or mapped drives.
            // The PNG exporter enforces locality and pins directories at use.
            let s = path.to_str().ok_or(Invalid)?;
            let b = s.as_bytes();
            if !(3..=LIMIT).contains(&b.len())
                || !b[0].is_ascii_alphabetic()
                || b[1] != b':'
                || !matches!(b[2], b'\\' | b'/')
                || s[3..].contains([':', '*', '?', '"', '<', '>', '|'])
                || s.chars().any(char::is_control)
                || s[3..].split(['\\', '/']).any(|p| p.ends_with([' ', '.']))
            {
                return Err(Invalid);
            }
        }
        Ok(())
    }

    fn encode(&self) -> Result<String, ConfigError> {
        self.validate()?;
        let directory = self
            .directory
            .as_deref()
            .and_then(|d| d.to_str())
            .unwrap_or("");
        let mut text = format!(
            "version=1\nlanguage={:?}\ntheme={:?}\naccent={:06x}\naction={:?}\n\
             modifiers={}\nkey={}\nresident={}\ntray={}\nhints={}\nnotifications={}\n\
             animations={}\nsound={}\ndirectory=",
            self.language,
            self.theme,
            self.accent,
            self.action,
            self.hotkey.modifiers,
            self.hotkey.key,
            self.resident,
            self.tray,
            self.hints,
            self.notifications,
            self.animations,
            self.sound,
        );
        text.make_ascii_lowercase();
        text.push_str(directory);
        text.push_str(&format!(
            "\nhistory={}\nhistory_limit={}\nquality={}\ntemplate={}",
            self.history, self.history_limit, self.quality, self.template
        ));
        text.push_str(&format!(
            "\nonboarded={}\nprint_screen={}\nclipboard_history={}\nclipboard_cloud={}\nupdates={}",
            self.onboarded,
            self.print_screen,
            self.clipboard_history,
            self.clipboard_cloud,
            self.updates
        ));
        // Keep profiles readable by older versions unless explicitly opted in.
        if !self.early_access {
            text.push_str("\nupdate_channel=stable");
        }
        if self.snipping_register_only {
            text.push_str("\nsnipping_register_only=true");
        }
        if self.snipping_hook {
            text.push_str("\nsnipping_hook=true");
        }
        if self.action_panel {
            text.push_str("\naction_panel=true");
        }
        if self.remember_action {
            text.push_str("\nremember_action=true");
            if let Some(action) = self.last_action {
                text.push_str(&format!("\nlast_action={action:?}").to_ascii_lowercase());
            }
        }
        if self.auto_save {
            text.push_str("\nauto_save=true");
        }
        if self.remember_auto_save {
            text.push_str("\nremember_auto_save=true");
            if let Some(enabled) = self.last_auto_save {
                text.push_str(&format!("\nlast_auto_save={enabled}"));
            }
        }
        if self.mode != CaptureMode::Region {
            text.push_str(&format!("\nmode={:?}", self.mode).to_ascii_lowercase());
        }
        if self.format != CaptureFormat::Png {
            text.push_str(&format!("\nformat={:?}", self.format).to_ascii_lowercase());
        }
        if self.delay != 0 {
            text.push_str(&format!("\ndelay={}", self.delay));
        }
        text.push('\n');
        if text.len() > LIMIT {
            return Err(Invalid);
        }
        Ok(text)
    }

    fn parse(bytes: &[u8]) -> Result<Self, ConfigError> {
        if bytes.len() > LIMIT {
            return Err(Invalid);
        }
        let mut lines = std::str::from_utf8(bytes).map_err(|_| Invalid)?.lines();
        let version = match lines.next().and_then(|line| line.strip_prefix("version=")) {
            Some("0") => 0,
            Some("1") => 1,
            Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
                return Err(UnsupportedVersion);
            }
            _ => return Err(Invalid),
        };
        let mut fields = std::collections::BTreeMap::new();
        for line in lines {
            let (key, value) = line.split_once('=').ok_or(Invalid)?;
            if fields.len() >= 36 || fields.insert(key, value).is_some() {
                return Err(Invalid);
            }
        }
        let mut take = |key: &str| fields.remove(key).ok_or(Invalid);
        let language = match take("language")? {
            "system" => Language::System,
            "english" => Language::English,
            "russian" => Language::Russian,
            _ => return Err(Invalid),
        };
        let theme = match take("theme")? {
            "system" => Theme::System,
            "light" => Theme::Light,
            "dark" => Theme::Dark,
            _ => return Err(Invalid),
        };
        let hex = take("accent")?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Invalid);
        }
        let accent = u32::from_str_radix(hex, 16).map_err(|_| Invalid)?;
        // v0 is the appearance-only schema. Migrate in memory and persist
        // only on explicit save. No earlier release created a settings file.
        let mut settings = Self {
            language,
            theme,
            accent,
            onboarded: true,
            early_access: true,
            updates: 0, // A missing legacy field never opts an existing user into network access.
            // Legacy files without a clipboard policy previously excluded images.
            clipboard_history: false,
            ..Self::default()
        };
        if version == 1 {
            // Legacy file actions become the independent saving preference.
            // An explicit auto_save below always wins, including false.
            match take("action")? {
                "copy" | "ask" | "ocr" => {}
                "save" | "both" => settings.auto_save = true,
                "edit" => settings.action = Action::Edit,
                _ => return Err(Invalid),
            }
            settings.hotkey.modifiers = take("modifiers")?.parse().map_err(|_| Invalid)?;
            settings.hotkey.key = take("key")?.parse().map_err(|_| Invalid)?;
            settings.resident = take("resident")?.parse().map_err(|_| Invalid)?;
            settings.tray = take("tray")?.parse().map_err(|_| Invalid)?;
            settings.hints = take("hints")?.parse().map_err(|_| Invalid)?;
            settings.notifications = take("notifications")?.parse().map_err(|_| Invalid)?;
            settings.animations = take("animations")?.parse().map_err(|_| Invalid)?;
            settings.sound = take("sound")?.parse().map_err(|_| Invalid)?;
            let directory = take("directory")?;
            settings.directory = (!directory.is_empty()).then(|| PathBuf::from(directory));
        }
        if version == 1
            && let Some(delay) = fields.remove("delay")
        {
            settings.delay = delay.parse().map_err(|_| Invalid)?;
        }
        if version == 1 {
            // Existing profiles skip first run. Never infer consent from history.
            for (name, value) in [
                ("onboarded", &mut settings.onboarded),
                ("print_screen", &mut settings.print_screen),
                ("snipping_hook", &mut settings.snipping_hook),
                (
                    "snipping_register_only",
                    &mut settings.snipping_register_only,
                ),
                ("action_panel", &mut settings.action_panel),
                ("remember_action", &mut settings.remember_action),
                ("remember_auto_save", &mut settings.remember_auto_save),
                ("clipboard_history", &mut settings.clipboard_history),
                ("clipboard_cloud", &mut settings.clipboard_cloud),
            ] {
                if let Some(v) = fields.remove(name) {
                    *value = v.parse().map_err(|_| Invalid)?;
                }
            }
            if let Some(v) = fields.remove("last_action") {
                settings.last_action = Some(match v {
                    "copy" => {
                        // An older remembered Copy overrode Save. Preserve
                        // both the configured default and that privacy choice.
                        if settings.auto_save
                            && settings.remember_action
                            && !fields.contains_key("auto_save")
                            && !settings.remember_auto_save
                        {
                            settings.remember_auto_save = true;
                            settings.last_auto_save = Some(false);
                        }
                        Action::Copy
                    }
                    "save" => {
                        settings.auto_save = true;
                        Action::Copy
                    }
                    "edit" => Action::Edit,
                    _ => return Err(Invalid),
                });
            }
            if let Some(v) = fields.remove("auto_save") {
                settings.auto_save = v.parse().map_err(|_| Invalid)?;
            }
            if let Some(v) = fields.remove("last_auto_save") {
                settings.last_auto_save = Some(v.parse().map_err(|_| Invalid)?);
            }
            if let Some(v) = fields.remove("mode") {
                settings.mode = match v {
                    "region" => CaptureMode::Region,
                    "window" => CaptureMode::Window,
                    "monitor" => CaptureMode::Monitor,
                    "all" => CaptureMode::All,
                    "lasso" => CaptureMode::Lasso,
                    _ => return Err(Invalid),
                };
            }
            if let Some(v) = fields.remove("format") {
                settings.format = match v {
                    "png" => CaptureFormat::Png,
                    "jpeg" => CaptureFormat::Jpeg,
                    "webp" => CaptureFormat::Webp,
                    _ => return Err(Invalid),
                };
            }
            settings.early_access = match fields.remove("update_channel") {
                None | Some("early-access") => true,
                Some("stable") => false,
                _ => return Err(Invalid),
            };
            if let Some(v) = fields.remove("updates") {
                settings.updates = v.parse().map_err(|_| Invalid)?;
            }
            if let Some(v) = fields.remove("history") {
                settings.history = v.parse().map_err(|_| Invalid)?
            }
            if let Some(v) = fields.remove("history_limit") {
                settings.history_limit = v.parse().map_err(|_| Invalid)?
            }
            if let Some(v) = fields.remove("quality") {
                settings.quality = v.parse().map_err(|_| Invalid)?
            }
            if let Some(v) = fields.remove("template") {
                settings.template = v.to_owned()
            }
        }
        if !fields.is_empty() {
            return Err(Invalid);
        }
        settings.validate()?;
        Ok(settings)
    }
}

#[cfg(windows)]
pub use storage::{load, path, recover, save};

#[cfg(windows)]
pub(crate) use storage::save_for_apply;

#[cfg(windows)]
mod storage {
    use super::*;
    use std::{
        env,
        fs::{self, File, OpenOptions},
        io::{Read, Write},
        os::windows::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
        path::Path,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, GetDriveTypeW, MoveFileW,
    };

    /// Trust the installation and local profile directories. Never follow a
    /// reparse point at the marker, Kirizen directory or settings file.
    fn check(path: &Path, directory: bool) -> Result<bool, ConfigError> {
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
            Ok(m)
                if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                    && (if directory { m.is_dir() } else { m.is_file() }) =>
            {
                Ok(true)
            }
            Ok(_) => Err(io::ErrorKind::InvalidInput.into()),
        }
    }

    fn local(path: &Path) -> Result<(), ConfigError> {
        let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let (std::path::Prefix::Disk(drive) | std::path::Prefix::VerbatimDisk(drive)) =
            prefix.kind()
        else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let root = [u16::from(drive), 58, 92, 0];
        // SAFETY: null-terminated drive root, borrowed only during this call.
        if path.is_absolute() && matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) {
            Ok(())
        } else {
            Err(io::ErrorKind::InvalidInput.into())
        }
    }

    pub fn path() -> Result<PathBuf, ConfigError> {
        let exe = env::current_exe()?;
        local(&exe)?;
        if check(&exe.with_file_name("kirizen.portable"), false)? {
            return Ok(exe.with_file_name("settings.ini"));
        }
        let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?);
        local(&root)?;
        Ok(root.join("Kirizen").join("settings.ini"))
    }

    fn read(path: &Path) -> Result<Settings, ConfigError> {
        if !check(path.parent().ok_or(Invalid)?, true)? || !check(path, false)? {
            return Ok(Settings::default());
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let mut bytes = Vec::new();
        file.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        Settings::parse(&bytes)
    }

    fn lock(path: &Path) -> Result<File, ConfigError> {
        let directory = path.parent().ok_or(Invalid)?;
        if !check(directory, true)? {
            fs::create_dir(directory)?;
        }
        // Share mode zero excludes other writers, even across sessions.
        // A crash releases the handle. The zero-length lock can be reused.
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(0)
            .open(path.with_extension("lock"))
            .map_err(|e| {
                if e.raw_os_error() == Some(32) {
                    Busy
                } else {
                    e.into()
                }
            })
    }

    fn unique(path: &Path, suffix: &str) -> PathBuf {
        let stamp = std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_nanos();
        path.with_extension(format!("{suffix}-{}-{stamp}", std::process::id()))
    }

    fn write(path: &Path, previous: &Settings, next: &Settings) -> Result<Settings, ConfigError> {
        let _lock = lock(path)?;
        let current = read(path)?;
        // A toolbar selection can arrive while a Settings draft is open.
        // It must neither invalidate that draft nor get lost on Apply.
        let mut expected = previous.clone();
        expected.last_action = current.last_action;
        expected.last_auto_save = current.last_auto_save;
        if current != expected {
            return Err(Changed);
        }
        let mut merged = next.clone();
        if previous.remember_action && next.remember_action && next.action == previous.action {
            merged.last_action = current.last_action;
        }
        if previous.remember_auto_save
            && next.remember_auto_save
            && next.auto_save == previous.auto_save
        {
            merged.last_auto_save = current.last_auto_save;
        }
        replace(path, &merged)?;
        Ok(current)
    }

    pub(super) fn remember(
        path: &Path,
        original: &Settings,
        choice: Choice,
    ) -> Result<(), ConfigError> {
        let _lock = lock(path)?;
        let mut current = read(path)?;
        // Honor changes made after capture started. Never write a stale
        // snapshot or recreate a profile whose owner disabled remembering.
        match choice {
            Choice::Action(action) => {
                if !current.remember_action || current.action != original.action {
                    return Err(Changed);
                }
                if current.capture_action() == action {
                    return Ok(());
                }
                current.last_action = Some(action);
            }
            Choice::AutoSave(enabled) => {
                if !current.remember_auto_save || current.auto_save != original.auto_save {
                    return Err(Changed);
                }
                if current.capture_auto_save() == enabled {
                    return Ok(());
                }
                current.last_auto_save = Some(enabled);
            }
        }
        replace(path, &current)
    }

    /// The caller holds the sibling lock through the final rename.
    fn replace(path: &Path, next: &Settings) -> Result<(), ConfigError> {
        let text = next.encode()?;
        // Never reuse a possibly incomplete file left by a previous process.
        let stage = unique(path, "tmp");
        let mut file = File::create_new(&stage)?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = written.and_then(|_| fs::rename(&stage, path)) {
            let _ = fs::remove_file(stage);
            return Err(e.into());
        }
        Ok(())
    }

    fn quarantine(path: &Path) -> Result<(), ConfigError> {
        let _lock = lock(path)?;
        match read(path) {
            Err(Invalid) => {}
            Ok(_) => return Err(Changed),
            Err(e) => return Err(e),
        }
        let backup = unique(path, "damaged");
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let (src, dst) = (wide(path), wide(&backup));
        // SAFETY: both UTF-16 paths are OS-derived, NUL terminated and live
        // through the call. MoveFileW refuses to overwrite an existing backup.
        if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    /// Missing file means defaults. A damaged or incompatible file is an error.
    pub fn load() -> Result<Settings, ConfigError> {
        read(&path()?)
    }

    /// Replace the previous preferences only if still current. No automatic
    /// rewrite on read and no guarantee of durability across power loss.
    pub fn save(previous: &Settings, next: &Settings) -> Result<(), ConfigError> {
        save_for_apply(previous, next).map(drop)
    }

    /// Return the snapshot taken under the writer lock so a failed Apply can
    /// restore a toolbar choice made after Settings opened.
    pub(crate) fn save_for_apply(
        previous: &Settings,
        next: &Settings,
    ) -> Result<Settings, ConfigError> {
        write(&path()?, previous, next)
    }

    /// Only after explicit user confirmation. Preserve the damaged file next
    /// to the original and let the next load use defaults.
    pub fn recover() -> Result<(), ConfigError> {
        quarantine(&path()?)
    }

    #[test]
    fn failed_apply_restores_the_choice_made_after_settings_opened() {
        let directory = unique(&env::temp_dir().join("kirizen"), "rollback-test");
        fs::create_dir(&directory).unwrap();
        let file = directory.join("settings.ini");
        let opened = Settings {
            remember_action: true,
            remember_auto_save: true,
            ..Settings::default()
        };
        write(&file, &Settings::default(), &opened).unwrap();
        remember(&file, &opened, Choice::Action(Action::Edit)).unwrap();
        remember(&file, &opened, Choice::AutoSave(true)).unwrap();
        let before = read(&file).unwrap();
        assert_eq!(before.capture_action(), Action::Edit);
        assert!(before.capture_auto_save());

        for (remember_action, action) in [(false, Action::Copy), (true, Action::Edit)] {
            let mut draft = opened.clone();
            draft.hotkey.key = 0x76;
            draft.remember_action = remember_action;
            draft.action = action;
            draft.remember_auto_save = remember_action;
            draft.auto_save = action == Action::Edit;
            let rollback = write(&file, &opened, &draft).unwrap();
            assert_eq!(read(&file).unwrap(), draft);
            assert_eq!(rollback, before);
            // Same compare-and-replace as a failed hotkey registration.
            write(&file, &draft, &rollback).unwrap();
            assert_eq!(read(&file).unwrap(), before);
        }
        fs::remove_file(file.with_extension("lock")).unwrap();
        fs::remove_file(file).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn toolbar_choices_merge_with_a_live_settings_draft() {
        let directory = unique(&env::temp_dir().join("kirizen"), "remember-test");
        fs::create_dir(&directory).unwrap();
        let file = directory.join("settings.ini");
        let defaults = Settings::default();
        let enabled = Settings {
            remember_action: true,
            remember_auto_save: true,
            ..defaults.clone()
        };
        write(&file, &defaults, &enabled).unwrap();
        let guard = lock(&file).unwrap();
        assert!(matches!(
            remember(&file, &enabled, Choice::Action(Action::Edit)),
            Err(Busy)
        ));
        drop(guard);
        assert_eq!(read(&file).unwrap(), enabled);
        for choice in [Action::Edit, Action::Copy, Action::Edit] {
            remember(&file, &enabled, Choice::Action(choice)).unwrap();
            remember(&file, &enabled, Choice::AutoSave(choice == Action::Edit)).unwrap();
            assert_eq!(read(&file).unwrap().capture_action(), choice);
            assert_eq!(
                read(&file).unwrap().capture_auto_save(),
                choice == Action::Edit
            );
        }

        let draft = Settings {
            language: Language::Russian,
            clipboard_history: false,
            ..enabled.clone()
        };
        write(&file, &enabled, &draft).unwrap();
        assert_eq!(read(&file).unwrap().capture_action(), Action::Edit);
        assert!(read(&file).unwrap().capture_auto_save());
        // The still-open overlay can change the action without restoring
        // any of the preferences it loaded at the start of the session.
        remember(&file, &enabled, Choice::Action(Action::Copy)).unwrap();
        assert_eq!(
            read(&file).unwrap(),
            Settings {
                last_action: Some(Action::Copy),
                last_auto_save: Some(true),
                ..draft.clone()
            }
        );
        assert!(matches!(write(&file, &enabled, &defaults), Err(Changed)));
        write(&file, &draft, &defaults).unwrap();
        assert!(matches!(
            remember(&file, &enabled, Choice::Action(Action::Edit)),
            Err(Changed)
        ));
        assert!(matches!(
            remember(&file, &enabled, Choice::AutoSave(true)),
            Err(Changed)
        ));
        assert_eq!(read(&file).unwrap(), defaults);
        write(&file, &defaults, &enabled).unwrap();
        assert_eq!(read(&file).unwrap().capture_action(), Action::Copy);
        let manual = Settings {
            action: Action::Edit,
            ..enabled.clone()
        };
        write(&file, &enabled, &manual).unwrap();
        assert!(matches!(
            remember(&file, &enabled, Choice::Action(Action::Edit)),
            Err(Changed)
        ));
        assert_eq!(read(&file).unwrap(), manual);
        remember(&file, &enabled, Choice::AutoSave(true)).unwrap();
        assert!(read(&file).unwrap().capture_auto_save());
        fs::remove_file(file.with_extension("lock")).unwrap();
        fs::remove_file(file).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn concurrent_save_crash_remnant_and_corruption() {
        let directory = unique(&env::temp_dir().join("kirizen"), "settings-test");
        fs::create_dir(&directory).unwrap();
        let file = directory.join("settings.ini");
        let defaults = read(&file).unwrap();
        assert_eq!(defaults, Settings::default());
        let changed = Settings {
            action: Action::Edit,
            language: Language::Russian,
            ..defaults.clone()
        };
        let guard = lock(&file).unwrap();
        assert!(matches!(write(&file, &defaults, &changed), Err(Busy)));
        drop(guard);
        write(&file, &defaults, &changed).unwrap();
        assert!(matches!(write(&file, &defaults, &defaults), Err(Changed)));
        let stale = file.with_extension("tmp-old");
        fs::write(&stale, b"version=1\n").unwrap();
        assert_eq!(read(&file).unwrap(), changed);
        assert!(matches!(quarantine(&file), Err(Changed)));
        write(&file, &changed, &defaults).unwrap();
        assert_eq!(read(&file).unwrap(), defaults);
        fs::write(&file, b"version=42\n").unwrap();
        assert!(matches!(quarantine(&file), Err(UnsupportedVersion)));
        fs::write(&file, b"version=1\nincomplete").unwrap();
        assert!(matches!(write(&file, &defaults, &changed), Err(Invalid)));
        quarantine(&file).unwrap();
        assert_eq!(read(&file).unwrap(), defaults);
        let backup = fs::read_dir(&directory)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.extension()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("damaged-")
            })
            .unwrap();
        assert_eq!(fs::read(&backup).unwrap(), b"version=1\nincomplete");
        for path in [backup, stale, file.with_extension("lock")] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(directory).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_017_profile_keeps_explicit_privacy_and_shortcuts_after_upgrade() {
        // All 25 fields supported by the 0.1.7 writer, without new defaults.
        let legacy = "version=1\nlanguage=russian\ntheme=dark\naccent=14796c\naction=both\n\
                      modifiers=6\nkey=116\nresident=true\ntray=true\nhints=false\n\
                      notifications=false\nanimations=false\nsound=true\ndirectory=D:\\Снимки\n\
                      history=true\nhistory_limit=17\nquality=86\ntemplate=Sample-{seq}\n\
                      onboarded=true\nprint_screen=true\nclipboard_history=false\n\
                      clipboard_cloud=false\nupdates=1\nsnipping_hook=true\naction_panel=true\ndelay=3\n";
        let mut profile = Settings::parse(legacy.as_bytes()).unwrap();
        assert!(profile.capture_auto_save() && profile.capture_action() == Action::Copy);
        assert!(profile.print_screen && profile.snipping_hook && profile.resident && profile.tray);
        assert!(!profile.notifications && !profile.clipboard_history && !profile.clipboard_cloud);
        assert_eq!((profile.hotkey.modifiers, profile.hotkey.key), (6, 116));
        assert_eq!(
            profile.directory.as_deref(),
            Some(std::path::Path::new(r"D:\Снимки"))
        );
        assert_eq!(profile.template, "Sample-{seq}");
        assert_eq!(
            (profile.quality, profile.history_limit, profile.delay),
            (86, 17, 3)
        );
        profile.remember_action = true;
        profile.last_action = Some(Action::Edit);
        profile.remember_auto_save = true;
        profile.last_auto_save = Some(false);
        profile.mode = CaptureMode::Monitor;
        profile.format = CaptureFormat::Webp;
        let saved = profile.encode().unwrap();
        assert_eq!(Settings::parse(saved.as_bytes()).unwrap(), profile);
        assert!(Settings::parse(format!("{saved}auto_save=false\n").as_bytes()).is_err());
    }

    #[test]
    fn legacy_completions_migrate_independently_of_explicit_file_preferences() {
        let text = Settings::default().encode().unwrap();
        for (old, action, save) in [
            ("save", Action::Copy, true),
            ("both", Action::Copy, true),
            ("copy", Action::Copy, false),
            ("ask", Action::Copy, false),
            ("ocr", Action::Copy, false),
            ("edit", Action::Edit, false),
        ] {
            let source = text.replace("action=copy", &format!("action={old}"));
            let migrated = Settings::parse(source.as_bytes()).unwrap();
            assert_eq!(migrated.capture_action(), action);
            assert_eq!(migrated.capture_auto_save(), save);
            assert!(!migrated.remember_action && !migrated.remember_auto_save);
            assert_eq!(
                Settings::parse(migrated.encode().unwrap().as_bytes()).unwrap(),
                migrated
            );
            let explicit = format!("{source}auto_save={}\n", !save);
            assert_eq!(
                Settings::parse(explicit.as_bytes())
                    .unwrap()
                    .capture_auto_save(),
                !save
            );
        }
        let saved = text.replace("action=copy", "action=save");
        let copy = format!("{saved}remember_action=true\nlast_action=copy\n");
        let prior = Settings::parse(copy.as_bytes()).unwrap();
        assert!(prior.auto_save && !prior.capture_auto_save());
        assert_eq!(
            Settings::parse(prior.encode().unwrap().as_bytes()).unwrap(),
            prior
        );
        let remembered = format!("{text}remember_action=true\nlast_action=save\n");
        let from_save = Settings::parse(remembered.as_bytes()).unwrap();
        assert_eq!(from_save.last_action, Some(Action::Copy));
        assert!(from_save.auto_save && !from_save.remember_auto_save);
        let explicit = format!("{remembered}auto_save=false\n");
        assert!(
            !Settings::parse(explicit.as_bytes())
                .unwrap()
                .capture_auto_save()
        );
    }

    #[test]
    fn old_panel_does_not_opt_in_and_only_completion_actions_can_be_remembered() {
        let fresh = Settings::default();
        assert_eq!(fresh.capture_action(), Action::Copy);
        assert!(!fresh.capture_auto_save());
        assert_eq!(fresh.mode, CaptureMode::Region);
        assert_eq!(fresh.format, CaptureFormat::Png);
        let legacy = Settings {
            action: Action::Edit,
            action_panel: true,
            snipping_hook: true,
            delay: 10,
            ..fresh
        };
        let bytes = legacy.encode().unwrap();
        assert!(!bytes.contains("remember_action") && !bytes.contains("last_action"));
        let parsed = Settings::parse(bytes.as_bytes()).unwrap();
        assert!(!parsed.remember_action && !parsed.remember_auto_save);
        assert_eq!(parsed.capture_action(), Action::Edit);
        for choice in [Action::Copy, Action::Edit] {
            let p = Settings {
                remember_action: true,
                last_action: Some(choice),
                auto_save: true,
                remember_auto_save: true,
                last_auto_save: Some(false),
                mode: CaptureMode::Lasso,
                format: CaptureFormat::Webp,
                ..legacy.clone()
            };
            let restored = Settings::parse(p.encode().unwrap().as_bytes()).unwrap();
            assert_eq!(restored, p);
            assert_eq!(restored.capture_action(), choice);
            assert_eq!(restored.action, Action::Edit);
            assert!(!restored.capture_auto_save());
        }
        let text = Settings::default().encode().unwrap();
        for suffix in [
            "last_action=save",
            "remember_action=false\nlast_action=edit",
            "remember_action=yes",
            "remember_action=true\nremember_action=false",
            "remember_action=true\nlast_action=ocr",
            "remember_action=true\nlast_action=ask",
            "remember_action=true\nlast_action=edit\nlast_action=save",
            "last_auto_save=true",
            "remember_auto_save=false\nlast_auto_save=true",
            "remember_auto_save=true\nlast_auto_save=1",
            "auto_save=1",
            "auto_save=true\nauto_save=false",
            "format=gif",
            "mode=unknown",
        ] {
            assert!(Settings::parse(format!("{text}{suffix}\n").as_bytes()).is_err());
        }
    }

    #[test]
    fn snipping_fallback_requires_an_explicit_profile_choice() {
        let legacy = Settings::default().encode().unwrap();
        assert!(!legacy.contains("snipping_hook"));
        assert!(!legacy.contains("action_panel"));
        assert!(!Settings::parse(legacy.as_bytes()).unwrap().action_panel);
        for bad in ["yes", "1", "true\naction_panel=false"] {
            assert!(Settings::parse(format!("{legacy}action_panel={bad}\n").as_bytes()).is_err());
        }
        assert!(!Settings::parse(legacy.as_bytes()).unwrap().snipping_hook);
        for bad in ["yes", "1", "true\nsnipping_hook=false"] {
            assert!(Settings::parse(format!("{legacy}snipping_hook={bad}\n").as_bytes()).is_err());
        }
        let opted_in = Settings {
            snipping_hook: true,
            action_panel: true,
            print_screen: true,
            delay: 10,
            ..Default::default()
        };
        assert_eq!(
            Settings::parse(opted_in.encode().unwrap().as_bytes()).unwrap(),
            opted_in
        );
    }

    #[test]
    fn privacy_consent_is_independent_and_existing_profiles_skip_setup() {
        let start = Settings::default();
        assert!(
            !start.onboarded && !start.clipboard_cloud && start.clipboard_history && !start.history
        );
        let text = start.encode().unwrap();
        let legacy = text.split("onboarded=").next().unwrap();
        let old = Settings::parse(legacy.as_bytes()).unwrap();
        assert!(
            old.onboarded && old.updates == 0 && !old.clipboard_cloud && !old.clipboard_history
        );
        for updates in 0..3 {
            for mask in 0..8 {
                let profile = Settings {
                    onboarded: true,
                    updates,
                    print_screen: mask == 3,
                    delay: 5,
                    clipboard_history: mask & 1 != 0,
                    clipboard_cloud: mask & 2 != 0,
                    history: mask & 4 != 0,
                    ..Default::default()
                };
                assert_eq!(
                    Settings::parse(profile.encode().unwrap().as_bytes()).unwrap(),
                    profile
                );
            }
        }
        assert_eq!(start.updates, u8::from(cfg!(windows)));
        let invalid = text.replace(&format!("updates={}", start.updates), "updates=3");
        assert!(Settings::parse(invalid.as_bytes()).is_err());
    }
    #[test]
    fn shortcuts_are_not_defaults() {
        for action in [Action::Sample, Action::Scroll] {
            assert!(
                Settings {
                    action,
                    ..Default::default()
                }
                .encode()
                .is_err()
            );
        }
    }
    #[test]
    fn stable_for_new_profiles_and_early_access_for_existing_profiles() {
        let fresh = Settings::default();
        assert!(!fresh.early_access);
        let text = fresh.encode().unwrap();
        let old = text.replace("update_channel=stable\n", "");
        let mut settings = Settings::parse(old.as_bytes()).unwrap();
        assert!(settings.early_access);
        assert_eq!(settings.encode().unwrap(), old);
        assert!(Settings::parse(text.replace("stable", "unknown").as_bytes()).is_err());
        settings.snipping_register_only = true;
        assert_eq!(
            Settings::parse(settings.encode().unwrap().as_bytes()).unwrap(),
            settings
        );
        settings.snipping_hook = true;
        assert!(settings.encode().is_err());
    }

    #[test]
    fn defaults_migration_and_unicode_round_trip() {
        let defaults = Settings::default();
        assert!(!defaults.history);
        let text = defaults.encode().unwrap();
        assert!(defaults.notifications);
        let opted_out = text.replace("notifications=true", "notifications=false");
        let old = Settings::parse(opted_out.as_bytes()).unwrap();
        assert!(!old.notifications);
        assert_eq!(old.encode().unwrap(), opted_out);
        for (original, bad) in [
            ("history_limit=20", "history_limit=0"),
            ("quality=90", "quality=101"),
            ("template=Kirizen", "template=..\\Kirizen"),
            ("history=false", "history=yes"),
        ] {
            assert!(Settings::parse(text.replace(original, bad).as_bytes()).is_err())
        }
        assert_eq!(defaults.hotkey.to_string(), "Ctrl+Alt+F8");
        assert_eq!(
            Settings::parse(defaults.encode().unwrap().as_bytes()).unwrap(),
            defaults
        );
        let mut migrated =
            Settings::parse(b"version=0\r\nlanguage=russian\r\ntheme=dark\r\naccent=f0f0f0\r\n")
                .unwrap();
        assert_eq!(migrated.language, Language::Russian);
        assert_eq!(migrated.action, Action::Copy);
        assert_eq!(migrated.delay, 0);
        migrated.action = Action::Edit;
        migrated.delay = 5;
        let stored = migrated.encode().unwrap();
        assert_eq!(Settings::parse(stored.as_bytes()).unwrap(), migrated);
        assert!(Settings::parse(stored.replace("delay=5", "delay=1").as_bytes()).is_err());
        migrated.directory = Some(PathBuf::from(r"D:\Снимки\Image=1"));
        let text = migrated.encode().unwrap();
        assert!(text.starts_with("version=1\n"));
        assert_eq!(Settings::parse(text.as_bytes()).unwrap(), migrated);
    }

    #[test]
    fn reject_invalid_settings_and_reserved_chords() {
        let text = Settings::default().encode().unwrap();
        for (modifiers, key) in [(2, 67), (2, 83), (1, 0x73)] {
            assert!(!Hotkey { modifiers, key }.valid());
        }
        for (original, bad) in [
            ("resident=false", "resident=maybe"),
            ("key=119", "key=120"),
            ("key=119", "key=123"),
            ("key=119", "key=44"),
            ("modifiers=3", "modifiers=4"),
            ("modifiers=3", "modifiers=9"),
            ("directory=", r"directory=..\Other"),
            ("directory=", r"directory=\\host\share"),
            ("directory=", "directory=C:\\ok\nhints=true"),
            ("language=system", "language=unknown"),
            ("action=copy", ""),
            ("accent=14796c", "accent=ff"),
        ] {
            assert!(matches!(
                Settings::parse(text.replace(original, bad).as_bytes()),
                Err(Invalid)
            ));
        }
        assert!(matches!(Settings::parse(&[0xff]), Err(Invalid)));
        assert!(matches!(Settings::parse(&vec![0; LIMIT + 1]), Err(Invalid)));
    }
}
