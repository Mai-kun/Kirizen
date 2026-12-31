//! Last-resort Win+Shift+S interception. The hook thread owns no window and
//! never launches a worker, waits for the application, logs or replays input.

use super::{Hotkey, matches_key, try_bind, unbind};
use kirizen::integration::SnippingMethod;
use std::{
    cell::Cell,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        Threading::{CreateEventW, GetCurrentThreadId, INFINITE, SetEvent},
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

const ID: i32 = 5;
fn trigger() -> u16 {
    #[cfg(all(test, feature = "timing"))]
    if super::competing() {
        return VK_F6;
    }
    VK_S
}

fn shortcut() -> Hotkey {
    Hotkey {
        modifiers: MOD_WIN | MOD_SHIFT,
        key: trigger() as u32,
    }
}

pub(super) const CAPTURE: u32 = WM_APP + 22;
pub(super) const LOST: u32 = WM_APP + 23;

// Only the committed hook may suppress keys. A pending rebind is pass-through.
static ACTIVE: AtomicU32 = AtomicU32::new(0);

// Keep a posted request independent of the hook's lifetime. Apply may replace
// the hook between PostMessage and dispatch. Only a genuine outstanding post
// can be taken, exactly once, even if a nested window loop handles the wake.
#[derive(Default)]
struct Request(AtomicU32);

impl Request {
    fn offer(&self, id: u32, post: impl FnOnce() -> bool) -> bool {
        if let Err(pending) = self
            .0
            .compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire)
        {
            // Each ID has one producer. Before pumping its next key it has
            // either posted the wake or cleared the slot on failure. Fold a
            // second chord into that wake instead of also opening Snipping
            // Tool. Another hook may still be posting, so never assume its
            // request succeeded.
            return pending == id;
        }
        if post() {
            return true;
        }
        self.take(id as usize);
        false
    }

    fn take(&self, sender: WPARAM) -> bool {
        let Ok(id) = u32::try_from(sender) else {
            return false;
        };
        id != 0
            && self
                .0
                .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
}

static REQUEST: Request = Request(AtomicU32::new(0));

pub(super) fn take_request(sender: WPARAM) -> bool {
    REQUEST.take(sender)
}

pub(super) fn disarm() {
    ACTIVE.store(0, Ordering::Release);
}

thread_local! {
    static TARGET: Cell<(u32, HWND)> = const { Cell::new((0, null_mut())) };
    static CHORD: Cell<Chord> = const { Cell::new(Chord { modifiers: 0, blocked_s: None }) };
}

// A release can be delivered on another desktop. Discard both the physical
// modifier history and any unfinished S sequence before resuming here.
unsafe extern "system" fn desktop_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    CHORD.set(Chord::default());
}

#[derive(Clone, Copy, Default)]
struct Chord {
    // Physical chord modifiers only. No character, scan code or timestamp.
    modifiers: u8,
    // None while up. Keep the first physical down's decision through release.
    blocked_s: Option<bool>,
}

// Bits 0–3 qualify a chord. Bits 4–7 disqualify one even if an injected
// key-up has cleared the corresponding asynchronous Ctrl or Alt state.
const EXTRA_MODIFIERS: u8 = 0xf0;

fn modifier_bit(key: u16) -> u8 {
    match key {
        VK_LWIN => 1,
        VK_RWIN => 2,
        VK_LSHIFT => 4,
        VK_RSHIFT => 8,
        VK_LCONTROL => 16,
        VK_RCONTROL => 32,
        VK_LMENU => 64,
        VK_RMENU => 128,
        _ => 0,
    }
}

impl Chord {
    fn consume(
        &mut self,
        key: u16,
        down: bool,
        injected: bool,
        held: impl Fn(u16) -> bool,
        request: impl FnOnce() -> bool,
    ) -> bool {
        if injected {
            return false;
        }
        if key != trigger() {
            let bit = modifier_bit(key);
            if down {
                self.modifiers |= bit;
            } else {
                self.modifiers &= !bit;
            }
            return false;
        }
        if !down {
            return self.blocked_s.take().unwrap_or(false);
        }
        if let Some(blocked) = self.blocked_s {
            // Modifiers may have changed, or an injected key-up may
            // have cleared the async state during a physical press.
            return blocked;
        }
        // Query prior state only on a candidate S down. Require both
        // observed physical modifiers to still be down. Also exclude
        // Ctrl, Alt or S already held before hook installation.
        let active = |key| self.modifiers & modifier_bit(key) != 0 && held(key);
        let blocked = self.modifiers & EXTRA_MODIFIERS == 0
            && (active(VK_LWIN) || active(VK_RWIN))
            && (active(VK_LSHIFT) || active(VK_RSHIFT))
            && !held(VK_CONTROL)
            && !held(VK_MENU)
            && !held(key)
            && request();
        self.blocked_s = Some(blocked);
        blocked
    }
}

