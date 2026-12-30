//! --capture opens a draft. Only an explicit --start with an area and
//! a matching pipe handoff skips the form. Neither grants microphone consent.
use kirizen::windows::Desktop;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    pub direct: bool,
    pub rect: Option<[i32; 4]>,
    pub gif: bool,
    pub system: bool,
    pub mic: bool,
    pub autosave: Option<bool>,
}

pub fn command() -> Result<Option<Request>, ()> {
    let args = std::env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| ()))
        .collect::<Result<Vec<_>, _>>()?;
    let request = parse(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
    if request.is_some_and(|r| r.direct) && !start_handoff() {
        return Err(());
    }
    Ok(request)
}

// Prevent a saved command line or shell association alone from initiating
// acquisition. This protocol does not authenticate another same-user process.
fn start_handoff() -> bool {
    use std::{
        io::Read,
        ptr::null_mut,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::{
        Console::{GetStdHandle, STD_INPUT_HANDLE},
        Pipes::PeekNamedPipe,
    };
    let token = b"KirizenStart1\n";
    let mut buffer = [0; 14];
    let deadline = Instant::now() + Duration::from_secs(2);
    // SAFETY: the OS owns stdin for this process. No other thread consumes
    // it. Peek verifies it is a pipe and enough data exists before reading.
    unsafe {
        let pipe = GetStdHandle(STD_INPUT_HANDLE);
        loop {
            let mut available = 0;
            if PeekNamedPipe(pipe, null_mut(), 0, null_mut(), &mut available, null_mut()) == 0
                || Instant::now() >= deadline
            {
                return false;
            }
            if available as usize >= token.len() {
                return available as usize == token.len()
                    && std::io::stdin().read_exact(&mut buffer).is_ok()
                    && &buffer == token;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn parse(args: &[&str]) -> Result<Option<Request>, ()> {
    if args.is_empty() {
        return Ok(None);
    }
    let [
        intent @ ("--capture" | "--start"),
        area,
        format,
        system,
        mic,
        ref extra @ ..,
    ] = *args
    else {
        return Err(());
    };
    let flag = |s: &str| match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(()),
    };
    let autosave = match extra {
        [] => None,
        [s] => Some(flag(s)?),
        _ => return Err(()),
    };
    let (system, mic) = (flag(system)?, flag(mic)?);
    let gif = match format {
        "mp4" => false,
        "gif" if !system && !mic => true,
        _ => return Err(()),
    };
    let direct = intent == "--start";
    let rect = if area == "settings" && !direct {
        None
    } else {
        let mut fields = area.split(',');
        let mut next = || fields.next().ok_or(())?.parse::<i32>().map_err(|_| ());
        let (x, y, w, h) = (next()?, next()?, next()?, next()?);
        if fields.next().is_some() || w <= 0 || h <= 0 {
            return Err(());
        }
        let rect = [
            x,
            y,
            x.checked_add(w).ok_or(())?,
            y.checked_add(h).ok_or(())?,
        ];
        crate::engine::size(rect, if gif { 720 } else { 2160 }, gif).map_err(|_| ())?;
        Some(rect)
    };
    Ok(Some(Request {
        direct,
        rect,
        gif,
        system,
        mic,
        autosave,
    }))
}

pub fn on_screen([l, t, r, b]: [i32; 4], desk: &Desktop) -> bool {
    let (x, y) = desk.origin();
    l >= x
        && t >= y
        && r > l
        && b > t
        && r.abs_diff(x) <= desk.layout().width()
        && b.abs_diff(y) <= desk.layout().height()
        && desk.outputs().iter().any(|o| {
            let [a, c, u, v] = o.bounds;
            a < r && c < b && l < u && t < v
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_start_with_geometry_requests_direct_recording() {
        assert_eq!(parse(&[]), Ok(None));
        let args = ["--capture", "-854,-12,1280,720", "mp4", "1", "1"];
        assert_eq!(
            parse(&args),
            Ok(Some(Request {
                direct: false,
                rect: Some([-854, -12, 426, 708]),
                gif: false,
                system: true,
                mic: true,
                autosave: None
            }))
        );
        assert_eq!(
            parse(&["--capture", "settings", "gif", "0", "0"]),
            Ok(Some(Request {
                direct: false,
                rect: None,
                gif: true,
                system: false,
                mic: false,
                autosave: None
            }))
        );
        assert!(
            parse(&["--start", "-854,-12,1280,720", "gif", "0", "0"])
                .unwrap()
                .unwrap()
                .direct
        );
        for area in [
            "1,1,16",
            "1,1,16,16,",
            "1,1,-1,50",
            "1,0,20,0",
            "1,1,15,20",
            "2147483640,0,50,50",
            "0,0,4096,4096",
            "0,0,8193,16",
        ] {
            assert!(parse(&["--capture", area, "mp4", "0", "0"]).is_err());
        }
        for args in [
            ["--start", "settings", "mp4", "0", "0"],
            ["--capture", "settings", "mp4", "0", "true"],
            ["--capture", "settings", "mp4", "-1", "0"],
            ["--capture", "settings", "gif", "1", "0"],
            ["--capture", "settings", "gif", "0", "1"],
            ["--capture", "settings", "avi", "0", "0"],
        ] {
            assert!(parse(&args).is_err());
        }
        assert!(parse(&["--capture"]).is_err());
        assert_eq!(
            parse(&["--start", "0,0,800,400", "mp4", "0", "0", "1"])
                .unwrap()
                .unwrap()
                .autosave,
            Some(true)
        );
        assert!(parse(&["--start", "0,0,800,400", "mp4", "0", "0", "2"]).is_err());
    }
}
