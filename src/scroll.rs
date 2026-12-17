//! Manual vertical scrolling of one visible, stationary rectangle. No wheel
//! injection or continuous capture. Each extra frame requires a hotkey.
use kirizen::{
    image::{Layout, MAX_LIVE_BYTES, OwnedImage, Rect},
    locale::{Message, tr},
    windows::{self, Desktop},
};
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WAIT_FAILED, WAIT_TIMEOUT},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmFlush, DwmGetWindowAttribute},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const MAX_FRAMES: usize = 32;
const LIMIT: Duration = Duration::from_secs(120);
const TOO_LARGE: Message = (
    "Scrolling capture exceeded the image or frame limit. Try a smaller area.",
    "Превышен лимит размера или числа кадров. Выберите меньшую область.",
);
const TARGET: Message = (
    "Keep the selection inside one visible window. Do not cover, move or resize it.",
    "Выберите область внутри одного видимого окна. Не перекрывайте его, не перемещайте и не меняйте размер.",
);
const FAILURE: Message = (
    "Scrolling capture stopped. Check the display configuration and try again.",
    "Снимок с прокруткой прерван. Проверьте конфигурацию экранов и повторите попытку.",
);
const TIMEOUT: Message = (
    "The 2-minute scrolling session expired. No image was saved.",
    "Две минуты на прокрутку истекли. Снимок не сохранён.",
);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    window: HWND,
    pid: u32,
    thread: u32,
    bounds: [i32; 4],
}

struct Lookup {
    area: [i32; 4],
    found: Option<Target>,
}

// Only the first intersecting top-level window in Z order may own the
// selection. Reject even partial overlap by another rectangle. This is
// conservative for non-rectangular, transparent and borderless surfaces.
unsafe extern "system" fn inspect(hwnd: HWND, data: LPARAM) -> i32 {
    // SAFETY: EnumWindows borrows one live stack-local Lookup synchronously.
    // Query only borrowed window handles. No target receives a message or
    // contributes private data. All output pointers refer to local storage.
    unsafe {
        let search = &mut *(data as *mut Lookup);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return 0;
        }
        let [l, t, right, bottom] = search.area;
        if r.left >= right || r.right <= l || r.top >= bottom || r.bottom <= t {
            return 1;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            std::ptr::from_mut(&mut cloaked).cast(),
            size_of::<u32>() as u32,
        ) < 0
        {
            return 0;
        }
        if cloaked != 0 {
            return 1;
        }
        if hwnd == GetShellWindow()
            || r.left > l
            || r.top > t
            || r.right < right
            || r.bottom < bottom
        {
            return 0;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(hwnd, &mut pid);
        if thread != 0 && pid != 0 && pid != std::process::id() {
            search.found = Some(Target {
                window: hwnd,
                pid,
                thread,
                bounds: [r.left, r.top, r.right, r.bottom],
            });
        }
        0
    }
}

fn target(area: [i32; 4]) -> Result<Target, &'static str> {
    let mut lookup = Lookup { area, found: None };
    // SAFETY: inspect only borrows lookup for the duration of enumeration.
    // Callback termination and enumeration failure both require a result.
    unsafe {
        EnumWindows(Some(inspect), std::ptr::from_mut(&mut lookup) as LPARAM);
    }
    lookup.found.ok_or_else(|| tr(TARGET))
}

fn area(source: &Desktop, rect: Rect) -> Result<[i32; 4], &'static str> {
    let [l, t, r, b] = rect.bounds();
    let layout = source.layout();
    let crop = Layout::packed(r - l, b - t).map_err(|_| tr(TOO_LARGE))?;
    // The full capture, one frame and the accumulated 64 MiB image can
    // overlap. Drop the full capture before allocating the stitched result.
    if r > layout.width()
        || b > layout.height()
        || crop.width().max(crop.height()) > 16384
        || crop.byte_len() > 64 << 20
        || layout.byte_len() > MAX_LIVE_BYTES - (64 << 20) - crop.byte_len()
    {
        return Err(tr(TOO_LARGE));
    }
    let (x, y) = source.origin();
    let add = |coord: i32, offset: u32| {
        coord
            .checked_add(offset as i32)
            .ok_or_else(|| tr(TOO_LARGE))
    };
    Ok([add(x, l)?, add(y, t)?, add(x, r)?, add(y, b)?])
}

fn flush() -> Result<(), &'static str> {
    // SAFETY: DwmFlush takes no pointers. This is a compositor barrier,
    // not proof that animations have settled or the screen cannot change.
    if unsafe { DwmFlush() } < 0 {
        Err(tr(FAILURE))
    } else {
        Ok(())
    }
}

fn acquire(
    source: &Desktop,
    rect: Rect,
    bounds: [i32; 4],
    selected: Target,
) -> Result<OwnedImage, &'static str> {
    if target(bounds)? != selected {
        return Err(tr(TARGET));
    }
    if windows::discover().as_ref() != Ok(source) {
        return Err(tr(FAILURE));
    }
    let frozen = windows::capture().map_err(|_| tr(FAILURE))?;
    if frozen.source() != source || target(bounds)? != selected {
        return Err(tr(TARGET));
    }
    let out = frozen.view().crop(rect).map_err(|_| tr(TOO_LARGE))?;
    frozen.close().map_err(|_| tr(FAILURE))?;
    Ok(out)
}

