//! One hotkey queue, a settings endpoint and at most one tracked capture worker.
#![windows_subsystem = "windows"]
#![deny(unsafe_op_in_unsafe_fn)]

#[path = "../snipping.rs"]
mod snipping;

use kirizen::locale::key;
use kirizen::{
    config::{self, Hotkey, Language, Settings},
    integration,
    locale::{listener_error as error, set_language, tr},
    tray::{Command as Action, Menu, Tray, menu_mode},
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
        Foundation::{
            ERROR_HOTKEY_ALREADY_REGISTERED, GetLastError, HWND, LPARAM, LRESULT, SetLastError,
            WAIT_FAILED, WAIT_OBJECT_0, WPARAM,
        },
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::LibraryLoader::GetModuleHandleW,
        System::Threading::{INFINITE, WaitForInputIdle, WaitForSingleObject},
        UI::{
            Input::KeyboardAndMouse::{
                MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F9,
                VK_SNAPSHOT,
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
const PRINT_SCREEN: Hotkey = Hotkey {
    modifiers: 0,
    key: VK_SNAPSHOT as u32,
};
const PRINT_SCREEN_ID: i32 = 4;
const RELOAD: u32 = WM_APP + 20;
const STOP: u32 = WM_APP + 21;
const WORKER: &str = "kirizen.exe";

// Only the explicitly selected, isolated libtest process can change its
// trigger. The listener and its dedicated hook threads share the same choice.
#[cfg(all(test, feature = "timing"))]
static COMPETITION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn competing() -> bool {
    #[cfg(all(test, feature = "timing"))]
    {
        COMPETITION.load(std::sync::atomic::Ordering::Acquire)
    }
    #[cfg(not(all(test, feature = "timing")))]
    {
        false
    }
}

// The observer collects this stream alongside the worker's QPC rows. Keep
// the first 32 ordinary hotkey cycles and flag any truncation explicitly.
#[cfg(feature = "timing")]
mod timing {
    use std::{cell::RefCell, io::Write};
    use windows_sys::Win32::System::Performance::QueryPerformanceCounter;

    const LIMIT: usize = 160;
    struct Trace {
        rows: [(&'static str, i64); LIMIT + 1],
        used: usize,
    }

    thread_local! {
        static TRACE: RefCell<Trace> = const { RefCell::new(Trace {
            rows: [("", 0); LIMIT + 1],
            used: 0,
        }) };
    }

    pub(super) fn mark(event: &'static str) {
        let mut tick = 0;
        // SAFETY: QPC writes to a live, aligned local and retains no pointer.
        unsafe { QueryPerformanceCounter(&mut tick) };
        TRACE.with_borrow_mut(|trace| {
            let index = trace.used;
            if let Some(row) = trace.rows.get_mut(index) {
                let name = if index == LIMIT { "overflow" } else { event };
                *row = (name, tick);
                trace.used += 1;
            }
        });
    }

    pub(super) fn flush() {
        TRACE.with_borrow(|trace| {
            let mut out = std::io::stdout().lock();
            for (event, tick) in &trace.rows[..trace.used] {
                let _ = writeln!(out, "listener_{event} {tick}");
            }
        });
    }

    #[test]
    fn trace_keeps_first_events_and_one_overflow_marker() {
        mark("hotkey");
        for _ in 0..=LIMIT {
            mark("dispatch");
        }
        TRACE.with_borrow(|trace| {
            assert_eq!(trace.used, LIMIT + 1);
            assert_eq!(trace.rows[0].0, "hotkey");
            assert_eq!(trace.rows[LIMIT - 1].0, "dispatch");
            assert_eq!(trace.rows[LIMIT].0, "overflow");
            assert!(trace.rows.windows(2).all(|pair| pair[0].1 <= pair[1].1));
        });
    }
}

fn try_bind(id: i32, key: Hotkey) -> Result<(), u32> {
    // SAFETY: calling thread's queue, private IDs. Never register for another process.
    // Clear stale thread errors because a refusal can leave last error unchanged.
    unsafe {
        SetLastError(0);
        if RegisterHotKey(null_mut(), id, key.modifiers | MOD_NOREPEAT, key.key) != 0 {
            Ok(())
        } else {
            Err(GetLastError())
        }
    }
}

fn bind(id: i32, key: Hotkey) -> bool {
    try_bind(id, key).is_ok()
}

fn capture_failure(reason: u32) -> u8 {
    if reason == ERROR_HOTKEY_ALREADY_REGISTERED {
        integration::CAPTURE_BUSY
    } else {
        integration::CAPTURE_UNAVAILABLE
    }
}

fn unbind(id: i32) -> bool {
    // SAFETY: unregister only an ID established on the calling thread.
    unsafe { UnregisterHotKey(null_mut(), id) != 0 }
}

fn set_print_screen(enabled: bool) -> bool {
    if enabled {
        bind(PRINT_SCREEN_ID, PRINT_SCREEN)
    } else {
        unbind(PRINT_SCREEN_ID)
    }
}

fn release_shortcuts(id: i32, print_screen: bool) -> bool {
    let print_released = !print_screen || unbind(PRINT_SCREEN_ID);
    let capture_released = unbind(id);
    unbind(QUIT_ID) && capture_released && print_released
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
    print_screen: bool,
    snipping: Option<snipping::Binding>,
    tray: Option<Tray>,
    menu: Option<Menu>,
}

impl Runtime {
    fn matches_capture(&self, msg: &MSG) -> bool {
        matches_key(msg, self.id, self.capture)
            || (self.print_screen && matches_key(msg, PRINT_SCREEN_ID, PRINT_SCREEN))
            || self
                .snipping
                .as_ref()
                .is_some_and(|route| route.matches(msg))
    }

    fn configure_tray(&mut self, hwnd: HWND, enabled: bool) {
        if let Some(menu) = &mut self.menu {
            menu.cancel(None);
        }
        if !enabled {
            self.tray = None;
            return;
        }
        let tray = self.tray.get_or_insert_with(|| Tray::new(hwnd));
        if !tray.update(self.capture) {
            // Explorer may be starting up. Keep listening for TaskbarCreated.
            TRAY_WARNING.set(true);
            wake(hwnd);
        }
    }

    fn reload(&mut self, hwnd: HWND) -> LRESULT {
        let Ok(next) = config::load() else {
            return 3;
        };
        // Reserve the replacement under the alternate ID before changing
        // Print Screen. Keep both old bindings on any registration conflict.
        let candidate = 3 - self.id;
        let replace = next.hotkey != self.capture;
        let toggle = next.print_screen != self.print_screen;
        if replace && !bind(candidate, next.hotkey) {
            return 2;
        }
        if toggle && !set_print_screen(next.print_screen) {
            if replace && !unbind(candidate) {
                STOPPING.set(true);
                wake(hwnd);
                return 3;
            }
            return if next.print_screen { 2 } else { 3 };
        }
        // A hook can disappear without notice. Apply always retries registration
        // and prepares a fresh fallback before retiring the old one.
        let requested = next.snipping_hook || next.snipping_register_only;
        let renew = requested
            && !self
                .snipping
                .as_ref()
                .is_some_and(snipping::Binding::registered);
        let pending = if renew {
            let Some(route) = snipping::Binding::acquire(hwnd, next.snipping_hook) else {
                let restored = !toggle || set_print_screen(self.print_screen);
                if !restored {
                    self.print_screen = next.print_screen;
                }
                if (replace && !unbind(candidate)) || !restored {
                    STOPPING.set(true);
                    wake(hwnd);
                    return 3;
                }
                return 4;
            };
            Some(route)
        } else {
            None
        };
        if replace {
            if !unbind(self.id) {
                // Stop if rollback itself fails. Thread exit releases any
                // leftover registration that we cannot safely keep using.
                let restored = !toggle || set_print_screen(self.print_screen);
                if !restored {
                    self.print_screen = next.print_screen;
                }
                let released = pending.is_none_or(snipping::Binding::release);
                if !unbind(candidate) || !restored || !released {
                    STOPPING.set(true);
                    wake(hwnd);
                }
                return 3;
            }
            self.id = candidate;
            self.capture = next.hotkey;
        }
        self.print_screen = next.print_screen;
        if renew || !requested {
            let old = std::mem::replace(&mut self.snipping, pending);
            if !old.is_none_or(snipping::Binding::release) {
                STOPPING.set(true);
                wake(hwnd);
                return 3;
            }
            if let Some(route) = &self.snipping {
                route.activate();
            }
        }
        set_language(next.language);
        self.configure_tray(hwnd, next.tray);
        1
    }
}

thread_local! {
    static REGION: Cell<(isize,usize)> = const { Cell::new((0,0)) };
    static DELIVERED: Cell<u32> = const { Cell::new(0) };
    static LIVE: RefCell<Option<Runtime>> = const { RefCell::new(None) };
    static PENDING: Cell<Option<Action>> = const { Cell::new(None) };
    static SNIP_COUNT: Cell<u32> = const { Cell::new(0) };
    static HOOK_CAPTURE: Cell<bool> = const { Cell::new(false) };
    static STOPPING: Cell<bool> = const { Cell::new(false) };
    static TRAY_WARNING: Cell<bool> = const { Cell::new(false) };
    static HOOK_WARNING: Cell<bool> = const { Cell::new(false) };
}

fn wake(hwnd: HWND) {
    // SAFETY: no parameters or pointers transferred. Wake the outer wait even
    // when the command arrived via a synchronous, nested send.
    unsafe { PostMessageW(hwnd, WM_NULL, 0, 0) };
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_APP + 51 {
        // Advisory only. No launch, input or cancellation is authorized by
        // this message. The capture mutex still enforces a single selection.
        DELIVERED.set(wp as u32);
        return 0;
    }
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
        snipping::disarm();
        STOPPING.set(true);
        wake(hwnd);
        return 1;
    }
    // Apply and shell callbacks can pump messages while LIVE is borrowed.
    // Accept only an outstanding internal request, even across a hook rebind.
    if msg == snipping::CAPTURE {
        if lp == 0 && snipping::take_request(wp) && !STOPPING.get() {
            SNIP_COUNT.set(SNIP_COUNT.get().wrapping_add(1));
            HOOK_CAPTURE.set(true);
            wake(hwnd);
        }
        return 0;
    }
    if msg >= WM_APP || msg == WM_CANCELMODE {
        // Never accept a path, executable or pointer from a message. The
        // state is owned by this thread. Reject reentry during shell calls.
        return LIVE.with(|state| {
            let Ok(mut slot) = state.try_borrow_mut() else {
                return 3;
            };
            let Some(live) = slot.as_mut() else { return 3 };
            if msg == integration::READY {
                return if STOPPING.get() { 0 } else { 1 };
            }
            if msg == integration::SNIPPING_ACTIVITY {
                return if wp == 0
                    && lp == 0
                    && !STOPPING.get()
                    && live.snipping.as_ref().is_some_and(|route| {
                        matches!(
                            route.method(),
                            integration::SnippingMethod::Registered
                                | integration::SnippingMethod::Hook
                        )
                    }) {
                    ((integration::ACTIVITY_TAG << 32) | SNIP_COUNT.get() as usize) as isize
                } else {
                    0
                };
            }
            if msg == integration::SNIPPING_STATUS {
                return if wp == 0 && lp == 0 && !STOPPING.get() {
                    live.snipping.as_ref().map_or(
                        integration::SnippingMethod::Disabled,
                        snipping::Binding::method,
                    ) as isize
                } else {
                    0
                };
            }
            if msg == integration::STATUS {
                return if wp == 0 && lp == 0 && !STOPPING.get() {
                    integration::status_reply(live.capture)
                } else {
                    0
                };
            }
            if msg == RELOAD {
                return if STOPPING.get() { 3 } else { live.reload(hwnd) };
            }
            if msg == snipping::LOST {
                if lp == 0
                    && live
                        .snipping
                        .as_ref()
                        .is_some_and(|route| route.accepts(wp))
                {
                    HOOK_WARNING.set(true);
                    wake(hwnd);
                }
                return 0;
            }
            if msg == WM_CANCELMODE {
                if let Some(menu) = &mut live.menu {
                    menu.cancel(None);
                }
                return 0;
            }
            if let Some(tray) = &live.tray
                && let Some(action) = tray.event(msg, wp, lp, &mut live.menu)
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

fn check_program(path: &Path) -> io::Result<()> {
    // Require a trusted installation directory. Reject a redirected sibling.
    // No executable or argument is selected by a message, CWD or PATH search.
    let meta = path.symlink_metadata()?;
    if !path.is_absolute()
        || !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

fn check_worker() -> io::Result<()> {
    check_program(&env::current_exe()?.with_file_name(WORKER))
}

fn spawn(path: &Path) -> io::Result<Child> {
    check_program(path)?;
    let mut command = Command::new(path);
    if path.ends_with(WORKER) {
        command.env("KIRIZEN_LISTENER_REQUEST", "1");
    }
    #[cfg(feature = "timing")]
    if path.ends_with(WORKER) {
        timing::mark("spawn");
        let result = command.spawn();
        timing::mark(if result.is_ok() {
            "spawned"
        } else {
            "spawn_failed"
        });
        return result;
    }
    command.spawn()
}

// Never replay a suppressed key. Release either optional route on launch
// failure before showing a modal dialog. Keep the ordinary bindings and the
// saved opt-in, so Apply can reacquire the route after repair.
fn launch_failed(lease_refused: bool) -> io::Result<()> {
    let message = if lease_refused {
        tr((
            "Could not open this installation for capture. Wait for any update or recovery to finish, then check access to the Kirizen folder.",
            "Не удалось открыть эту установку для захвата. Дождитесь завершения обновления или восстановления и проверьте доступ к папке Kirizen.",
        ))
    } else {
        tr(key::COULD_NOT_START_CAPTURE_PLACE)
    };
    let route = LIVE.with_borrow_mut(|slot| slot.as_mut().and_then(|live| live.snipping.take()));
    if let Some(route) = route.filter(snipping::Binding::bound) {
        if !route.release() {
            return Err(io::Error::other("Win+Shift+S release failed"));
        }
        let repair = tr((
            "Win+Shift+S was released. Apply settings again after repair.",
            "Сочетание Win+Shift+S освобождено. После исправления снова примените настройки.",
        ));
        error(&format!("{message}\n{repair}"));
    } else {
        error(message);
    }
    Ok(())
}

fn next_action() -> Option<Action> {
    // An explicit exit wins. Capture requests for the same selection coalesce.
    // Keep an unrelated queued tray command for the next iteration.
    let pending = PENDING.take();
    if matches!(pending, Some(Action::Exit)) || !HOOK_CAPTURE.replace(false) {
        return pending;
    }
    if !matches!(pending, Some(Action::Capture)) {
        PENDING.set(pending);
    }
    Some(Action::Capture)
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
    let path = env::current_exe()?.with_file_name(WORKER);
    loop {
        if STOPPING.get() {
            return Ok(());
        }
        if TRAY_WARNING.replace(false) {
            error(tr(key::THE_TRAY_ICON_IS_UNAVAILABLE));
            continue;
        }
        if HOOK_WARNING.replace(false) {
            error(tr(key::SNIPPING_UNAVAILABLE));
            continue;
        }
        match next_action() {
            Some(Action::Exit) => return Ok(()),
            Some(Action::MenuUnavailable) => {
                error(tr((
                    "Cannot open the tray menu. Shortcuts still work. Press Ctrl+Alt+F9 to quit.",
                    "Не удалось открыть меню в трее. Сочетания клавиш работают. Для выхода нажмите Ctrl+Alt+F9.",
                )));
                continue;
            }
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
                #[cfg(feature = "timing")]
                timing::mark("dispatch");
                if LIVE.with_borrow_mut(|slot| {
                    let Some(menu) = slot.as_mut().and_then(|live| live.menu.as_mut()) else {
                        return false;
                    };
                    menu.cancel(Some(Action::Capture));
                    true
                }) {
                    continue;
                }
                if let Some(child) = worker.as_mut() {
                    // A previous editor or toast sender can finish on its own.
                    if child.id() != DELIVERED.get()
                        && !editing(child)
                        && child.try_wait()?.is_none()
                    {
                        continue;
                    }
                    #[cfg(feature = "timing")]
                    timing::mark("complete");
                    *worker = None;
                }
                DELIVERED.set(0);
                match spawn(&path) {
                    Ok(child) => {
                        // SAFETY: Windows can deny the grant. The worker checks focus.
                        unsafe { AllowSetForegroundWindow(child.id()) };
                        *worker = Some(child);
                    }
                    Err(_) => launch_failed(false)?,
                }
                continue;
            }
            None => {}
        }
        let mut handles = [null_mut(); 2];
        let mut count = 0;
        if let Some(child) = worker.as_ref() {
            handles[count] = child.as_raw_handle();
            count += 1;
        }
        LIVE.with_borrow(|slot| {
            if let Some(menu) = slot.as_ref().and_then(|live| live.menu.as_ref()) {
                handles[count] = menu.as_raw_handle();
                count += 1;
            }
        });
        // SAFETY: this loop alone removes either owned handle. Reentrant
        // settings changes may cancel a menu but cannot drop its handle.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                count as u32,
                handles.as_ptr(),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if result == WAIT_FAILED {
            return Err(io::Error::last_os_error());
        }
        if result < WAIT_OBJECT_0 + count as u32 {
            if result == WAIT_OBJECT_0
                && let Some(mut child) = worker.take()
            {
                // Normal completion, cancellation and abnormal termination
                // all release the slot. Never relaunch automatically.
                let status = child.wait()?;
                #[cfg(feature = "timing")]
                timing::mark("complete");
                // The worker reports ordinary failures itself (1). Another
                // selection owns the mutex on 2. A loader error or crash can
                // terminate a spawned child without showing any diagnostic.
                if status.code() == Some(3) {
                    // Lease refusal precedes worker UI, even on a normal binding.
                    launch_failed(true)?;
                } else if !matches!(status.code(), Some(0..=2))
                    && LIVE.with_borrow(|slot| {
                        slot.as_ref().is_some_and(|live| {
                            live.snipping.as_ref().is_some_and(snipping::Binding::bound)
                        })
                    })
                {
                    launch_failed(false)?;
                }
            } else {
                let menu =
                    LIVE.with_borrow_mut(|slot| slot.as_mut().and_then(|live| live.menu.take()));
                if let Some(action) = menu.and_then(Menu::finish) {
                    PENDING.set(Some(action));
                }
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
        if LIVE.with_borrow(|slot| slot.as_ref().is_some_and(|live| live.matches_capture(&msg))) {
            if LIVE.with_borrow(|slot| {
                slot.as_ref()
                    .and_then(|live| live.snipping.as_ref())
                    .is_some_and(|route| route.matches(&msg))
            }) {
                SNIP_COUNT.set(SNIP_COUNT.get().wrapping_add(1));
            }
            #[cfg(feature = "timing")]
            timing::mark("hotkey");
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
                let _wait = WaitForSingleObject(child.as_raw_handle(), 1500);
                #[cfg(feature = "timing")]
                if _wait == WAIT_OBJECT_0 {
                    timing::mark("complete");
                }
                break;
            }
        }
    }
}

fn main() -> ExitCode {
    if !kirizen::updates::lease() {
        return ExitCode::FAILURE;
    }
    // The hub requests a single startup result. Never accept extra arguments,
    // paths or a registration supplied on the command line.
    let from_hub = env::args_os().skip(1).eq([integration::FROM_HUB]);
    // The ignored test already validated the exact libtest argument list.
    if !from_hub
        && !competing()
        && let Some(result) = menu_mode()
    {
        return result;
    }
    let Ok(Settings {
        language,
        hotkey,
        print_screen,
        snipping_hook,
        snipping_register_only,
        tray,
        ..
    }) = config::load()
    else {
        if from_hub {
            return ExitCode::from(integration::INVALID_SETTINGS);
        }
        set_language(Language::System);
        error(tr(key::CANNOT_READ_KIRIZEN_SETTINGS_OPEN));
        return ExitCode::FAILURE;
    };
    set_language(language);
    // SAFETY: initialize this thread's message queue before registration.
    unsafe { PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE) };
    let ordinary = if bind(QUIT_ID, QUIT) {
        try_bind(1, hotkey).map_err(|reason| {
            unbind(QUIT_ID);
            capture_failure(reason)
        })
    } else {
        Err(integration::EXIT_BUSY)
    };
    if let Err(code) = ordinary {
        if from_hub {
            return ExitCode::from(code);
        }
        error(tr(key::THE_CAPTURE_SHORTCUT_OR_CTRL));
        return ExitCode::FAILURE;
    }
    if print_screen && !bind(PRINT_SCREEN_ID, PRINT_SCREEN) {
        release_shortcuts(1, false);
        if from_hub {
            return ExitCode::from(integration::PRINT_BUSY);
        }
        error(tr(integration::PRINT_ERROR));
        return ExitCode::FAILURE;
    }
    let hwnd = endpoint();
    if hwnd.is_null() {
        release_shortcuts(1, print_screen);
        if !from_hub {
            error(tr(key::CANNOT_START_THE_LISTENER));
        }
        return ExitCode::FAILURE;
    }
    let mut live = Runtime {
        id: 1,
        capture: hotkey,
        print_screen,
        snipping: None,
        tray: None,
        menu: None,
    };
    if snipping_hook || snipping_register_only {
        let Some(route) = snipping::Binding::acquire(hwnd, snipping_hook) else {
            // SAFETY: this thread owns the endpoint. No hook or tray survives.
            unsafe { DestroyWindow(hwnd) };
            release_shortcuts(1, print_screen);
            if from_hub {
                return ExitCode::from(integration::SNIPPING_BUSY);
            }
            error(tr(key::SNIPPING_UNAVAILABLE));
            return ExitCode::FAILURE;
        };
        route.activate();
        live.snipping = Some(route);
    }
    live.configure_tray(hwnd, tray);
    LIVE.set(Some(live));
    let mut worker = None;
    let result = listen(&mut worker);
    snipping::disarm();
    let mut live = LIVE.take();
    let released = live
        .as_mut()
        .and_then(|live| live.snipping.take())
        .is_none_or(snipping::Binding::release);
    let unbound = live
        .as_ref()
        .is_some_and(|live| release_shortcuts(live.id, live.print_screen));
    if let Some(mut menu) = live.as_mut().and_then(|live| live.menu.take()) {
        menu.cancel(None);
        // SAFETY: owned process handle. Job closure already requested
        // termination. Bound cleanup if the OS is unresponsive.
        unsafe { WaitForSingleObject(menu.as_raw_handle(), 500) };
    }
    drop(live);
    // SAFETY: tray and callbacks' state are gone. Destroy on the owner thread.
    unsafe { DestroyWindow(hwnd) };
    if let Some(child) = worker {
        cancel_selection(&child);
    }
    #[cfg(feature = "timing")]
    timing::flush();
    if result.is_err() || !unbound || !released {
        error(tr(key::HOTKEY_HANDLING_STOPPED_RESTART_KIRIZEN));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "timing")]
    pub(super) fn competition_desktop() -> bool {
        use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};

        let Ok(name) = env::var("KIRIZEN_PHYSICAL_DESKTOP") else {
            return false;
        };
        if !name.strip_prefix("KirizenQA_").is_some_and(|id| {
            id.len() == 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        }) {
            return false;
        }
        let matches = |handle: windows_sys::Win32::Foundation::HANDLE, expected: &str| {
            let mut buffer = [0u16; 64];
            let mut needed = 0;
            // SAFETY: The object stays live for this synchronous query. The
            // UTF-16 buffer has the given byte capacity and needed is writable.
            !handle.is_null()
                && unsafe {
                    GetUserObjectInformationW(
                        handle,
                        UOI_NAME,
                        buffer.as_mut_ptr().cast(),
                        size_of_val(&buffer) as u32,
                        &mut needed,
                    ) != 0
                }
                && buffer
                    .into_iter()
                    .take_while(|&v| v != 0)
                    .eq(expected.encode_utf16())
        };
        // SAFETY: The station and current thread desktop are borrowed. Open
        // only a non-inheritable read handle to the input desktop, and close
        // it once on either query outcome. Never switch desktops here.
        unsafe {
            if !matches(GetProcessWindowStation(), "WinSta0")
                || !matches(GetThreadDesktop(GetCurrentThreadId()), &name)
            {
                return false;
            }
            let input = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
            if input.is_null() {
                return false;
            }
            let active = matches(input, &name);
            CloseDesktop(input) != 0 && active
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    #[ignore = "requires the guarded temporary desktop and explicit physical keyboard consent"]
    fn physical_competition() {
        assert!(env::args_os().skip(1).eq(
            ["--exact", "--ignored", "tests::physical_competition"].map(std::ffi::OsString::from)
        ));
        assert!(env::var("KIRIZEN_COMPETITION").as_deref() == Ok("F6"));
        assert!(competition_desktop());
        COMPETITION.store(true, std::sync::atomic::Ordering::Release);
        assert_eq!(super::main(), ExitCode::SUCCESS);
    }

    #[test]
    fn only_a_reported_collision_confirms_an_occupied_shortcut() {
        assert_eq!(
            capture_failure(ERROR_HOTKEY_ALREADY_REGISTERED),
            integration::CAPTURE_BUSY
        );
        for error in [0, 5, u32::MAX] {
            assert_eq!(capture_failure(error), integration::CAPTURE_UNAVAILABLE);
        }
    }

    #[test]
    fn hub_queries_only_report_a_live_committed_shortcut() {
        // SAFETY: this fixed query reads thread-local state only. It never
        // uses the HWND or transfers a pointer to a window procedure.
        let query = |wp, lp| unsafe { procedure(null_mut(), integration::STATUS, wp, lp) };
        assert_eq!(query(0, 0), 3);
        let capture = Hotkey {
            modifiers: MOD_CONTROL | MOD_ALT,
            key: 0x76,
        };
        LIVE.set(Some(Runtime {
            id: 2,
            capture,
            print_screen: false,
            snipping: None,
            tray: None,
            menu: None,
        }));
        assert_eq!(query(0, 0), integration::status_reply(capture));
        // SAFETY: this status request has no pointers or mutable payload.
        // SAFETY: exercise only the scalar query with this thread's test state.
        assert_eq!(
            unsafe { procedure(null_mut(), integration::SNIPPING_ACTIVITY, 0, 0) },
            0
        );
        // SAFETY: scalar status query, no pointer access.
        let method = |wp| unsafe { procedure(null_mut(), integration::SNIPPING_STATUS, wp, 0) };
        assert_eq!(method(0), integration::SnippingMethod::Disabled as isize);
        assert_eq!(method(1), 0);
        assert_eq!(query(1, 0), 0);
        assert_eq!(query(0, 1), 0);
        LIVE.with_borrow_mut(|_| assert_eq!(query(0, 0), 3));
        STOPPING.set(true);
        assert_eq!(query(0, 0), 0);
        assert_eq!(method(0), 0);
        STOPPING.set(false);
        LIVE.set(None);
    }

    #[test]
    fn hook_dispatch_preserves_tray_actions_and_honours_explicit_exit() {
        PENDING.set(Some(Action::Settings));
        HOOK_CAPTURE.set(true);
        assert!(matches!(next_action(), Some(Action::Capture)));
        assert!(matches!(next_action(), Some(Action::Settings)));
        assert!(next_action().is_none());
        PENDING.set(Some(Action::Capture));
        HOOK_CAPTURE.set(true);
        assert!(matches!(next_action(), Some(Action::Capture)));
        assert!(next_action().is_none());
        PENDING.set(Some(Action::Exit));
        HOOK_CAPTURE.set(true);
        assert!(matches!(next_action(), Some(Action::Exit)));
        HOOK_CAPTURE.set(false);
    }

    fn hotkey_message(id: i32, key: Hotkey) -> MSG {
        MSG {
            message: WM_HOTKEY,
            wParam: id as usize,
            lParam: ((key.key as isize) << 16) | key.modifiers as isize,
            ..MSG::default()
        }
    }

    #[test]
    fn print_screen_only_adds_a_capture_route_while_enabled() {
        let settings = Settings::default();
        let mut live = Runtime {
            id: 2,
            capture: settings.hotkey,
            print_screen: settings.print_screen,
            snipping: None,
            tray: None,
            menu: None,
        };
        let primary = hotkey_message(2, live.capture);
        let mut snapshot = hotkey_message(PRINT_SCREEN_ID, PRINT_SCREEN);
        assert_eq!(snapshot.lParam, (VK_SNAPSHOT as isize) << 16);
        assert!(live.matches_capture(&primary));
        assert!(!live.matches_capture(&snapshot));

        live.print_screen = true;
        assert!(live.matches_capture(&primary));
        assert!(live.matches_capture(&snapshot));
        assert!(!live.matches_capture(&hotkey_message(QUIT_ID, QUIT)));
        assert!(!live.matches_capture(&hotkey_message(1, live.capture)));
        assert!(!live.matches_capture(&hotkey_message(2, PRINT_SCREEN)));
        assert!(!live.matches_capture(&hotkey_message(PRINT_SCREEN_ID, live.capture)));
        snapshot.lParam |= MOD_ALT as isize;
        assert!(!live.matches_capture(&snapshot));

        live.print_screen = false;
        assert!(!live.matches_capture(&hotkey_message(PRINT_SCREEN_ID, PRINT_SCREEN)));
        assert!(live.matches_capture(&primary));
    }

    #[test]
    fn reject_other_commands_and_mismatched_chords() {
        let key = Settings::default().hotkey;
        let mut msg = hotkey_message(1, key);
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
