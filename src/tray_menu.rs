//! Presentation only. The child never registers a shortcut, opens preferences
//! or executes a selection. The listener reads only its own child's exit code.
use super::Command;
use crate::{
    config::{Hotkey, Language},
    locale::{key, set_language, tr},
};
use std::{
    env,
    ffi::OsString,
    mem::size_of_val,
    os::windows::{
        ffi::OsStrExt,
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    process::ExitCode,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::{JobObjects::*, Threading::*},
        UI::{Input::KeyboardAndMouse::VkKeyScanW, WindowsAndMessaging::*},
    },
    core::w,
};

const MODE: &str = "--tray-menu-v1";
// Keep ordinary exit codes (success, launch failure, panic) out of the action range.
const SELECTED: u8 = 0x50;

struct Presentation {
    x: i16,
    y: i16,
    language: Language,
    binding: Hotkey,
}

// User32 matches the translated character. An English menu under a
// Russian keyboard layout receives ы for the key labelled S. Resolve only
// unmatched keys, using the active layout, on this disposable owner.
unsafe extern "system" fn menu_owner(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: this callback belongs to the transient presenter. No pointers
    // are dereferenced and unmatched messages keep their original parameters.
    unsafe {
        if msg == WM_MENUCHAR {
            let key = VkKeyScanW(wp as u16) as u16;
            if key & 0xfe00 == 0 {
                let keys = if tr(("en", "ru")) == "ru" {
                    b"CPBY\xdb"
                } else {
                    b"TRHSX"
                };
                if let Some(i) = keys.iter().position(|&k| k == key as u8) {
                    // One disabled heading, four actions, separator, Exit.
                    return (2 << 16) | [1, 2, 3, 4, 6][i];
                }
            }
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}

impl Presentation {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Self> {
        let x = args.next()?.to_str()?.parse().ok()?;
        let y = args.next()?.to_str()?.parse().ok()?;
        let language = match args.next()?.to_str()? {
            "en" => Language::English,
            "ru" => Language::Russian,
            _ => return None,
        };
        let binding = Hotkey {
            modifiers: args.next()?.to_str()?.parse().ok()?,
            key: args.next()?.to_str()?.parse().ok()?,
        };
        (args.next().is_none() && binding.valid()).then_some(Self {
            x,
            y,
            language,
            binding,
        })
    }

    fn show(self) -> ExitCode {
        set_language(self.language);
        let (x, y) = (i32::from(self.x), i32::from(self.y));
        let entries = [
            (0, MF_GRAYED, tr(key::KIRIZEN_LISTENING).to_owned()),
            (
                1,
                MF_STRING,
                format!("{}\t{}", tr(key::CAPTURE_REGION), self.binding),
            ),
            (
                4,
                MF_STRING,
                tr(("Screen &recording…", "&Запись экрана…")).to_owned(),
            ),
            (5, MF_STRING, tr(("&History…", "&История…")).to_owned()),
            (2, MF_STRING, tr(key::SETTINGS).to_owned()),
            (0, MF_SEPARATOR, String::new()),
            (3, MF_STRING, tr(key::E_XIT_TCTRL_ALT_F9).to_owned()),
        ];
        // SAFETY: this thread alone creates, tracks and destroys both the
        // popup and its temporary owner. Append copies each
        // terminated label. No Rust pointers are passed to window callbacks.
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return ExitCode::FAILURE;
            }
            for (id, flags, text) in entries {
                let label: Vec<_> = text.encode_utf16().chain([0]).collect();
                if AppendMenuW(menu, flags, id, label.as_ptr()) == 0 {
                    DestroyMenu(menu);
                    return ExitCode::FAILURE;
                }
            }
            SetMenuDefaultItem(menu, 1, 0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(menu_owner),
                hInstance: windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                lpszClassName: w!("KirizenTrayMenu"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                DestroyMenu(menu);
                return ExitCode::FAILURE;
            }
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("Kirizen"),
                WS_POPUP,
                x,
                y,
                0,
                0,
                null_mut(),
                null_mut(),
                class.hInstance,
                null(),
            );
            if owner.is_null() {
                DestroyMenu(menu);
                return ExitCode::FAILURE;
            }
            SetForegroundWindow(owner);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                owner,
                null(),
            );
            DestroyWindow(owner);
            DestroyMenu(menu);
            match id {
                0 => ExitCode::SUCCESS,
                1..=5 => ExitCode::from(SELECTED + id as u8),
                _ => ExitCode::FAILURE,
            }
        }
    }
}

/// The entry point handles --from-hub separately. Other standalone
/// listener launches take no arguments.
pub fn menu_mode() -> Option<ExitCode> {
    let mut args = env::args_os().skip(1);
    if args.next()? != MODE {
        return Some(ExitCode::FAILURE);
    }
    Some(Presentation::parse(args).map_or(ExitCode::FAILURE, Presentation::show))
}

fn job() -> Option<OwnedHandle> {
    // SAFETY: create a private unnamed job with a single non-inheritable
    // reference. The initialized fixed-size limits are copied synchronously.
    unsafe {
        let handle = CreateJobObjectW(null(), null());
        if handle.is_null() {
            return None;
        }
        let job = OwnedHandle::from_raw_handle(handle);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        let ok = SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        );
        (ok != 0).then_some(job)
    }
}

