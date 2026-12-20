//! Test-only worker timestamps. Keep I/O out of the measured path.
#[cfg(not(feature = "timing"))]
pub(super) fn mark(_: &'static str) {}

#[cfg(feature = "timing")]
pub(super) fn mark(name: &'static str) {
    use windows_sys::Win32::System::Performance::QueryPerformanceCounter;

    let mut tick = 0;
    // SAFETY: QPC writes to a single live aligned output on this thread.
    unsafe { QueryPerformanceCounter(&mut tick) };
    record(name, tick);
}
#[cfg(feature = "timing")]
pub(super) fn record(name: &'static str, tick: i64) {
    use std::{cell::RefCell, io::Write};
    thread_local! {
        static EVENTS: RefCell<Vec<(&'static str, i64)>> = RefCell::new(Vec::with_capacity(24));
    }
    EVENTS.with_borrow_mut(|events| {
        if events.len() < 23 || name == "exit" {
            events.push((name, tick));
        }
        if name == "exit" {
            let mut out = std::io::stdout().lock();
            for (event, at) in events.drain(..) {
                let _ = writeln!(out, "{event} {at}");
            }
        }
    });
}