unsafe extern "system" fn keyboard(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lp != 0 {
        // SAFETY: for HC_ACTION Windows lends one KBDLLHOOKSTRUCT until this
        // callback returns. Never copy or retain the event or dereference extra info.
        let event = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        let key = event.vkCode as u16;
        if modifier_bit(key) != 0 || key == trigger() {
            let (id, target) = TARGET.get();
            if id != 0 && ACTIVE.load(Ordering::Acquire) == id {
                let mut chord = CHORD.get();
                let block = chord.consume(
                    key,
                    matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
                    event.flags & (LLKHF_INJECTED | LLKHF_LOWER_IL_INJECTED) != 0,
                    // SAFETY: synchronous virtual key query, no pointers or ownership.
                    |k| unsafe { GetAsyncKeyState(k as i32) < 0 },
                    // SAFETY: endpoint outlives this thread. Post a fixed command
                    // and a generation check only. Never suppress on queue failure.
                    || {
                        REQUEST.offer(id, || unsafe {
                            PostMessageW(target, CAPTURE, id as usize, 0) != 0
                        })
                    },
                );
                CHORD.set(chord);
                if block {
                    return 1;
                }
            }
        }
    }
    // SAFETY: forward unmodified original arguments. The first parameter is ignored.
    unsafe { CallNextHookEx(null_mut(), code, wp, lp) }
}

pub(super) struct Binding {
    method: SnippingMethod,
    hook: Option<Hook>,
}

impl Binding {
    pub(super) fn acquire(hwnd: HWND, fallback: bool) -> Option<Self> {
        // Do not take a system shortcut for a missing or redirected worker.
        // spawn() repeats this check at use time.
        super::check_worker().ok()?;
        Some(Self::resolve(try_bind(ID, shortcut()), fallback, || {
            Hook::start(hwnd)
        }))
    }

    fn resolve(
        registration: Result<(), u32>,
        fallback: bool,
        start: impl FnOnce() -> Option<Hook>,
    ) -> Self {
        let (method, hook) = match registration {
            Ok(()) => (SnippingMethod::Registered, None),
            Err(_) if fallback => match start() {
                Some(hook) => (SnippingMethod::Hook, Some(hook)),
                None => (SnippingMethod::Failed, None),
            },
            Err(super::ERROR_HOTKEY_ALREADY_REGISTERED) => (SnippingMethod::Conflict, None),
            Err(_) => (SnippingMethod::Unavailable, None),
        };
        Self { method, hook }
    }

    pub(super) fn method(&self) -> SnippingMethod {
        if self
            .hook
            .as_ref()
            .is_some_and(|hook| hook.thread.is_finished())
        {
            SnippingMethod::Failed
        } else {
            self.method
        }
    }

    pub(super) fn activate(&self) {
        if let Some(hook) = &self.hook {
            ACTIVE.store(hook.id, Ordering::Release);
        }
    }

    pub(super) fn registered(&self) -> bool {
        self.method == SnippingMethod::Registered
    }

    pub(super) fn bound(&self) -> bool {
        self.registered() || self.hook.is_some()
    }

    pub(super) fn matches(&self, msg: &MSG) -> bool {
        self.registered() && matches_key(msg, ID, shortcut())
    }

    pub(super) fn accepts(&self, id: WPARAM) -> bool {
        self.hook
            .as_ref()
            .is_some_and(|hook| hook.id as usize == id)
    }

    pub(super) fn release(self) -> bool {
        let registered = self.registered();
        match self.hook {
            Some(hook) => hook.stop(),
            None => !registered || unbind(ID),
        }
    }
}

