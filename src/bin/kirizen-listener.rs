//! One hotkey queue, a settings endpoint and at most one tracked capture worker.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

use kirizen::locale::key;
use kirizen::{
    config::{self, Hotkey, Language, Settings},
    integration,
    locale::{listener_error as error, set_language, tr},
    tray::{Command as Action, Tray},
};
use std::{
    cell::{Cell, RefCell},
    env, io,
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::Path,
    process::{Child, Command, ExitCode},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WAIT_FAILED, WAIT_OBJECT_0, WPARAM},
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::LibraryLoader::GetModuleHandleW,
        System::Threading::{INFINITE, WaitForInputIdle, WaitForSingleObject},
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F9,
            },
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const QUIT: Hotkey = Hotkey {
    modifiers: MOD_CONTROL | MOD_ALT,
    key: VK_F9 as u32,
};
const QUIT_ID: i32 = 3;
const RELOAD: u32 = WM_APP + 20;
const STOP: u32 = WM_APP + 21;

fn bind(id: i32, key: Hotkey) -> bool {
    // SAFETY: calling thread's queue, private IDs. Never register for another process.
    unsafe { RegisterHotKey(null_mut(), id, key.modifiers | MOD_NOREPEAT, key.key) != 0 }
}

fn unbind(id: i32) -> bool {
    // SAFETY: unregister only an ID established on the calling thread.
    unsafe { UnregisterHotKey(null_mut(), id) != 0 }
}

fn matches_key(msg: &MSG, id: i32, key: Hotkey) -> bool {
    msg.message == WM_HOTKEY
        && msg.hwnd.is_null()
        && msg.wParam == id as usize
        && msg.lParam == (((key.key as isize) << 16) | key.modifiers as isize)
}

struct Runtime {
    id: i32,
    capture: Hotkey,
    tray: Option<Tray>,
}

impl Runtime {
    fn configure_tray(&mut self, hwnd: HWND, enabled: bool) {
        if !enabled {
            self.tray = None;
            return;
        }
        let tray = self.tray.get_or_insert_with(|| Tray::new(hwnd));
        if !tray.update(true, &self.capture.to_string()) {
            // Explorer may be starting up. Keep listening for TaskbarCreated.
            TRAY_WARNING.set(true);
            wake(hwnd);
        }
    }

    fn reload(&mut self, hwnd: HWND) -> LRESULT {
        let Ok(next) = config::load() else {
            return 3;
        };
        if next.hotkey != self.capture {
            // Alternate IDs so a failed registration cannot lose the previous
            // binding. Stale queued messages must match both ID and chord.
            let candidate = 3 - self.id;
            if !bind(candidate, next.hotkey) {
                return 2;
            }
            if !unbind(self.id) {
                unbind(candidate);
                return 3;
            }
            self.id = candidate;
            self.capture = next.hotkey;
        }
        set_language(next.language);
        self.configure_tray(hwnd, next.tray);
        1
    }
}

thread_local! {
    static REGION: Cell<(isize,usize)> = const { Cell::new((0,0)) };
    static LIVE: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    static PENDING: Cell<Option<Action>> = const { Cell::new(None) };
    static STOPPING: Cell<bool> = const { Cell::new(false) };
    static TRAY_WARNING: Cell<bool> = const { Cell::new(false) };
}

fn wake(hwnd: HWND) {
    // SAFETY: no parameters or pointers transferred. Wake the outer wait even
    // when the command arrived via a synchronous, nested send.
    unsafe { PostMessageW(hwnd, WM_NULL, 0, 0) };
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_APP + 50 {
        // Four 15-bit coordinates and a topology fingerprint, no pointers.
        // Reply only on explicit reuse. The worker must revalidate all bounds.
        if wp != 0 {
            REGION.set((lp, wp));
            return 0;
        }
        let (source, rect) = REGION.get();
        return if source == lp { rect as isize } else { 0 };
    }
    if msg == STOP || msg == WM_CLOSE {
        STOPPING.set(true);
        wake(hwnd);
        return 1;
    }
    if msg >= WM_APP {
        // Never accept a path, executable or pointer from a message. The
        // state is owned by this thread. Reject reentry during shell calls.
        return LIVE.with(|state| {
            let Ok(mut slot) = state.try_borrow_mut() else {
                return 3;
            };
            let Some(live) = slot.as_mut() else { return 3 };
            if msg == RELOAD {
                return live.reload(hwnd);
            }
            if let Some(tray) = &mut live.tray
                && let Some(action) = tray.event(msg, wp, lp)
            {
                PENDING.set(Some(action));
                wake(hwnd);
            }
            0
        });
    }
    // SAFETY: OS callback, unmodified arguments, no retained references.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn endpoint() -> HWND {
    // SAFETY: static class, entrypoint and null-terminated name. A hidden
    // top-level window receives Explorer broadcasts. Only this thread uses
    // and destroys it. The private class expires with the process.
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("KirizenListener"),
            lpfnWndProc: Some(procedure),
            ..Default::default()
        };
        if class.hInstance.is_null() || RegisterClassW(&class) == 0 {
            return null_mut();
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            w!("Kirizen"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        )
    }
}

