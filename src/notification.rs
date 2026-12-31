//! One-shot, local Windows quick-copy notifications. The sender and editor
//! activator have independent lifetimes. Neither depends on the listener.
#[path = "notification/cache.rs"]
pub(crate) mod cache;
#[path = "notification/native.rs"]
mod native;

use kirizen::locale::tr;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    marker::PhantomData,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::{DateTime, IReference, PropertyValue},
    UI::Notifications::{
        NotificationMirroring, NotificationSetting, ToastNotification, ToastNotificationManager,
        ToastNotifier,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, Interface},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

struct Apartment(PhantomData<*mut ()>);

impl Apartment {
    fn enter() -> Option<Self> {
        // SAFETY: this dedicated request uses the MTA. Only a successful
        // initialization creates a thread-bound guard, including S_FALSE.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
        Some(Self(PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: paired with enter on this thread, after all interface drops.
        unsafe { RoUninitialize() };
    }
}

pub(crate) fn identity() -> Option<String> {
    Some(native::Identity::current()?.app)
}

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) struct Publisher {
    notifier: ToastNotifier,
    _apartment: Apartment,
}

/// Run only for eligible notifications, before writing any private image data.
pub(crate) fn prepare() -> Option<Publisher> {
    let owner = native::Identity::current()?;
    let apartment = Apartment::enter()?;
    let icon = cache::path().ok()?.join("logo.png");
    let registered = owner.registered(&icon)?;
    if registered {
        match fs::symlink_metadata(&icon) {
            Ok(meta)
                if meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 =>
            {
                // Reuse the local logo already registered for this executable.
            }
            Ok(_) => return None,
            Err(_) => write_logo(&icon)?,
        }
    } else {
        write_logo(&icon)?;
        owner.register(&icon)?;
    }
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&owner.app.into()).ok()?;
    may_submit(notifier.Setting()).then_some(Publisher {
        notifier,
        _apartment: apartment,
    })
}

fn may_submit(setting: windows::core::Result<NotificationSetting>) -> bool {
    match setting {
        Ok(state) => state == NotificationSetting::Enabled,
        // A newly registered Win32 identity may have no preference row yet.
        // Only in this case defer the decision to Windows' ordinary Show
        // policy. Do not retry a denied request or change OS preferences.
        Err(e) => e.code() == windows::core::HRESULT::from_win32(1168), // ERROR_NOT_FOUND
    }
}

#[derive(Clone, Copy)]
#[allow(dead_code)] // Sender and activator are separate binaries.
pub(crate) enum Message<'a> {
    Screenshot,
    Copied,
    Saved,
    Both,
    Update(&'a str),
}

fn payload(id: &str, message: Message<'_>) -> Option<String> {
    if !valid(id) {
        return None;
    }
    // No remote notes, URIs or executable arguments. The version is parsed
    // separately below before interpolating it into XML.
    let title = tr(match message {
        Message::Screenshot => ("Screenshot copied", "Снимок экрана скопирован"),
        Message::Copied => ("Recording copied", "Запись скопирована"),
        Message::Saved => ("Recording saved", "Запись сохранена"),
        Message::Both => (
            "Recording copied and saved",
            "Запись скопирована и сохранена",
        ),
        Message::Update(_) => ("Kirizen update available", "Доступно обновление Kirizen"),
    });
    let update;
    let body = if let Message::Update(version) = message {
        if version.len() > 96 || semver::Version::parse(version).is_err() {
            return None;
        }
        let open = tr(("Open update settings", "Открыть настройки обновлений"));
        update = format!("Kirizen {version} · {open}");
        &update
    } else if matches!(message, Message::Screenshot) {
        tr((
            "Click to open the screenshot in the editor.",
            "Нажмите, чтобы открыть снимок в редакторе.",
        ))
    } else if matches!(message, Message::Saved | Message::Both) {
        tr(("Show in folder", "Показать в папке"))
    } else {
        tr((
            "Click to open the recording.",
            "Нажмите, чтобы открыть запись.",
        ))
    };
    Some(format!(
        r#"<toast launch="{id}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{body}</text></binding></visual><audio silent="true"/></toast>"#
    ))
}

fn deadline(expiry: SystemTime) -> Option<DateTime> {
    // WinRT ticks count 100 ns units since 1601-01-01 UTC.
    let ticks = expiry.duration_since(UNIX_EPOCH).ok()?.as_nanos() / 100;
    Some(DateTime {
        UniversalTime: i64::try_from(ticks)
            .ok()?
            .checked_add(116_444_736_000_000_000)?,
    })
}

impl Publisher {
    /// True means accepted by the API. Windows controls popup visibility,
    /// Notification Center and Do Not Disturb independently.
    pub(crate) fn show(&self, id: &str, expiry: SystemTime, message: Message<'_>) -> bool {
        self.post(id, expiry, message).is_some()
    }

    fn post(&self, id: &str, expiry: SystemTime, message: Message<'_>) -> Option<()> {
        let body = payload(id, message)?;
        let xml = XmlDocument::new().ok()?;
        xml.LoadXml(&HSTRING::from(body)).ok()?;
        let toast = ToastNotification::CreateToastNotification(&xml).ok()?;
        toast.SetTag(&HSTRING::from(&id[..16])).ok()?;
        toast.SetGroup(&HSTRING::from(&id[16..])).ok()?;
        toast
            .SetNotificationMirroring(NotificationMirroring::Disabled)
            .ok()?;
        let when = PropertyValue::CreateDateTime(deadline(expiry)?).ok()?;
        toast
            .SetExpirationTime(&when.cast::<IReference<DateTime>>().ok()?)
            .ok()?;
        if expiry <= SystemTime::now() {
            return None;
        }
        self.notifier.Show(&toast).ok()
    }
}

