//! Test-only worker timestamps. Keep I/O out of the measured path.
#[cfg(not(feature = "timing"))]
pub(super) fn mark(_: &'static str) {}

#[cfg(feature = "timing")]
pub(super) fn mark(name: &'static str) {
    record(name, tick());
}

#[cfg(feature = "timing")]
fn tick() -> i64 {
    use windows_sys::Win32::System::Performance::QueryPerformanceCounter;

    let mut tick = 0;
    // SAFETY: QPC writes to a single live aligned output on this thread.
    unsafe { QueryPerformanceCounter(&mut tick) };
    tick
}

// Keep the longest inclusive callback per type during ShowWindow only.
// The intervals may nest. Never sum them or infer input delivery from them.
#[cfg(feature = "timing")]
pub(super) mod show {
    use std::cell::Cell;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const TYPES: &[(u32, &str, &str)] = &[
        (WM_SHOWWINDOW, "show_window_in", "show_window_out"),
        (WM_WINDOWPOSCHANGING, "pos_changing_in", "pos_changing_out"),
        (WM_WINDOWPOSCHANGED, "pos_changed_in", "pos_changed_out"),
        (WM_NCCALCSIZE, "nc_size_in", "nc_size_out"),
        (WM_NCPAINT, "nc_paint_in", "nc_paint_out"),
        (WM_ACTIVATEAPP, "activate_app_in", "activate_app_out"),
        (WM_NCACTIVATE, "nc_activate_in", "nc_activate_out"),
        (WM_ACTIVATE, "activate_in", "activate_out"),
        (WM_SETFOCUS, "set_focus_in", "set_focus_out"),
        (WM_IME_SETCONTEXT, "ime_context_in", "ime_context_out"),
        (WM_IME_NOTIFY, "ime_notify_in", "ime_notify_out"),
    ];
    thread_local! {
        pub(crate) static ACTIVE: Cell<bool> = const { Cell::new(false) };
        static SPANS: [Cell<(i64, i64)>; TYPES.len()] =
            const { [const { Cell::new((0, 0)) }; TYPES.len()] };
    }

    // No heap allocation, mutable borrow over a reentrant call, or callback
    // parameters other than the allowlisted message identifier.
    pub(crate) struct Callback(usize, i64);

    pub(crate) fn enter(id: u32) -> Option<Callback> {
        if !ACTIVE.get() {
            return None;
        }
        let index = TYPES.iter().position(|&(msg, _, _)| id == msg)?;
        Some(Callback(index, super::tick()))
    }

    impl Drop for Callback {
        fn drop(&mut self) {
            let end = super::tick();
            SPANS.with(|spans| {
                if let Some(span) = spans.get(self.0) {
                    let (a, b) = span.get();
                    if a == 0 || end.saturating_sub(self.1) > b.saturating_sub(a) {
                        span.set((self.1, end));
                    }
                }
            });
        }
    }

    pub(super) type Spans = [(i64, i64); TYPES.len()];

    pub(super) fn take() -> Spans {
        SPANS.with(|spans| std::array::from_fn(|i| spans[i].take()))
    }

    pub(super) fn restore(saved: Spans) {
        SPANS.with(|spans| {
            for (span, value) in spans.iter().zip(saved) {
                span.set(value);
            }
        });
    }

    pub(super) fn drain(events: &mut Vec<(&'static str, i64)>) {
        for ((a, b), &(_, start, stop)) in take().into_iter().zip(TYPES) {
            if a != 0 {
                events.extend([(start, a), (stop, b)]);
            }
        }
    }

    #[test]
    fn nested_show_messages_are_bounded_and_scoped() {
        assert!(enter(WM_ACTIVATE).is_none());
        ACTIVE.set(true);
        assert!(enter(WM_NULL).is_none());
        {
            let _activation = enter(WM_ACTIVATE).unwrap();
            drop(enter(WM_SETFOCUS));
            drop(enter(WM_SETFOCUS));
        }
        ACTIVE.set(false);
        assert!(enter(WM_SETFOCUS).is_none());
        let mut events = Vec::new();
        drain(&mut events);
        assert_eq!(events.len(), 4);
        let at = |key| events.iter().find(|e| e.0 == key).unwrap().1;
        assert!(at("activate_in") <= at("set_focus_in"));
        assert!(at("set_focus_in") <= at("set_focus_out"));
        assert!(at("set_focus_out") <= at("activate_out"));
        events.clear();
        drain(&mut events);
        assert!(events.is_empty());
    }
}

// Keep stage and callback limits independent even across a thread join.
// The observer waits for exit before draining the pipe.
#[cfg(feature = "timing")]
const STAGES: usize = 56;
#[cfg(feature = "timing")]
thread_local! {
    static EVENTS: std::cell::RefCell<Vec<(&'static str, i64)>> =
        std::cell::RefCell::new(Vec::with_capacity(STAGES + 24));
}

#[cfg(feature = "timing")]
pub(super) struct SelectionTrace {
    events: Vec<(&'static str, i64)>,
    callbacks: show::Spans,
}

#[cfg(feature = "timing")]
impl SelectionTrace {
    pub(super) fn take() -> Self {
        Self {
            events: EVENTS.take(),
            callbacks: show::take(),
        }
    }

    pub(super) fn merge(self) {
        // Exactly one selection popup in the process. Its callback spans
        // are drained alongside the main thread's stages only at exit.
        show::restore(self.callbacks);
        for (name, tick) in self.events {
            record(name, tick);
        }
    }
}

#[cfg(all(test, feature = "timing"))]
#[test]
fn joined_selection_preserves_worker_stages_and_nested_messages() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ACTIVATE, WM_SETFOCUS};

    mark("pixels");
    let trace = std::thread::spawn(|| {
        mark("selection_thread");
        show::ACTIVE.set(true);
        {
            let _activate = show::enter(WM_ACTIVATE).unwrap();
            drop(show::enter(WM_SETFOCUS));
        }
        show::ACTIVE.set(false);
        mark("input_ready");
        SelectionTrace::take()
    })
    .join()
    .unwrap();
    trace.merge();
    mark("selection_joined");
    let mut events = EVENTS.take();
    show::drain(&mut events);
    let order = [
        "pixels",
        "selection_thread",
        "activate_in",
        "set_focus_in",
        "set_focus_out",
        "activate_out",
        "input_ready",
        "selection_joined",
    ];
    assert_eq!(events.len(), order.len());
    let tick = |name| events.iter().find(|e| e.0 == name).unwrap().1;
    assert!(order.windows(2).all(|pair| tick(pair[0]) <= tick(pair[1])));
}

#[cfg(feature = "timing")]
pub(super) fn record(name: &'static str, tick: i64) {
    use std::io::Write;
    EVENTS.with_borrow_mut(|events| {
        if events.len() < STAGES - 1 || name == "exit" {
            events.push((name, tick));
        }
        if name == "exit" {
            show::drain(events);
            events.sort_by_key(|&(_, at)| at);
            let mut out = std::io::stdout().lock();
            for (event, at) in events.drain(..) {
                let _ = writeln!(out, "{event} {at}");
            }
        }
    });
}