fn spawn(path: &Path) -> io::Result<Child> {
    // Require a trusted installation directory. Reject a redirected sibling.
    // No executable or argument is selected by a message, CWD or PATH search.
    let meta = path.symlink_metadata()?;
    if !path.is_absolute()
        || !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Command::new(path).spawn()
}

// An editor is a visible independent document. Its process retains no
// capture guard and is allowed to outlive the listener.
fn editing(child: &Child) -> bool {
    let mut window = null_mut();
    // SAFETY: bounded enumeration by static class and child PID. No application
    // pointers or messages cross this boundary. A closed window is a miss.
    unsafe {
        for _ in 0..256 {
            window = FindWindowExW(null_mut(), window, w!("KirizenEditor"), null());
            if window.is_null() {
                break;
            }
            let mut pid = 0;
            if GetWindowThreadProcessId(window, &mut pid) != 0 && pid == child.id() {
                return true;
            }
        }
    }
    false
}

fn listen(worker: &mut Option<Child>) -> io::Result<()> {
    let path = env::current_exe()?.with_file_name("kirizen.exe");
    loop {
        if STOPPING.get() {
            return Ok(());
        }
        if TRAY_WARNING.replace(false) {
            error(tr(key::THE_TRAY_ICON_IS_UNAVAILABLE));
            continue;
        }
        match PENDING.take() {
            Some(Action::Exit) => return Ok(()),
            // These windows own their work independently of the capture slot.
            Some(Action::Recorder) => {
                if integration::open_recorder().is_err() {
                    error(tr((
                        "Cannot open the screen recorder. Keep kirizen-recorder.exe beside kirizen-listener.exe.",
                        "Не удалось открыть запись экрана. Поместите kirizen-recorder.exe рядом с kirizen-listener.exe.",
                    )));
                }
                continue;
            }
            Some(Action::History) => {
                if integration::open_history().is_err() {
                    error(tr((
                        "Cannot open screenshot history. Keep kirizen.exe beside kirizen-listener.exe.",
                        "Не удалось открыть историю снимков. Поместите kirizen.exe рядом с kirizen-listener.exe.",
                    )));
                }
                continue;
            }
            Some(Action::Settings) => {
                match spawn(&path.with_file_name("kirizen-settings.exe")) {
                    Ok(child) => {
                        // SAFETY: the foreground grant targets the new child only.
                        unsafe { AllowSetForegroundWindow(child.id()) };
                        // Independent, single-instance UI may outlive this listener.
                        drop(child);
                    }
                    Err(_) => error(tr(key::COULD_NOT_OPEN_SETTINGS_KEEP)),
                }
                continue;
            }
            Some(Action::Capture) => {
                if worker.as_ref().is_some_and(editing) {
                    *worker = None;
                }
                if let Some(child) = worker.as_mut() {
                    // SAFETY: only dismiss a completed output notice in this
                    // exact child. Never abort a selection, menu or save.
                    unsafe {
                        let notice = FindWindowW(w!("KirizenNotice"), null());
                        let mut pid = 0;
                        if notice.is_null()
                            || GetWindowThreadProcessId(notice, &mut pid) == 0
                            || pid != child.id()
                            || PostMessageW(notice, WM_APP + 42, 0, 0) == 0
                            || WaitForSingleObject(child.as_raw_handle(), 250) != WAIT_OBJECT_0
                        {
                            continue;
                        }
                    }
                    child.wait()?;
                    *worker = None;
                }
                match spawn(&path) {
                    Ok(child) => {
                        // SAFETY: Windows can deny the grant. The worker checks focus.
                        unsafe { AllowSetForegroundWindow(child.id()) };
                        *worker = Some(child);
                    }
                    Err(_) => error(tr(key::COULD_NOT_START_CAPTURE_PLACE)),
                }
                continue;
            }
            None => {}
        }
        let handle = worker.as_ref().map_or(null_mut(), Child::as_raw_handle);
        let count = u32::from(worker.is_some());
        // SAFETY: this thread alone owns the optional worker handle. Block
        // until either the worker exits or the message queue has input.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(count, &handle, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if result == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        if count == 1 && result == WAIT_OBJECT_0 {
            if let Some(mut child) = worker.take() {
                // Normal completion, cancellation and abnormal termination
                // all release the slot. Never relaunch automatically.
                child.wait()?;
            }
            continue;
        }

        let mut msg = MSG::default();
        // SAFETY: writable local MSG. Dispatch at most one thread hotkey
        // before giving a completed worker priority in the next wait.
        if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
            continue;
        }
        if msg.message == WM_QUIT || matches_key(&msg, QUIT_ID, QUIT) {
            return Ok(());
        }
        if LIVE.with_borrow(|slot| {
            slot.as_ref()
                .is_some_and(|live| matches_key(&msg, live.id, live.capture))
        }) {
            PENDING.set(Some(Action::Capture));
        } else if !msg.hwnd.is_null() {
            // SAFETY: original window message dequeued on this thread.
            unsafe { DispatchMessageW(&msg) };
        }
    }
}