const MODS: u32 = MOD_ALT | MOD_CONTROL;
const KEYS: [u16; 3] = [VK_F5, VK_F6, VK_F7];
struct Shortcuts(usize);

impl Shortcuts {
    fn new() -> Result<Self, &'static str> {
        let mut active = Self(0);
        for key in KEYS {
            // SAFETY: register only on this thread. Count a binding after
            // success so partial failure releases exactly our reservations.
            if unsafe {
                RegisterHotKey(
                    null_mut(),
                    i32::from(key),
                    MODS | MOD_NOREPEAT,
                    u32::from(key),
                )
            } == 0
            {
                return Err(tr((
                    "Ctrl+Alt+F5, F6 or F7 is already in use. Close the conflicting shortcut before scrolling.",
                    "Ctrl+Alt+F5, F6 или F7 уже используется. Освободите сочетание перед прокруткой.",
                )));
            }
            active.0 += 1;
        }
        Ok(active)
    }
}
impl Drop for Shortcuts {
    fn drop(&mut self) {
        for &key in &KEYS[..self.0] {
            // SAFETY: these IDs are private to the current worker thread.
            unsafe {
                UnregisterHotKey(null_mut(), i32::from(key));
            }
        }
    }
}

fn wait(until: Instant) -> Result<u16, &'static str> {
    loop {
        let remain = until.saturating_duration_since(Instant::now()).as_millis() as u32;
        if remain == 0 {
            return Err(tr(TIMEOUT));
        }
        // SAFETY: wait on the current thread's queue only, with no object
        // handles. Dispatch other windows' unchanged messages normally.
        unsafe {
            match MsgWaitForMultipleObjectsEx(0, null(), remain, QS_ALLINPUT, MWMO_INPUTAVAILABLE) {
                WAIT_TIMEOUT => return Err(tr(TIMEOUT)),
                WAIT_FAILED => return Err(tr(FAILURE)),
                _ => {}
            }
            let mut msg = MSG::default();
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                continue;
            }
            if msg.message == WM_QUIT {
                return Ok(VK_F5);
            }
            if msg.message == WM_HOTKEY && msg.hwnd.is_null() {
                let key = msg.wParam as u16;
                if KEYS.contains(&key) && msg.lParam == ((key as isize) << 16 | MODS as isize) {
                    return Ok(key);
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
}

pub fn run(source: &Desktop, rect: Rect) -> Result<Option<OwnedImage>, &'static str> {
    let bounds = area(source, rect)?;
    let _shortcuts = Shortcuts::new()?;
    flush()?;
    let selected = target(bounds)?;
    let mut image = acquire(source, rect, bounds, selected)?;
    let help:Vec<_>=tr((
        "First frame captured. Scroll down manually by less than half the selected height. Keep the area visible and wait for motion to stop. Exclude fixed headers and scrollbars.\n\nCtrl+Alt+F6   Add visible frame\nCtrl+Alt+F7   Finish in editor\nCtrl+Alt+F5   Cancel\n\n32 frames or 2 minutes. An unchanged frame ends capture. Review the joins before saving.",
        "Первый кадр снят. Прокручивайте вниз вручную менее чем на половину высоты области. Не закрывайте область и дождитесь остановки движения. Исключите неподвижные заголовки и полосы прокрутки.\n\nCtrl+Alt+F6   Добавить видимый кадр\nCtrl+Alt+F7   Открыть результат в редакторе\nCtrl+Alt+F5   Отменить\n\nДо 32 кадров или 2 минут. Повтор кадра завершит съёмку. Проверьте стыки перед сохранением."
    )).encode_utf16().chain([0]).collect();
    // SAFETY: the UTF-16 prompt stays live for this modal call. Capture
    // resumes only on explicit input after the prompt disappears.
    match unsafe {
        MessageBoxW(
            null_mut(),
            help.as_ptr(),
            w!("Kirizen"),
            MB_OKCANCEL | MB_TOPMOST | MB_ICONINFORMATION,
        )
    } {
        IDOK => {}
        IDCANCEL => return Ok(None),
        _ => return Err(tr(FAILURE)),
    }
    let until = Instant::now() + LIMIT;
    let mut frames = 1;
    while frames < MAX_FRAMES {
        match wait(until)? {
            VK_F5 => return Ok(None),
            VK_F7 => break,
            VK_F6 => {
                flush()?;
                let next = acquire(source, rect, bounds, selected)?;
                let added=crate::stitch::append(&mut image,next.view()).map_err(|_|tr((
                    "Unable to join frames safely. Use a smaller area, less scrolling and stationary content.",
                    "Не удалось надёжно совместить кадры. Уменьшите область и шаг прокрутки, исключите анимацию."
                )))?;
                if Instant::now() >= until {
                    return Err(tr(TIMEOUT));
                }
                if !added {
                    break;
                }
                frames += 1;
            }
            _ => unreachable!(),
        }
    }
    if frames < 2 {
        return Err(tr((
            "No new rows detected. Scroll before adding a frame.",
            "Нет новых строк. Прокрутите содержимое перед добавлением кадра.",
        )));
    }
    Ok(Some(image))
}