/// Keep the process handle alive through the listener's wait even if a
/// synchronous settings callback closes the job to dismiss the popup.
pub struct Menu {
    process: OwnedHandle,
    job: Option<OwnedHandle>,
    after: Option<Command>,
}

impl AsRawHandle for Menu {
    fn as_raw_handle(&self) -> RawHandle {
        self.process.as_raw_handle()
    }
}

impl Menu {
    pub(super) fn launch(x: i16, y: i16, binding: Hotkey) -> Option<Self> {
        let path = env::current_exe().ok()?;
        let file = path.symlink_metadata().ok()?;
        if !path.is_absolute()
            || !file.is_file()
            || file.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return None;
        }
        let application: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let line = format!(
            "kirizen-listener.exe {MODE} {x} {y} {} {} {}",
            tr(("en", "ru")),
            binding.modifiers,
            binding.key
        );
        let mut command: Vec<_> = line.encode_utf16().chain([0]).collect();
        let job = job()?;
        let handle = job.as_raw_handle();
        // SAFETY: allocate the OS-requested number of bytes, pointer-aligned.
        // The job handle and attribute storage live until deletion. Both
        // strings are terminated, the argument buffer is writable, and the
        // extended startup structure begins with STARTUPINFOW. No inheritance.
        // Job assignment at creation closes the orphan window even if the
        // listener dies during launch. Never retry outside the job.
        unsafe {
            let mut bytes = 0;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
            let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            let attrs = storage.as_mut_ptr().cast();
            if bytes == 0 || InitializeProcThreadAttributeList(attrs, 1, 0, &mut bytes) == 0 {
                return None;
            }
            let startup = STARTUPINFOEXW {
                StartupInfo: STARTUPINFOW {
                    cb: size_of::<STARTUPINFOEXW>() as u32,
                    ..Default::default()
                },
                lpAttributeList: attrs,
            };
            let mut child = PROCESS_INFORMATION::default();
            let created = UpdateProcThreadAttribute(
                attrs,
                0,
                PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
                (&raw const handle).cast(),
                size_of_val(&handle),
                null_mut(),
                null(),
            ) != 0
                && CreateProcessW(
                    application.as_ptr(),
                    command.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    EXTENDED_STARTUPINFO_PRESENT,
                    null(),
                    null(),
                    (&raw const startup).cast(),
                    &mut child,
                ) != 0;
            DeleteProcThreadAttributeList(attrs);
            if !created {
                return None;
            }
            // Both handles transfer on success. Grant foreground only to
            // this child, release the thread, and wait on the process.
            drop(OwnedHandle::from_raw_handle(child.hThread));
            AllowSetForegroundWindow(child.dwProcessId);
            Some(Self {
                process: OwnedHandle::from_raw_handle(child.hProcess),
                job: Some(job),
                after: None,
            })
        }
    }

    /// Only this disposable presenter is in the job. It has no document,
    /// settings, or pending writes. Cancel even during startup and ignore
    /// any selection racing with dismissal. Defer capture until process exit.
    pub fn cancel(&mut self, after: Option<Command>) {
        if after.is_some() {
            self.after = after;
        }
        self.job = None;
    }

    /// Called only when the wait observes the presenter has exited.
    pub fn finish(self) -> Option<Command> {
        if self.job.is_none() {
            return self.after;
        }
        let mut code = 0;
        // SAFETY: the owned process handle remains live and the output
        // variable is local. Never interpret a truncated or failed read.
        if unsafe { GetExitCodeProcess(self.as_raw_handle(), &mut code) } == 0 {
            return Some(Command::MenuUnavailable);
        }
        selection(code)
    }
}

fn selection(code: u32) -> Option<Command> {
    match code.checked_sub(u32::from(SELECTED)) {
        Some(1) => Some(Command::Capture),
        Some(2) => Some(Command::Settings),
        Some(3) => Some(Command::Exit),
        Some(4) => Some(Command::Recorder),
        Some(5) => Some(Command::History),
        _ if code == 0 => None,
        _ => Some(Command::MenuUnavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_only_bounded_display_values() {
        let parse = |s: &str| Presentation::parse(s.split_whitespace().map(OsString::from));
        let menu = parse("-32768 32767 ru 3 119").unwrap();
        assert_eq!((menu.x, menu.y), (i16::MIN, i16::MAX));
        assert_eq!(menu.language, Language::Russian);
        for invalid in [
            "-32769 0 ru 3 119",
            "0 32768 en 3 119",
            "0 0 --capture 3 119",
            "0 0 en 3 120",
            "0 0 en 8 119",
            "0 0 en 3",
            "0 0 en 3 119 --open",
        ] {
            assert!(parse(invalid).is_none());
        }
    }

    #[test]
    fn only_a_complete_known_exit_code_dispatches() {
        assert!(selection(0).is_none());
        assert!(matches!(selection(81), Some(Command::Capture)));
        assert!(matches!(selection(82), Some(Command::Settings)));
        assert!(matches!(selection(83), Some(Command::Exit)));
        assert!(matches!(selection(84), Some(Command::Recorder)));
        assert!(matches!(selection(85), Some(Command::History)));
        for code in [1, 2, 3, 80, 86, 101, 259, 0xc0000051] {
            assert!(matches!(selection(code), Some(Command::MenuUnavailable)));
        }
    }
}
