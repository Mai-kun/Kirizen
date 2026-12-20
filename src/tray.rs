//! The listener owns the tray icon. Each popup owns a short-lived UI thread.
//! The minimal listener never creates a Tray or loads the Shell on its behalf.
use crate::locale::key;
use crate::locale::tr;
use std::{
    os::windows::io::{AsRawHandle, RawHandle},
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    thread::{Builder, JoinHandle},
};
use windows_sys::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, WPARAM},
        System::LibraryLoader::{
            GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{s, w},
};

const CALLBACK: u32 = WM_APP + 30;
const ICON_ID: u32 = 1;
const KEY_SELECT: u32 = NIN_SELECT | 1;

pub enum Command {
    Capture,
    Recorder,
    History,
    Settings,
    Exit,
}

type Notify = unsafe extern "system" fn(u32, *const NOTIFYICONDATAW) -> i32;

struct Shell {
    module: HMODULE,
    notify: Notify,
}

impl Shell {
    fn open() -> Option<Self> {
        // SAFETY: Load only the named system module. The documented system
        // ABI is BOOL Shell_NotifyIconW(DWORD, const NOTIFYICONDATAW *).
        // Keep this module reference for every call, including icon removal.
        unsafe {
            let module =
                LoadLibraryExW(w!("shell32.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module.is_null() {
                return None;
            }
            let Some(proc) = GetProcAddress(module, s!("Shell_NotifyIconW")) else {
                FreeLibrary(module);
                return None;
            };
            let notify = std::mem::transmute::<unsafe extern "system" fn() -> isize, Notify>(proc);
            Some(Self { module, notify })
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // SAFETY: one reference from LoadLibraryExW. No exported pointer escapes.
        unsafe { FreeLibrary(self.module) };
    }
}

// Monochrome selection corners with a dark outline on transparent ground.
// Both planes have 32 scan lines of exactly one DWORD. The mark is symmetric.
fn capture_icon() -> HICON {
    let mut and = [255u8; 128];
    let mut xor = [0u8; 128];
    for y in 0..32usize {
        for x in 0..32usize {
            let i = y * 4 + x / 8;
            let bit = 128 >> (x % 8);
            let a = x.min(31 - x);
            let b = y.min(31 - y);
            let near = a.min(b);
            let far = a.max(b);
            if ((1..=8).contains(&near) && far <= 13) || near >= 12 {
                and[i] &= !bit;
                if ((3..=6).contains(&near) && far <= 11) || near >= 14 {
                    xor[i] |= bit;
                }
            }
        }
    }
    // SAFETY: two complete monochrome planes copied during this call. The
    // HINSTANCE is borrowed, the resulting nonshared icon belongs to Tray.
    unsafe {
        CreateIcon(
            GetModuleHandleW(null()),
            32,
            32,
            1,
            1,
            and.as_ptr(),
            xor.as_ptr(),
        )
    }
}

pub struct Tray {
    data: NOTIFYICONDATAW,
    restart: u32,
    enabled: bool,
    binding: String,
}

impl Tray {
    /// Keep the listener's endpoint alive until the tray is dropped.
    pub fn new(hwnd: HWND) -> Self {
        // SAFETY: static, NUL-terminated broadcast name. A zero result is
        // treated as failure and never matched as a WM_NULL notification.
        let restart = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        Self {
            data: NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: ICON_ID,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
                uCallbackMessage: CALLBACK,
                hIcon: capture_icon(),
                Anonymous: NOTIFYICONDATAW_0 {
                    uVersion: NOTIFYICON_VERSION_4,
                },
                ..Default::default()
            },
            restart,
            enabled: false,
            binding: String::new(),
        }
    }

    fn remove(&self) -> bool {
        Shell::open().is_some_and(|shell| self.notify(&shell, NIM_DELETE))
    }
    fn notify(&self, shell: &Shell, message: u32) -> bool {
        // SAFETY: complete, initialized, borrowed structure. The Shell
        // copies the data during the call. Pin the module through this
        // call, keep the icon until deletion. The callback has no Rust pointer.
        unsafe { (shell.notify)(message, &self.data) != 0 }
    }

    fn install(&self) -> bool {
        let Some(shell) = Shell::open() else {
            return false;
        };
        // TaskbarCreated also fires on primary DPI changes. In that case the
        // icon can still exist, so an ADD failure can be recovered by MODIFY.
        self.restart != 0
            && !self.data.hIcon.is_null()
            && (self.notify(&shell, NIM_ADD) || self.notify(&shell, NIM_MODIFY))
            && self.notify(&shell, NIM_SETVERSION)
    }

    pub fn update(&mut self, enabled: bool, binding: &str) -> bool {
        if !enabled {
            let removed = !self.enabled || self.remove();
            self.enabled = !removed;
            return removed;
        }
        self.enabled = true;
        self.binding = binding.to_owned();
        let status = tr(key::LISTENING);
        let tip = format!("Kirizen · {status} · {binding}");
        let mut units = [0; 128];
        for (out, unit) in units[..127].iter_mut().zip(tip.encode_utf16()) {
            *out = unit;
        }
        self.data.szTip = units;
        self.install()
    }

    pub fn event(
        &self,
        message: u32,
        wp: WPARAM,
        lp: LPARAM,
        active: &mut Option<Menu>,
    ) -> Option<Command> {
        if !self.enabled {
            return None;
        }
        if self.restart != 0 && message == self.restart {
            self.install();
        }
        if message != CALLBACK || (lp as u32 >> 16) != ICON_ID {
            return None;
        }
        // Version 4 places signed screen coordinates in WPARAM and the
        // icon ID and event in LPARAM. Never dereference message parameters.
        match lp as u32 & 0xffff {
            NIN_SELECT => Some(Command::Capture),
            KEY_SELECT | WM_CONTEXTMENU if active.is_none() => {
                *active = self.menu(wp as i16 as i32, (wp >> 16) as i16 as i32);
                // SAFETY: wake the listener to include the new thread in its
                // wait even if Explorer delivered a synchronous callback.
                unsafe { PostMessageW(self.data.hWnd, WM_NULL, 0, 0) };
                None
            }
            _ => None,
        }
    }

    fn menu(&self, x: i32, y: i32) -> Option<Menu> {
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
        let popup = Arc::new(Mutex::new(Popup::default()));
        let state = popup.clone();
        let thread = Builder::new()
            .spawn(move || Menu::show(x, y, entries, &state))
            .ok()?;
        Some(Menu {
            thread,
            popup,
            after: None,
        })
    }
}

#[derive(Default)]
struct Popup {
    owner: usize,
    cancelled: bool,
}

/// Keep the tracked thread independent of icon removal on settings reload.
/// Only its return value can supply a menu command.
pub struct Menu {
    thread: JoinHandle<Option<Command>>,
    popup: Arc<Mutex<Popup>>,
    after: Option<Command>,
}

impl AsRawHandle for Menu {
    fn as_raw_handle(&self) -> RawHandle {
        self.thread.as_raw_handle()
    }
}

impl Menu {
    /// Cancel even if the thread is still creating its window. Defer a
    /// capture until the popup has disappeared from the desktop.
    pub fn cancel(&mut self, after: Option<Command>) {
        if after.is_some() {
            self.after = after;
        }
        let mut popup = self.popup.lock().unwrap_or_else(|e| e.into_inner());
        popup.cancelled = true;
        if popup.owner != 0 {
            // SAFETY: the UI thread clears the handle under this lock before
            // destruction. Post only a pointer-free, asynchronous dismissal.
            unsafe { PostMessageW(popup.owner as HWND, WM_CANCELMODE, 0, 0) };
        }
    }