fn cancel_selection(child: &Child) {
    // SAFETY: the child owns the process handle throughout. Allow a starting
    // worker to create its window. Post a pointer-free close only to its
    // verified overlay. Never kill a worker or close a pending save dialog.
    unsafe {
        WaitForInputIdle(child.as_raw_handle(), 1500);
        for class in [w!("KirizenDelay"), w!("KirizenOverlay")] {
            let hwnd = FindWindowW(class, null());
            let mut pid = 0;
            if !hwnd.is_null()
                && GetWindowThreadProcessId(hwnd, &mut pid) != 0
                && pid == child.id()
                && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
            {
                WaitForSingleObject(child.as_raw_handle(), 1500);
                break;
            }
        }
    }
}

fn main() -> ExitCode {
    let Ok(Settings {
        language,
        hotkey,
        tray,
        ..
    }) = config::load()
    else {
        set_language(Language::System);
        error(tr(key::CANNOT_READ_KIRIZEN_SETTINGS_OPEN));
        return ExitCode::FAILURE;
    };
    set_language(language);
    // SAFETY: initialize this thread's message queue before registration.
    unsafe { PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE) };
    let first = bind(QUIT_ID, QUIT);
    if !first || !bind(1, hotkey) {
        if first {
            unbind(QUIT_ID);
        }
        error(tr(key::THE_CAPTURE_SHORTCUT_OR_CTRL));
        return ExitCode::FAILURE;
    }
    let hwnd = endpoint();
    if hwnd.is_null() {
        unbind(1);
        unbind(QUIT_ID);
        error(tr(key::CANNOT_START_THE_LISTENER));
        return ExitCode::FAILURE;
    }
    let mut live = Runtime {
        id: 1,
        capture: hotkey,
        tray: None,
    };
    live.configure_tray(hwnd, tray);
    LIVE.set(Some(live));
    let mut worker = None;
    let result = listen(&mut worker);
    let capture_unbound = LIVE.take().is_some_and(|live| unbind(live.id));
    let unbound = unbind(QUIT_ID) && capture_unbound;
    // SAFETY: tray and callbacks' state are gone. Destroy on the owner thread.
    unsafe { DestroyWindow(hwnd) };
    if let Some(child) = worker {
        cancel_selection(&child);
    }
    if result.is_err() || !unbound {
        error(tr(key::HOTKEY_HANDLING_STOPPED_RESTART_KIRIZEN));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_other_commands_and_mismatched_chords() {
        let key = Settings::default().hotkey;
        let mut msg = MSG {
            message: WM_HOTKEY,
            wParam: 1,
            lParam: ((key.key as isize) << 16) | key.modifiers as isize,
            ..MSG::default()
        };
        assert!(matches_key(&msg, 1, key));
        assert!(!matches_key(&msg, 2, key));
        assert!(!matches_key(&msg, 1, QUIT));
        msg.lParam ^= MOD_ALT as isize;
        assert!(!matches_key(&msg, 1, key));
        msg.lParam ^= MOD_ALT as isize;
        msg.message = WM_CLOSE;
        assert!(!matches_key(&msg, 1, key));
    }
}
