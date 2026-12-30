//! Per-user sign-in registration. Only the settings window asks for changes.
//! A Run entry indicates registration, not that Windows policy will run it.
use super::{Result, listener};
use crate::locale::key;
use crate::locale::tr;
use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS},
        System::Registry::*,
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Kirizen");
const LIMIT: usize = 260;

/// A foreign entry includes malformed or externally modified commands. Never
/// parse, expand or run one just to display its status.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Startup {
    Off,
    Owned,
    Foreign,
    Unavailable,
}

impl Startup {
    /// Only absence or a byte-for-byte match allows the checkbox to be edited.
    pub fn editable(self) -> Option<bool> {
        match self {
            Self::Off => Some(false),
            Self::Owned => Some(true),
            Self::Foreign | Self::Unavailable => None,
        }
    }

    fn check_change(self, enable: bool) -> Result<()> {
        match self {
            Self::Off if enable => Ok(()),
            Self::Owned if !enable => Ok(()),
            Self::Unavailable => Err(unavailable()),
            _ => Err(conflict()),
        }
    }
}

fn unavailable() -> &'static str {
    tr(key::CANNOT_ACCESS_WINDOWS_STARTUP_CHECK)
}

fn conflict() -> &'static str {
    tr(key::THE_KIRIZEN_STARTUP_ENTRY_CHANGED)
}

fn command(path: &Path) -> Result<Vec<u16>> {
    let quote = u16::from(b'"');
    let units: Vec<_> = path.as_os_str().encode_wide().collect();
    // Keep the entire quoted REG_SZ including its terminator within MAX_PATH.
    if !path.is_absolute()
        || units.len() > LIMIT - 3
        || units.contains(&quote)
        || units.contains(&0)
    {
        return Err(tr(key::USE_A_SHORTER_ABSOLUTE_PATH));
    }
    Ok([quote].into_iter().chain(units).chain([quote, 0]).collect())
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: exactly one successful open or create, never the predefined root.
        unsafe { RegCloseKey(self.0) };
    }
}

fn open(write: bool, create: bool) -> Result<Option<Key>> {
    let rights = KEY_QUERY_VALUE | if write { KEY_SET_VALUE } else { 0 };
    let mut key = null_mut();
    // SAFETY: fixed NUL-terminated subkey, valid writable handle slot.
    // Only an explicit enable request can create the Run key.
    let status = unsafe {
        if create {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                RUN,
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                rights,
                null(),
                &mut key,
                null_mut(),
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN, 0, rights, &mut key)
        }
    };
    match status {
        ERROR_SUCCESS => Ok(Some(Key(key))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        _ => Err(unavailable()),
    }
}

fn matches_entry(expected: &[u16], kind: u32, bytes: u32, value: &[u16]) -> bool {
    kind == REG_SZ && bytes as usize == size_of_val(expected) && value.starts_with(expected)
}

fn registered(key: &Key, expected: &[u16]) -> Startup {
    let mut value = [0u16; LIMIT];
    let mut bytes = size_of_val(&value) as u32;
    let mut kind = 0;
    // SAFETY: the live key has query rights. The fixed buffer size is supplied
    // in bytes. Compare raw units without interpreting arbitrary registry data.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            NAME,
            null(),
            &mut kind,
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Startup::Off,
        ERROR_SUCCESS if matches_entry(expected, kind, bytes, &value) => Startup::Owned,
        ERROR_SUCCESS | ERROR_MORE_DATA => Startup::Foreign,
        _ => Startup::Unavailable,
    }
}

pub(super) fn inspect() -> Startup {
    let Ok(expected) = listener().and_then(|path| command(&path)) else {
        return Startup::Unavailable;
    };
    match open(false, false) {
        Ok(Some(key)) => registered(&key, &expected),
        Ok(None) => Startup::Off,
        Err(_) => Startup::Unavailable,
    }
}

pub(super) fn change(enable: bool) -> Result<()> {
    let expected = command(&listener()?)?;
    let key = open(true, enable)?.ok_or_else(conflict)?;
    // Reject stale UI state and foreign entries. Windows provides no atomic
    // compare-and-swap against a concurrent external editor of this value.
    registered(&key, &expected).check_change(enable)?;
    // SAFETY: the key stays open with write rights. The single quoted command
    // has no arguments. Its terminating NUL is included in the byte count.
    let status = unsafe {
        if enable {
            RegSetValueExW(
                key.0,
                NAME,
                0,
                REG_SZ,
                expected.as_ptr().cast(),
                size_of_val(expected.as_slice()) as u32,
            )
        } else {
            RegDeleteValueW(key.0, NAME)
        }
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(unavailable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_foreign_unreadable_and_stale_entries() {
        for state in [Startup::Foreign, Startup::Unavailable] {
            assert_eq!(state.editable(), None);
            assert!(state.check_change(false).is_err());
            assert!(state.check_change(true).is_err());
        }
        for (state, enabled) in [(Startup::Off, false), (Startup::Owned, true)] {
            assert_eq!(state.editable(), Some(enabled));
            assert!(state.check_change(enabled).is_err());
            assert!(state.check_change(!enabled).is_ok());
        }
    }

    #[test]
    fn exact_command_only() {
        let path = Path::new(r"C:\Мои программы\kirizen-listener.exe");
        let units = command(path).unwrap();
        assert_eq!(
            String::from_utf16(&units).unwrap(),
            "\"C:\\Мои программы\\kirizen-listener.exe\"\0"
        );
        let bytes = size_of_val(units.as_slice()) as u32;
        assert!(matches_entry(&units, REG_SZ, bytes, &units));
        assert!(!matches_entry(&units, REG_EXPAND_SZ, bytes, &units));
        assert!(!matches_entry(&units, REG_SZ, bytes - 2, &units));
        assert!(!matches_entry(&units, REG_SZ, bytes + 2, &units));
        let other = command(Path::new(r"D:\Мои программы\kirizen-listener.exe")).unwrap();
        assert!(!matches_entry(&units, REG_SZ, bytes, &other));
    }

    #[test]
    fn reject_unsafe_or_oversized_commands() {
        for path in ["relative.exe", "C:\\a\" b", "C:\\a\0b"] {
            assert!(command(Path::new(path)).is_err());
        }
        let limit = format!("C:\\{}", "я".repeat(LIMIT - 6));
        assert_eq!(command(Path::new(&limit)).unwrap().len(), LIMIT);
        assert!(command(Path::new(&(limit + "я"))).is_err());
    }
}