    /// Called only when the listener's wait observes the thread has exited.
    pub fn finish(self) -> Option<Command> {
        let selected = self.thread.join().ok().flatten();
        if self.popup.lock().ok()?.cancelled {
            self.after
        } else {
            selected
        }
    }

    fn show(
        x: i32,
        y: i32,
        entries: [(usize, u32, String); 7],
        state: &Mutex<Popup>,
    ) -> Option<Command> {
        // SAFETY: this thread alone creates, tracks and destroys both the
        // popup and its temporary system-class owner. Append copies each
        // terminated label. No Rust pointers are passed to window callbacks.
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            for (id, flags, text) in entries {
                let label: Vec<_> = text.encode_utf16().chain([0]).collect();
                if AppendMenuW(menu, flags, id, label.as_ptr()) == 0 {
                    DestroyMenu(menu);
                    return None;
                }
            }
            SetMenuDefaultItem(menu, 1, 0);
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Kirizen"),
                WS_POPUP,
                x,
                y,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if owner.is_null() {
                DestroyMenu(menu);
                return None;
            }
            let show = {
                let mut popup = state.lock().unwrap_or_else(|e| e.into_inner());
                popup.owner = owner as usize;
                !popup.cancelled
            };
            let id = if show {
                SetForegroundWindow(owner);
                TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                    x,
                    y,
                    0,
                    owner,
                    null(),
                )
            } else {
                0
            };
            state.lock().unwrap_or_else(|e| e.into_inner()).owner = 0;
            DestroyWindow(owner);
            DestroyMenu(menu);
            match id {
                1 => Some(Command::Capture),
                2 => Some(Command::Settings),
                3 => Some(Command::Exit),
                4 => Some(Command::Recorder),
                5 => Some(Command::History),
                _ => None,
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.enabled {
            self.remove();
        }
        if !self.data.hIcon.is_null() {
            // SAFETY: this is the unique nonshared icon from CreateIcon.
            unsafe { DestroyIcon(self.data.hIcon) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending_exit() -> Menu {
        Menu {
            thread: std::thread::spawn(|| Some(Command::Exit)),
            popup: Arc::default(),
            after: None,
        }
    }

    #[test]
    fn dismissal_or_hotkey_supersedes_an_unprocessed_menu_result() {
        assert!(matches!(pending_exit().finish(), Some(Command::Exit)));
        let mut menu = pending_exit();
        menu.cancel(None);
        assert!(menu.finish().is_none());
        let mut menu = pending_exit();
        menu.cancel(Some(Command::Capture));
        menu.cancel(None);
        assert!(matches!(menu.finish(), Some(Command::Capture)));
    }
}
