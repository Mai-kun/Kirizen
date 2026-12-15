//! P1-B only. Run through listener.py, which owns both control and shutdown.
#![windows_subsystem = "windows"]

use std::io::{self, Write};
use std::ptr::null_mut;
use windows_sys::Win32::{
    System::{Performance::QueryPerformanceCounter, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F23, VK_F24},
        WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_APP, WM_HOTKEY},
    },
};

const BIND: u32 = WM_APP + 1;
const CANCEL: u32 = WM_APP + 2;

fn ticks() -> io::Result<i64> {
    let mut value = 0;
    // SAFETY: value is writable for this synchronous call.
    if unsafe { QueryPerformanceCounter(&mut value) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(value)
}

fn unregister(key: u16) -> io::Result<()> {
    // SAFETY: same thread that registered this ID. No HWND is involved.
    if unsafe { UnregisterHotKey(null_mut(), key.into()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn allowed(key: usize) -> bool {
    key == usize::from(VK_F23) || key == usize::from(VK_F24)
}

// Keep the old binding if the proposed replacement is unavailable.
fn bind(current: &mut Option<u16>, request: usize) -> io::Result<(&'static str, i32)> {
    if !allowed(request) {
        return Ok(("invalid", 0));
    }
    let key = request as u16;
    if *current == Some(key) {
        return Ok(("unchanged", 0));
    }
    // SAFETY: null selects this thread's queue. The virtual key doubles as a
    // unique application ID. We release it here on rollback or at shutdown.
    if unsafe { RegisterHotKey(null_mut(), key.into(), MOD_NOREPEAT, key.into()) } == 0 {
        return Ok((
            "unavailable",
            io::Error::last_os_error().raw_os_error().unwrap_or(-1),
        ));
    }
    if let Some(old) = *current
        && let Err(error) = unregister(old)
    {
        unregister(key)?;
        return Err(error);
    }
    *current = Some(key);
    Ok(("bound", key.into()))
}

#[derive(Default)]
struct Action {
    busy: bool,
}

impl Action {
    // An accepted no-op stays busy until CANCEL. There is no pending queue.
    fn activate(&mut self, current: Option<u16>, id: usize, payload: isize) -> &'static str {
        let Some(key) = current else { return "stale" };
        if id != usize::from(key) || payload != (key as isize) << 16 {
            return "stale";
        }
        if self.busy {
            return "busy";
        }
        self.busy = true;
        "accepted"
    }

    fn cancel(&mut self) -> &'static str {
        if std::mem::take(&mut self.busy) {
            "cancelled"
        } else {
            "idle"
        }
    }
}

fn listen(out: &mut impl Write, current: &mut Option<u16>) -> io::Result<()> {
    let mut msg = MSG::default();
    let mut action = Action::default();
    // SAFETY: MSG is live and writable. Create this thread's queue once before
    // publishing its ID so PostThreadMessageW cannot race queue creation.
    let thread = unsafe {
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    writeln!(out, "ready {thread} 0 {}", ticks()?)?;
    loop {
        // SAFETY: the queue belongs to this thread, MSG remains valid, and
        // this experiment owns no windows. No message pointers are dereferenced.
        match unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } {
            -1 => return Err(io::Error::last_os_error()),
            0 => return Ok(()),
            _ => {}
        }
        let received = ticks()?;
        let (event, value) = match msg.message {
            BIND => bind(current, msg.wParam)?,
            CANCEL => (action.cancel(), 0),
            WM_HOTKEY => (
                action.activate(*current, msg.wParam, msg.lParam),
                msg.wParam as i32,
            ),
            _ => continue,
        };
        let processed = ticks()?;
        writeln!(out, "{event} {value} {received} {processed}")?;
    }
}

fn main() -> io::Result<()> {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--probe")) {
        return Err(io::Error::other("run through listener.py"));
    }
    let mut out = io::stdout().lock();
    let mut current = None;
    let result = listen(&mut out, &mut current);
    if let Some(key) = current {
        unregister(key)?;
        writeln!(out, "unregistered {key} 0 {}", ticks()?)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_filter_excludes_invalid_and_reserved_keys() {
        assert!(allowed(usize::from(VK_F23)));
        assert!(allowed(usize::from(VK_F24)));
        for key in [0, 0x2c, 0x41, 0x7b, 0x1_0086] {
            assert!(!allowed(key));
        }
    }

    #[test]
    fn stale_messages_do_not_dispatch_or_queue() {
        let mut action = Action::default();
        let id = usize::from(VK_F24);
        let payload = (VK_F24 as isize) << 16;
        assert_eq!(action.activate(None, id, payload), "stale");
        assert_eq!(action.activate(Some(VK_F23), id, payload), "stale");
        assert_eq!(action.activate(Some(VK_F24), id, payload | 1), "stale");
        assert_eq!(action.activate(Some(VK_F24), id, payload), "accepted");
        assert_eq!(action.activate(Some(VK_F24), id, payload), "busy");
        assert_eq!(action.cancel(), "cancelled");
        assert_eq!(action.cancel(), "idle");
        assert_eq!(action.activate(Some(VK_F24), id, payload), "accepted");
    }
}