struct Hook {
    id: u32,
    stop: Arc<OwnedHandle>,
    thread: JoinHandle<()>,
}

impl Hook {
    fn start(hwnd: HWND) -> Option<Self> {
        // SAFETY: unnamed manual-reset event. A successful call transfers one
        // handle, shared until both the waiter and the signaling owner exit.
        let stop = unsafe {
            let event = CreateEventW(null(), 1, 0, null());
            if event.is_null() {
                return None;
            }
            Arc::new(OwnedHandle::from_raw_handle(event))
        };
        let waiter = stop.clone();
        let endpoint = hwnd as usize;
        let (ready, installed) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .spawn(move || {
                #[cfg(all(test, feature = "timing"))]
                if super::competing() && !super::tests::competition_desktop() {
                    return;
                }
                // SAFETY: use only the current executable's static callback. The
                // hook runs on this thread, which owns its message queue and TLS
                // until unhook and thread exit. The owner joins before destroying
                // its endpoint. This thread only posts pointer-free messages.
                unsafe {
                    let module = GetModuleHandleW(null());
                    if module.is_null() {
                        return;
                    }
                    let id = GetCurrentThreadId();
                    TARGET.set((id, endpoint as HWND));
                    let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
                    if hook.is_null() {
                        return;
                    }
                    // OUTOFCONTEXT delivers only desktop switches on this pump.
                    // No foreign code injection or additional input observation.
                    let desktop = SetWinEventHook(
                        EVENT_SYSTEM_DESKTOPSWITCH,
                        EVENT_SYSTEM_DESKTOPSWITCH,
                        null_mut(),
                        Some(desktop_changed),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    );
                    if desktop.is_null() {
                        UnhookWindowsHookEx(hook);
                        return;
                    }
                    if ready.send(id).is_ok() && !pump(&waiter) {
                        PostMessageW(endpoint as HWND, LOST, id as usize, 0);
                    }
                    TARGET.set((0, null_mut()));
                    UnhookWinEvent(desktop);
                    // Windows may already have removed the hook after a timeout.
                    // Thread exit also retires any remaining callback registration.
                    UnhookWindowsHookEx(hook);
                }
            })
            .ok()?;
        let Ok(id) = installed.recv() else {
            let _ = thread.join();
            return None;
        };
        Some(Self { id, stop, thread })
    }

    fn stop(self) -> bool {
        let _ = ACTIVE.compare_exchange(self.id, 0, Ordering::AcqRel, Ordering::Acquire);
        // SAFETY: the live event stays owned until after the thread exits.
        // If signaling fails the listener must exit and retire the thread.
        unsafe { SetEvent(self.stop.as_raw_handle()) != 0 && self.thread.join().is_ok() }
    }
}

