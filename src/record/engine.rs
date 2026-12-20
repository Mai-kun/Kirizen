//! A single acquisition thread owns DXGI and WASAPI. Only complete owned
//! samples cross to the encoder. Neither COM apartment lends out interfaces.
use crate::{animation, audio, desktop, mp4};
use kirizen::{
    locale::tr,
    windows::{Desktop, discover},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, Ordering::Relaxed},
        mpsc::{self, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

pub const STOP: u8 = 2;
pub const PAUSE: u8 = 1;
pub const PAUSED: u8 = 3;
#[derive(Default)]
pub struct Control {
    pub mode: AtomicU8,
    pub publish: AtomicU8,
    pub millis: AtomicU64,
    pub dropped: AtomicU64,
    pub queued: AtomicU64,
    // Set only after post-gain PCM from each enabled endpoint reaches the mixer.
    pub signal: AtomicU8,
}
pub struct Plan {
    pub desktop: Desktop,
    pub rect: [i32; 4],
    pub cursor: bool,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub hardware: bool,
    pub system: Option<(String, u8)>,
    pub mic: Option<(String, u8)>,
    pub gif: bool,
    pub palette: bool,
    pub seconds: u32,
    pub path: PathBuf,
    #[cfg(feature = "timing")]
    pub pattern: bool,
    #[cfg(feature = "timing")]
    pub check_scene: bool,
}
fn bounds() -> String {
    tr((
        "Recording size or duration is unsupported.",
        "Недопустимый размер или длительность записи.",
    ))
    .into()
}
fn changed() -> String {
    tr((
        "Display configuration changed. Start again.",
        "Экраны изменились. Начните заново.",
    ))
    .into()
}
fn slow() -> String {
    tr((
        "Encoder or storage stalled. Check the incomplete recording.",
        "Кодирование или запись остановились. Проверьте незавершённый файл.",
    ))
    .into()
}
pub fn size(rect: [i32; 4], limit: u32, gif: bool) -> Result<(u32, u32), String> {
    let [x, y, r, b] = rect;
    let w = r.checked_sub(x).filter(|v| *v > 0).ok_or_else(bounds)? as u32;
    let h = b.checked_sub(y).filter(|v| *v > 0).ok_or_else(bounds)? as u32;
    if w > 8192 || h > 8192 || w * h > 8_847_360 {
        return Err(bounds());
    }
    let factor = (if gif { 1280.0 } else { 4096.0_f64 } / w as f64)
        .min(limit as f64 / h as f64)
        .min(1.0);
    let align = if gif { 1 } else { 2 };
    let fit = |v: u32| ((v as f64 * factor).round() as u32) / align * align;
    let (w, h) = (fit(w), fit(h));
    if w < 16 || h < 16 || h > if gif { 720 } else { 2160 } {
        return Err(bounds());
    }
    Ok((w, h))
}

pub struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Apartment {
    pub fn start() -> Result<Self, String> {
        use windows::Win32::System::Com::*;
        // SAFETY: this thread alone balances its successful MTA initialization.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: private thread-local guard scoped around all dependent objects.
        unsafe { windows::Win32::System::Com::CoUninitialize() }
    }
}
struct Packet {
    pixels: Vec<u8>,
    audio: Vec<i16>,
    start: i64,
    end: i64,
}
enum Message {
    Frame(Packet),
    End,
}
#[derive(Default, Debug)]
pub struct Stats {
    pub samples: u64,
    pub duplicate: u64,
    pub dropped: u64,
    pub init_ms: u128,
    pub finalize_ms: u128,
    pub duration_ms: u64,
    pub intervals: Vec<u32>,
    pub peak_queue: u64,
    pub source_peaks: [u16; 2],
    pub packets: [u64; 2],
    pub mix_peak: u16,
}

// Below approximately -60 dBFS we cannot certify a usable recording.
// Preserve the finalized staging file for the user rather than claiming success.
const MIN_SIGNAL: u16 = 32;
fn check_audio(
    requested: [bool; 2],
    peaks: [u16; 2],
    packets: [u64; 2],
    combined: u16,
) -> Result<(), String> {
    for (i, enabled) in requested.into_iter().enumerate() {
        if enabled && (packets[i] == 0 || peaks[i] < MIN_SIGNAL) {
            let label = if i == 0 {
                tr(("System audio", "Системный звук"))
            } else {
                tr(("Microphone", "Микрофон"))
            };
            let detail = if packets[i] == 0 {
                tr((
                    "No packets received. Check the device.",
                    "Нет аудиопакетов. Проверьте устройство.",
                ))
            } else {
                tr((
                    "No audible signal. Check the device and volume.",
                    "Нет слышимого сигнала. Проверьте устройство и громкость.",
                ))
            };
            return Err(format!("{label} · {detail}"));
        }
    }
    if requested.contains(&true) && combined < MIN_SIGNAL {
        return Err(tr((
            "Silent mix. Check audio sources.",
            "Тишина после микширования. Проверьте источники.",
        ))
        .into());
    }
    Ok(())
}

fn encode(
    p: &Plan,
    rx: mpsc::Receiver<Message>,
    c: &Control,
    ready: mpsc::Sender<()>,
) -> Result<u128, String> {
    let _apt = Apartment::start()?;
    let (w, h) = (p.width, p.height);
    let mut video = None;
    let mut gif = None;
    let stage = crate::file::Stage::new(&p.path, p.gif)?;
    stage.check()?;
    if p.gif {
        gif = Some(animation::Animation::open(stage.path(), w, h, p.palette)?)
    } else {
        video = Some(mp4::Mp4::open(
            stage.path(),
            w,
            h,
            p.fps,
            p.bitrate,
            p.system.is_some() || p.mic.is_some(),
            p.hardware,
        )?)
    }
    ready.send(()).map_err(|_| slow())?;
    let mut next = 0;
    loop {
        match rx.recv().map_err(|_| slow())? {
            Message::End => break,
            Message::Frame(pkt) => {
                c.queued.fetch_sub(1, Relaxed);
                if pkt.start >= next {
                    stage.check()?;
                    next = pkt.start + 10_000_000;
                }
                if let Some(v) = video.as_mut() {
                    v.video(&pkt.pixels, pkt.start, pkt.end - pkt.start)?;
                    if !pkt.audio.is_empty() {
                        v.audio(&pkt.audio, pkt.start)?
                    }
                }
                if let Some(g) = gif.as_mut() {
                    g.frame(&pkt.pixels, pkt.start, pkt.end)?
                }
            }
        }
    }
    let end = Instant::now();
    if let Some(v) = video {
        v.finish()?
    }
    if let Some(g) = gif {
        g.finish()?
    }
    if c.publish.compare_exchange(0, 1, Relaxed, Relaxed).is_err() {
        return Err(slow());
    }
    stage.publish()?;
    Ok(end.elapsed().as_millis())
}
fn scaled(src: &[u8], w: usize, h: usize, ow: usize, oh: usize) -> Vec<u8> {
    if (w, h) == (ow, oh) {
        return src.to_vec();
    }
    let mut out = vec![0; ow * oh * 4];
    for y in 0..oh {
        let row = (y * 2 + 1) * h / (oh * 2) * w;
        for x in 0..ow {
            let offset = 4 * (row + (x * 2 + 1) * w / (ow * 2));
            let i = 4 * (y * ow + x);
            out[i..i + 4].copy_from_slice(&src[offset..offset + 4]);
        }
    }
    out
}
fn tick(n: u64, fps: u32) -> i64 {
    (n * 10_000_000 / fps as u64) as i64
}
// Only retain verified blocks of our reference tone. 48 samples per
// cycle at 48 kHz. Reject extraneous energy before crossing the queue.
#[cfg(all(test, feature = "timing"))]
pub(crate) fn validate_test_audio(pcm: &[i16]) -> Result<(), String> {
    if pcm.iter().any(|s| s.unsigned_abs() > 600) || !pcm.len().is_multiple_of(2) {
        return Err("invalid PCM".into());
    }
    // Reference samples satisfy this second-order recurrence at every
    // phase, including partial cycles. Allow quantization and 5 ms fades.
    let a = 2. * (std::f64::consts::TAU / 48.).cos();
    for window in pcm.windows(5) {
        // Stereo interleaving places consecutive same-channel samples two apart.
        if (f64::from(window[4]) - a * f64::from(window[2]) + f64::from(window[0])).abs() > 10. {
            return Err("Unexpected loopback signal".into());
        }
    }
    Ok(())
}

fn acquire(p: &Plan, c: &Control, tx: mpsc::SyncSender<Message>) -> Result<Stats, String> {
    let start = Instant::now();
    let _apt = Apartment::start()?;
    let mut stats = Stats::default();
    let [l, t, r, b] = p.rect;
    let (w, h) = ((r - l) as usize, (b - t) as usize);
    let mut raw = vec![0; w * h * 4];
    #[cfg(feature = "timing")]
    let pattern = p.pattern;
    #[cfg(not(feature = "timing"))]
    let pattern = false;
    let mut grab = None;
    let mut n = 0;
    let fps = p.fps;
    let max = u64::from(p.seconds) * u64::from(fps);
    let mut topology = Instant::now();
    let mut previous = None;
    let mut mix = None;
    #[cfg(all(test, feature = "timing"))]
    let loop_test = pattern
        && std::env::var("KIRIZEN_SAMPLE").is_ok_and(|s| s.split(',').nth(4) == Some("loopback"));
    #[cfg(not(all(test, feature = "timing")))]
    let loop_test = false;
    #[cfg(all(test, feature = "timing"))]
    let missing_test = pattern
        && std::env::var("KIRIZEN_SAMPLE").is_ok_and(|s| s.split(',').nth(4) == Some("silent"));
    #[cfg(not(all(test, feature = "timing")))]
    let missing_test = false;
    #[cfg(all(test, feature = "timing"))]
    let mut playback: Option<crate::loop_fixture::Playback> = None;
    #[cfg(all(test, feature = "timing"))]
    let mut pinned = None;
    let mut totals = [0u64; 2];
    let mut last = None;
    let mut audio = Vec::new();
    let mut held = None;
    let mut retained = None;
    while n < max && c.mode.load(Relaxed) != STOP {
        if matches!(c.mode.load(Relaxed), PAUSE | PAUSED) {
            grab = None;
            mix = None;
            totals = stats.packets;
            c.signal.store(0, Relaxed);
            #[cfg(all(test, feature = "timing"))]
            {
                playback = None;
            }
            previous = None;
            last = None;
            let _ = c.mode.compare_exchange(PAUSE, PAUSED, Relaxed, Relaxed);
            thread::sleep(Duration::from_millis(25));
            continue;
        }
        if topology.elapsed() >= Duration::from_secs(1) {
            if discover().map_err(|_| changed())? != p.desktop {
                return Err(changed());
            }
            topology = Instant::now();
        }
        if !pattern && grab.is_none() {
            grab = Some(desktop::Grabber::new(&p.desktop, p.rect, p.cursor)?);
        }
        let reused = match &mut grab {
            Some(g) => !g.read(&mut raw)?,
            None => false,
        };
        if reused {
            stats.duplicate += 1;
        }
        #[cfg(feature = "timing")]
        // Unchanged frames are byte copies of the validated private cache.
        // On changes check each pixel before retaining any sample. Test fixture
        // motion is a 48px stripe whose red component is exactly 32 brighter.
        if p.check_scene && (!reused || n == 0) {
            for (y, row) in raw.chunks_exact(4 * w).enumerate() {
                for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                    let red = ((x >> 8) + 17 * (y >> 8) + 37) as u8;
                    if pixel[0] != x as u8
                        || pixel[1] != y as u8
                        || !matches!(pixel[2].wrapping_sub(red), 0 | 32)
                    {
                        return Err("Fixture mismatch".to_owned());
                    }
                }
            }
        }
        #[cfg(feature = "timing")]
        if pattern {
            raw.fill(if n % (fps as u64) < 3 { 235 } else { 20 });
            let x = (n * 5 % w as u64) as usize;
            for row in raw.chunks_exact_mut(w * 4) {
                row[x * 4..x * 4 + 4].fill(170)
            }
        }
        if c.mode.load(Relaxed) != 0 {
            continue;
        }
        #[cfg(all(test, feature = "timing"))]
        if loop_test && mix.is_none() {
            if p.mic.is_some() || p.gif || p.seconds > 10 {
                return Err(bounds());
            }
            let offset = (n % u64::from(fps)) as u32 * (48000 / fps);
            let (tone, opened) = crate::loop_fixture::start(pinned.as_deref(), offset)?;
            pinned = Some(tone.id.clone());
            mix = Some(opened);
            playback = Some(tone);
        }
        if mix.is_none() && !pattern && (p.system.is_some() || p.mic.is_some()) {
            mix = Some(audio::Mix::start(
                p.system.as_ref().map(|(s, v)| (s.as_str(), *v)),
                p.mic.as_ref().map(|(s, v)| (s.as_str(), *v)),
            )?);
        }
        if c.mode.load(Relaxed) != 0 {
            continue;
        }
        if n == 0 {
            stats.init_ms = start.elapsed().as_millis()
        }
        let now = Instant::now();
        if let Some(prev) = last.replace(now)
            && stats.intervals.len() < 3600
        {
            stats
                .intervals
                .push(now.duration_since(prev).as_micros() as u32)
        }
        let (base, epoch) = *previous.get_or_insert((n, now));
        let elapsed = epoch.elapsed().as_nanos() * fps as u128 / 1_000_000_000;
        let next = (base + elapsed as u64 + 1).max(n + 1).min(max);
        if next - n > fps as u64 / 2 + 1 {
            return Err(slow());
        }
        let pixels = retained
            .take()
            .unwrap_or_else(|| scaled(&raw, w, h, p.width as usize, p.height as usize));
        let deadline = epoch + Duration::from_nanos((next - base) * 1_000_000_000 / fps as u64);
        while c.mode.load(Relaxed) == 0 && Instant::now() < deadline {
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(12)),
            );
        }
        if c.mode.load(Relaxed) != 0 {
            if held.is_some() {
                retained = Some(pixels)
            }
            continue;
        }
        let count = (next - n) as usize * 48000 / fps as usize;
        if let Some(m) = mix.as_mut() {
            let pcm = m.read(count)?;
            #[cfg(all(test, feature = "timing"))]
            if let Some(tone) = playback.as_ref() {
                tone.check(&m.loop_id()?)?;
                validate_test_audio(&pcm)?;
            }
            for (i, peak) in m.peaks().into_iter().enumerate() {
                stats.packets[i] = totals[i] + m.packets()[i];
                stats.source_peaks[i] = stats.source_peaks[i].max(peak);
                if peak >= MIN_SIGNAL {
                    c.signal.fetch_or(1 << i, Relaxed);
                }
            }
            stats.mix_peak = stats.mix_peak.max(
                pcm.iter()
                    .map(|s| s.unsigned_abs())
                    .max()
                    .unwrap_or_default(),
            );
            audio.extend(pcm);
        }
        #[cfg(feature = "timing")]
        if pattern && !loop_test && p.system.is_some() {
            for i in 0..count {
                let sample =
                    if !missing_test && (n as usize * (48000 / fps as usize) + i) % 48000 < 800 {
                        if i % 48 < 24 { 9000 } else { -9000 }
                    } else {
                        0
                    };
                audio.extend([sample, sample]);
            }
        }
        let from = *held.get_or_insert(n);
        if next - from > fps as u64 {
            return Err(slow());
        }
        let frame = Message::Frame(Packet {
            pixels,
            audio: std::mem::take(&mut audio),
            start: tick(from, fps),
            end: tick(next, fps),
        });
        let q = c.queued.fetch_add(1, Relaxed) + 1;
        match tx.try_send(frame) {
            Ok(()) => {
                stats.samples += 1;
                stats.peak_queue = stats.peak_queue.max(q);
                held = None;
            }
            Err(TrySendError::Full(Message::Frame(pkt))) => {
                c.queued.fetch_sub(1, Relaxed);
                retained = Some(pkt.pixels);
                audio = pkt.audio;
            }
            Err(_) => return Err(slow()),
        }
        n = next;
        stats.dropped = n - stats.samples;
        c.dropped.store(stats.dropped, Relaxed);
        c.millis.store(n * 1000 / fps as u64, Relaxed);
    }
    drop(mix);
    #[cfg(all(test, feature = "timing"))]
    drop(playback);
    drop(grab);
    if let (Some(from), Some(pixels)) = (held, retained) {
        c.queued.fetch_add(1, Relaxed);
        drain(
            &tx,
            Message::Frame(Packet {
                pixels,
                audio,
                start: tick(from, fps),
                end: tick(n, fps),
            }),
        )?;
        stats.samples += 1;
        stats.dropped -= 1;
    }
    if stats.samples == 0 {
        return Err(slow());
    }
    stats.duration_ms = c.millis.load(Relaxed);
    let quality = if !pattern || loop_test || missing_test {
        check_audio(
            [p.system.is_some(), p.mic.is_some()],
            stats.source_peaks,
            stats.packets,
            stats.mix_peak,
        )
    } else {
        Ok(())
    };
    if quality.is_err() {
        c.publish.store(3, Relaxed);
    }
    drain(&tx, Message::End)?;
    quality?;
    Ok(stats)
}
fn drain(tx: &mpsc::SyncSender<Message>, mut msg: Message) -> Result<(), String> {
    let start = Instant::now();
    loop {
        match tx.try_send(msg) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Full(m)) if start.elapsed() < Duration::from_secs(3) => msg = m,
            _ => return Err(slow()),
        }
        thread::sleep(Duration::from_millis(10));
    }
}
pub fn run(p: Plan, c: Arc<Control>) -> Result<Stats, String> {
    let valid = if p.gif {
        matches!(p.fps, 5 | 10 | 15)
            && p.seconds <= 30
            && p.system.is_none()
            && p.mic.is_none()
            && p.width <= 1280
            && p.height <= 720
    } else {
        matches!(p.fps, 30 | 60)
            && p.width <= 4096
            && p.height <= 2160
            && p.seconds <= 7200
            && p.width.is_multiple_of(2)
            && p.height.is_multiple_of(2)
    };
    if !valid || p.width < 16 || p.height < 16 || p.seconds == 0 {
        return Err(bounds());
    }
    size(p.rect, 2160, false)?;
    let p = Arc::new(p);
    let (tx, rx) = mpsc::sync_channel(3);
    let (done, result) = mpsc::channel();
    let shared = p.clone();
    let counter = c.clone();
    let (ready, go) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(encode(&shared, rx, &counter, ready));
    });
    let stats = if go.recv_timeout(Duration::from_secs(10)).is_ok() {
        acquire(&p, &c, tx)
    } else {
        drop(tx);
        Err(slow())
    };
    let elapsed = match result.recv_timeout(Duration::from_secs(20)) {
        Ok(value) => value,
        Err(_) if c.publish.compare_exchange(0, 2, Relaxed, Relaxed) != Err(1) => {
            return Err(slow());
        }
        Err(_) => result.recv().map_err(|_| slow())?,
    };
    match (stats, elapsed) {
        (Ok(s), Ok(finalize_ms)) => Ok(Stats { finalize_ms, ..s }),
        (Err(e), _) if e != slow() => Err(e),
        (_, Err(e)) | (Err(e), _) => Err(e),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drain_after_full_queue() {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.try_send(Message::End).unwrap();
        let reader = thread::spawn(move || {
            thread::sleep(Duration::from_millis(25));
            rx.recv().unwrap();
            rx.recv().unwrap()
        });
        drain(&tx, Message::End).unwrap();
        assert!(matches!(reader.join().unwrap(), Message::End));
    }
    #[test]
    fn signed_geometry() {
        assert_eq!(
            size([-1920, 0, 1920, 1080], 720, false).unwrap(),
            (2560, 720)
        );
        assert!(size([5, 1, 1, 2], 720, false).is_err());
        assert!(size([i32::MIN, 0, i32::MAX, 10], 720, true).is_err())
    }
    #[test]
    fn fail_when_requested_source_is_missing_silent_or_cancelled() {
        assert!(check_audio([false, false], [0, 0], [0, 0], 0).is_ok());
        assert!(check_audio([true, false], [1024, 0], [1, 0], 1024).is_ok());
        assert!(check_audio([true, false], [0, 0], [0, 0], 0).is_err());
        assert!(check_audio([false, true], [0, 1], [0, 100], 1).is_err());
        assert!(check_audio([true, true], [100, 0], [1, 1], 100).is_err());
        assert!(check_audio([true, true], [100, 100], [1, 1], 0).is_err());
    }
    #[test]
    fn clock() {
        for rate in [5, 10, 15, 30, 60] {
            assert_eq!(tick(3600 * rate as u64, rate), 36_000_000_000);
            assert!(tick(7, rate) > tick(6, rate))
        }
    }
    #[test]
    fn sample_centers() {
        assert_eq!(scaled(&[1, 1, 1, 1, 3, 3, 3, 3], 2, 1, 1, 1), [3; 4])
    }
}