/// COM launches this role with no capture identifier on the command line.
/// The returned token still requires independent validation by the cache.
pub(crate) fn activate() -> Option<String> {
    let owner = native::Identity::current()?;
    let _apartment = Apartment::enter()?;
    owner.wait()
}

pub(crate) fn unregister() -> bool {
    forget().is_some()
}

fn forget() -> Option<()> {
    let owner = native::Identity::current()?;
    let icon = cache::path().ok()?.join("logo.png");
    if owner.registered(&icon)? {
        if let Some(_apartment) = Apartment::enter()
            && let Ok(history) = ToastNotificationManager::History()
        {
            // Policy can disable notification APIs. Still remove our own
            // registration and data. Toasts carry their own expiry.
            let _ = history.ClearWithId(&HSTRING::from(&owner.app));
        }
        owner.remove(&icon)?;
        if checked_logo(&icon, &logo()?) {
            fs::remove_file(icon).ok()?;
        }
    }
    Some(())
}

// Keep just the existing 64px bottom-up BGRA icon plane, not a second copy
// of the full multi-resolution resource. The shell's IconUri needs a file.
const LOGO: [u8; 64 * 64 * 4] = {
    let ico = include_bytes!("../packaging/kirizen.ico");
    let entry = 6 + 2 * 16;
    assert!(ico[entry] == 64 && ico[entry + 1] == 64 && ico[entry + 6] == 32);
    let o = entry + 12;
    let start = u32::from_le_bytes([ico[o], ico[o + 1], ico[o + 2], ico[o + 3]]) as usize;
    assert!(ico[start] == 40);
    let mut rgba = [0; 64 * 64 * 4];
    let mut pixel = 0;
    while pixel < 64 * 64 {
        let src = start + 40 + ((63 - pixel / 64) * 64 + pixel % 64) * 4;
        rgba[pixel * 4] = ico[src + 2];
        rgba[pixel * 4 + 1] = ico[src + 1];
        rgba[pixel * 4 + 2] = ico[src];
        rgba[pixel * 4 + 3] = ico[src + 3];
        pixel += 1;
    }
    rgba
};

fn logo() -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&LOGO).ok()?;
    writer.finish().ok()?;
    Some(data)
}

fn logo_path() -> Option<PathBuf> {
    Some(cache::directory().ok()?.join("logo.png"))
}

fn checked_logo(path: &Path, data: &[u8]) -> bool {
    if logo_path().as_deref() != Some(path) {
        return false;
    }
    let mut actual = Vec::new();
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .and_then(|file| {
            let meta = file.metadata()?;
            if meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
                file.take(data.len() as u64 + 1).read_to_end(&mut actual)?;
            }
            Ok(())
        })
        .is_ok()
        && actual == data
}

fn write_logo(path: &Path) -> Option<()> {
    if logo_path()?.as_path() != path {
        return None;
    }
    let data = logo()?;
    match fs::File::create_new(path) {
        Ok(mut file) => file.write_all(&data).ok(),
        Err(_) => checked_logo(path, &data).then_some(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_identity_can_submit_but_disabled_or_denied_cannot() {
        use windows::core::HRESULT;
        assert!(may_submit(Ok(NotificationSetting::Enabled)));
        assert!(may_submit(Err(HRESULT::from_win32(1168).into())));
        assert!(!may_submit(Err(HRESULT::from_win32(5).into())));
        for state in [
            NotificationSetting::DisabledForApplication,
            NotificationSetting::DisabledForUser,
            NotificationSetting::DisabledByGroupPolicy,
            NotificationSetting::DisabledByManifest,
        ] {
            assert!(!may_submit(Ok(state)));
        }
    }

    #[test]
    fn content_is_local_and_bound_to_one_exact_token() {
        let a = "0123456789abcdef0123456789abcdef";
        let b = "0123456789abcdef0123456789abcdee";
        for bad in [
            "",
            "C:\\private.png",
            "../shot",
            "x\"/>",
            &a[..31],
            &a.to_uppercase(),
        ] {
            assert!(payload(bad, Message::Screenshot).is_none());
        }
        let xml = payload(a, Message::Screenshot).unwrap();
        assert!(xml.contains(&format!("launch=\"{a}\"")));
        assert!(!xml.contains(b) && !xml.contains("src=") && !xml.contains("http"));
        assert_ne!(xml, payload(b, Message::Screenshot).unwrap());
        let upgrade = payload(a, Message::Update("3.1.4")).unwrap();
        assert!(upgrade.contains("Kirizen 3.1.4") && upgrade.contains(&format!("launch=\"{a}\"")));
        assert!(payload(a, Message::Update("2.0.0</text>")).is_none());
        assert!(logo().unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn shell_expiry_is_in_absolute_file_time_ticks() {
        let time = UNIX_EPOCH + std::time::Duration::from_secs(1);
        assert_eq!(
            deadline(time).unwrap().UniversalTime,
            116_444_736_010_000_000
        );
    }
}