fn pump(stop: &OwnedHandle) -> bool {
    let handle = stop.as_raw_handle();
    loop {
        // SAFETY: handle is pinned by the borrowed guard. PeekMessage delivers
        // sent hook callbacks. Check the stop event even under continuous input.
        unsafe {
            match MsgWaitForMultipleObjectsEx(
                1,
                &handle,
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            ) {
                WAIT_OBJECT_0 => return true,
                1 => {
                    let mut msg = MSG::default();
                    if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0
                        && msg.message == WM_QUIT
                    {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_wins_and_hook_requires_separate_consent() {
        let forbidden = || panic!("unexpected fallback");
        assert!(Binding::resolve(Ok(()), true, forbidden).registered());
        for (error, expected) in [
            (
                super::super::ERROR_HOTKEY_ALREADY_REGISTERED,
                SnippingMethod::Conflict,
            ),
            (0, SnippingMethod::Unavailable),
            (5, SnippingMethod::Unavailable),
        ] {
            let route = Binding::resolve(Err(error), false, forbidden);
            assert_eq!(route.method(), expected);
            assert!(!route.bound());
        }
        let failed = Binding::resolve(Err(5), true, || None);
        assert_eq!(failed.method(), SnippingMethod::Failed);
        assert!(!failed.bound());
    }

    fn modifier(chord: &mut Chord, key: u16, down: bool) {
        assert!(!chord.consume(key, down, false, |_| unreachable!(), || unreachable!()));
    }

    fn eligible(key: u16) -> bool {
        matches!(key, VK_LWIN | VK_RWIN | VK_LSHIFT | VK_RSHIFT)
    }

    #[test]
    fn ordinary_registration_and_hook_keep_win_shift_s() {
        assert_eq!(shortcut().modifiers, MOD_WIN | MOD_SHIFT);
        assert_eq!(shortcut().key, VK_S as u32);
        let mut chord = Chord::default();
        modifier(&mut chord, VK_LWIN, true);
        modifier(&mut chord, VK_RSHIFT, true);
        assert!(!chord.consume(VK_F6, true, false, eligible, || unreachable!()));
        assert!(chord.consume(VK_S, true, false, eligible, || true));
    }

    #[test]
    fn rapid_second_chord_coalesces_without_falling_through_to_snipping() {
        let request = Request::default();
        let mut chord = Chord::default();
        modifier(&mut chord, VK_LWIN, true);
        modifier(&mut chord, VK_RSHIFT, true);
        for press in 0..2 {
            assert!(chord.consume(VK_S, true, false, eligible, || {
                request.offer(7, || {
                    assert_eq!(press, 0);
                    true
                })
            }));
            assert!(chord.consume(VK_S, false, false, eligible, || unreachable!()));
        }
        assert!(request.take(7));
        assert!(!request.take(7));
        assert!(!chord.consume(VK_S, true, false, eligible, || request.offer(7, || false)));
        assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        assert!(!request.take(7));
    }

    #[test]
    fn forwarded_s_cannot_become_a_shortcut_on_repeat_after_injected_up() {
        let mut chord = Chord::default();
        assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
        modifier(&mut chord, VK_LWIN, true);
        modifier(&mut chord, VK_LSHIFT, true);
        assert!(!chord.consume(VK_S, false, true, eligible, || unreachable!()));
        // Even when the async state now reports S up, the physical key
        // has never come up. Its repeats and release must still pass.
        assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
        assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        assert!(chord.consume(VK_S, true, false, eligible, || true));
    }

    #[test]
    fn pending_request_survives_rebind_and_can_only_be_taken_once() {
        let request = Request::default();
        assert!(!request.take(0));
        assert!(!request.offer(1, || false));
        assert!(!request.take(1));
        assert!(request.offer(1, || true));
        assert!(!request.offer(2, || unreachable!()));
        assert!(!request.take(2));
        assert!(request.take(1));
        assert!(!request.take(1));
        assert!(request.offer(2, || true));
        assert!(request.take(2));
    }

    #[test]
    fn switching_desktops_forgets_a_missing_release() {
        let mut chord = Chord::default();
        modifier(&mut chord, VK_LWIN, true);
        modifier(&mut chord, VK_LSHIFT, true);
        assert!(chord.consume(VK_S, true, false, eligible, || true));
        modifier(&mut chord, VK_RCONTROL, true);
        CHORD.set(chord);
        // SAFETY: this callback ignores its arguments and uses only this TLS.
        unsafe { desktop_changed(null_mut(), 0, null_mut(), 0, 0, 0, 0) };
        let mut resumed = CHORD.get();
        assert!(!resumed.consume(VK_S, true, false, eligible, || unreachable!()));
        assert!(!resumed.consume(VK_S, false, false, eligible, || unreachable!()));
        modifier(&mut resumed, VK_LWIN, true);
        modifier(&mut resumed, VK_LSHIFT, true);
        assert!(resumed.consume(VK_S, true, false, eligible, || true));
    }

    #[test]
    fn injected_release_cannot_hide_a_held_extra_modifier() {
        for extra in [VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU] {
            let mut chord = Chord::default();
            modifier(&mut chord, VK_RSHIFT, true);
            modifier(&mut chord, VK_LWIN, true);
            modifier(&mut chord, extra, true);
            // The async state now reports only Win and Shift. Physical Ctrl
            // or Alt is still down, so S and its entire repeat must pass.
            assert!(!chord.consume(extra, false, true, eligible, || unreachable!()));
            assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
            modifier(&mut chord, extra, false);
            assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
            assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
            assert!(chord.consume(VK_S, true, false, eligible, || true));
        }
    }

    #[test]
    fn extra_modifier_sides_are_independent_and_unrelated_input_passes() {
        for (left, right) in [(VK_LCONTROL, VK_RCONTROL), (VK_LMENU, VK_RMENU)] {
            let mut chord = Chord::default();
            modifier(&mut chord, VK_LWIN, true);
            modifier(&mut chord, VK_RSHIFT, true);
            modifier(&mut chord, left, true);
            modifier(&mut chord, right, true);
            modifier(&mut chord, left, false);
            assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
            assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
            modifier(&mut chord, right, false);
            assert!(!chord.consume(left, true, true, eligible, || unreachable!()));
            assert!(chord.consume(VK_S, true, false, eligible, || true));
            for key in [VK_R, VK_SNAPSHOT, VK_F8, VK_ESCAPE] {
                for down in [true, false] {
                    modifier(&mut chord, key, down);
                }
            }
            assert!(chord.consume(VK_S, false, false, eligible, || unreachable!()));
        }
    }

    #[test]
    fn failed_post_during_rebind_forwards_both_sequences_and_allows_retry() {
        let request = Request::default();
        let mut old = Chord::default();
        let mut new = Chord::default();
        for chord in [&mut old, &mut new] {
            modifier(chord, VK_RWIN, true);
            modifier(chord, VK_LSHIFT, true);
        }
        // Simulate an in-flight post from the retiring hook. Its successor
        // cannot coalesce a press into a wake that may never reach the queue.
        assert!(!old.consume(VK_S, true, false, eligible, || {
            request.offer(1, || {
                assert!(!new.consume(VK_S, true, false, eligible, || {
                    request.offer(2, || unreachable!())
                }));
                false
            })
        }));
        for chord in [&mut old, &mut new] {
            assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
            assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        }
        assert!(new.consume(VK_S, true, false, eligible, || request.offer(2, || true)));
        assert!(!request.take(1));
        assert!(request.take(2));
    }

    #[test]
    fn both_sides_and_orders_consume_only_the_matching_s_sequence() {
        for win in [VK_LWIN, VK_RWIN] {
            for shift in [VK_LSHIFT, VK_RSHIFT] {
                for (first, last) in [(win, shift), (shift, win)] {
                    let mut chord = Chord::default();
                    modifier(&mut chord, first, true);
                    assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
                    assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
                    modifier(&mut chord, last, true);
                    modifier(&mut chord, VK_R, true);
                    assert!(chord.consume(VK_S, true, false, eligible, || true));
                    assert!(chord.consume(VK_S, true, false, eligible, || unreachable!()));
                    modifier(&mut chord, last, false);
                    modifier(&mut chord, first, false);
                    assert!(!chord.consume(VK_S, false, true, eligible, || unreachable!()));
                    assert!(chord.consume(VK_S, true, false, eligible, || unreachable!()));
                    assert!(chord.consume(VK_S, false, false, eligible, || unreachable!()));
                    assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
                }
            }
        }
    }

    #[test]
    fn ignore_injection_stale_modifiers_extra_modifiers_and_typematic_s() {
        let mut chord = Chord::default();
        modifier(&mut chord, VK_LSHIFT, true);
        assert!(!chord.consume(VK_LWIN, true, true, eligible, || unreachable!()));
        assert!(!chord.consume(VK_S, true, false, eligible, || unreachable!()));
        assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        modifier(&mut chord, VK_LWIN, true);
        assert!(!chord.consume(VK_S, true, true, eligible, || unreachable!()));
        for key in [VK_LWIN, VK_LSHIFT] {
            for down in [true, false] {
                assert!(!chord.consume(key, down, true, eligible, || unreachable!()));
            }
        }
        for extra in [VK_MENU, VK_CONTROL, VK_S] {
            assert!(!chord.consume(
                VK_S,
                true,
                false,
                |k| eligible(k) || k == extra,
                || unreachable!()
            ));
            assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        }
        for released in [VK_LWIN, VK_LSHIFT] {
            assert!(!chord.consume(
                VK_S,
                true,
                false,
                |k| eligible(k) && k != released,
                || unreachable!()
            ));
            assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        }
        // A failed post forwards both transitions and does not poison retry.
        assert!(!chord.consume(VK_S, true, false, eligible, || false));
        assert!(!chord.consume(VK_S, false, false, eligible, || unreachable!()));
        assert!(chord.consume(VK_S, true, false, eligible, || true));
    }
}
