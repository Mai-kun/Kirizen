//! A single acquisition thread owns DXGI and WASAPI. Only complete owned
//! samples cross to the encoder. Neither COM apartment lends out interfaces.
#[cfg(all(test, feature = "timing"))]
use crate::desktop::timeline;
use crate::{animation, audio, desktop, mp4};
use kirizen::{
    locale::tr,
    windows::{Desktop, discover},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, OnceLock,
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
    step: AtomicU8,
    pub recovery: crate::file::Recovery,
    pub encoder: OnceLock<&'static str>,
    pub mode: AtomicU8,
    pub publish: AtomicU8,
    pub millis: AtomicU64,
    pub dropped: AtomicU64,
    pub queued: AtomicU64,
    // Set only after post-gain PCM from each enabled endpoint reaches the mixer.
    pub signal: AtomicU8,
    pub receiving: AtomicU8,
}

// Only the writer advances these diagnostics. Neither thread retains a
// device identity, path or sample in shared status. The phase can race with
// a deadline and is never used to authorize publication.
pub mod step {
    pub const MF_START: u8 = 1;
    pub const OPEN: u8 = 2;
    pub const CREATE: u8 = 3;
    pub const NEGOTIATE: u8 = 4;
    pub const BEGIN: u8 = 5;
    pub const IDENTIFY: u8 = 6;
    pub const WAIT: u8 = 7;
    pub const VIDEO: u8 = 8;
    pub const AUDIO: u8 = 9;
    pub const FINALIZE: u8 = 10;
    pub const PUBLISH: u8 = 11;
}

impl Control {
    pub fn step(&self, step: u8) {
        self.step.store(step, Relaxed);
    }

    fn location(&self) -> &'static str {
        match self.step.load(Relaxed) {
            step::MF_START => "MFStartup",
            step::OPEN => tr(("Open output", "Открытие файла")),
            step::CREATE => "MFCreateSinkWriterFromURL",
            step::NEGOTIATE => tr(("Stream negotiation", "Согласование потоков")),
            step::BEGIN => "BeginWriting",
            step::IDENTIFY => tr(("Encoder identification", "Определение кодировщика")),
            step::WAIT => tr(("Waiting for capture", "Ожидание захвата")),
            step::VIDEO => tr(("Video write", "Запись видео")),
            step::AUDIO => tr(("Audio write", "Запись звука")),
            step::FINALIZE => tr(("Finalization", "Завершение записи")),
            step::PUBLISH => tr(("File publication", "Сохранение файла")),
            _ => tr(("Prepare output", "Подготовка файла")),
        }
    }

    fn timeout(&self, message: (&'static str, &'static str), auto: bool) -> String {
        let earlier = self.publish.swap(2, Relaxed);
        if earlier == 1 {
            // The final no-replace rename has already been submitted. The
            // kernel may still finish it. Never promise a failed or saved file.
            return tr((
                "Saving timed out. Check the destination before trying again.",
                "Сохранение не завершено вовремя. Перед повтором проверьте целевой файл.",
            ))
            .into();
        }
        let mut reason = stall_advice(tr(message).into(), auto);
        reason.push('\n');
        reason.push_str(self.location());
        reason
    }

    pub fn permit_publish(&self) -> bool {
        self.publish
            .compare_exchange(0, 1, Relaxed, Relaxed)
            .is_ok()
    }

    pub fn abort_stalled_job(&self) -> String {
        // A driver may still be inside a synchronous call. Veto late publication
        // before requesting stop. Never terminate a thread or release its handles.
        let warning = self.timeout(
            (
                "Recording is unresponsive. Close this warning to exit the recorder and release devices.",
                "Запись не отвечает. Закройте предупреждение, чтобы выйти из программы записи и освободить устройства.",
            ),
            false,
        );
        self.mode.store(STOP, Relaxed);
        warning
    }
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
    #[cfg(all(feature = "timing", test))]
    pub pattern: bool,
    #[cfg(test)]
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
const START_TIMEOUT: (&str, &str) = (
    "Encoder startup timed out.",
    "Истекло время запуска кодировщика.",
);
const WRITE_TIMEOUT: (&str, &str) = ("Writer timed out.", "Запись не завершена вовремя.");
fn slow() -> String {
    tr((
        "Encoder or storage stalled.",
        "Кодирование или запись остановились.",
    ))
    .into()
}
pub fn size(rect: [i32; 4], limit: u32, gif: bool) -> Result<(u32, u32), String> {
    kirizen::record_geometry::size(rect, limit, gif).ok_or_else(bounds)
}

pub struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Apartment {
    pub fn start() -> Result<Self, String> {
        use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
        // SAFETY: balance this thread's MTA initialization at worker exit.
        // WinRT and COM stay initialized across all capture pool recreations.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: private thread-local guard scoped around all dependent objects.
        unsafe { windows::Win32::System::WinRT::RoUninitialize() }
    }
}
struct Packet {
    pixels: Arc<Vec<u8>>,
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
    #[cfg(all(feature = "timing", test))]
    read_us: u128,
    #[cfg(all(feature = "timing", test))]
    oracle_us: u128,
    #[cfg(all(feature = "timing", test))]
    scale_us: u128,
    #[cfg(all(feature = "timing", test))]
    queue_full: u64,
    #[cfg(all(feature = "timing", test))]
    catchup_candidates: u64,
    #[cfg(all(feature = "timing", test))]
    catchup_attempts: u64,
    #[cfg(all(feature = "timing", test))]
    oracle_crossings: u64,
    pub samples: u64,
    pub acquired: u64,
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
    pub warning: Option<String>,
}

// Keep packet continuity separate from signal level. Never infer a device
// failure from PCM amplitude. Only active 48 kHz media frames advance ages.
#[derive(Default)]
struct Health {
    packets: [u64; 2],
    gap: [usize; 2],
    quiet: [usize; 2],
    peak: [u16; 2],
    mixed: u16,
    frames: usize,
}

impl Health {
    fn observe(
        &mut self,
        frames: usize,
        packets: [u64; 2],
        levels: [u16; 2],
        mixed: u16,
        c: &Control,
    ) {
        let (mut receiving, mut signal) = (0, 0);
        self.frames += frames;
        for i in 0..2 {
            self.gap[i] = if packets[i] > self.packets[i] {
                0
            } else {
                self.gap[i] + frames
            };
            self.quiet[i] = if levels[i] != 0 {
                0
            } else {
                self.quiet[i] + frames
            };
            self.peak[i] = self.peak[i].max(levels[i]);
            if packets[i] > 0 && self.gap[i] < 24000 {
                receiving |= 1 << i;
            }
            if self.peak[i] > 0 && self.quiet[i] < 24000 {
                signal |= 1 << i;
            }
        }
        self.mixed = self.mixed.max(mixed);
        self.packets = packets;
        c.receiving.store(receiving, Relaxed);
        c.signal.store(signal, Relaxed);
    }

    fn lost(&self, requested: [bool; 2]) -> bool {
        (0..2).any(|i| requested[i] && self.gap[i] >= 96_000)
    }

    fn finish(&self, requested: [bool; 2], warning: &mut Option<String>) -> Result<(), String> {
        if self.frames == 0 || !requested.contains(&true) {
            return Ok(());
        }
        for (i, on) in requested.into_iter().enumerate() {
            if !on {
                continue;
            }
            if self.packets[i] == 0 || self.gap[i] >= 96_000 {
                let name = if i == 0 {
                    tr(("System audio", "Системный звук"))
                } else {
                    tr(("Microphone", "Микрофон"))
                };
                let reason = if self.packets[i] == 0 {
                    tr(("No packets received", "Нет аудиопакетов"))
                } else {
                    tr(("Packets stopped for 2 s", "Нет пакетов 2 с"))
                };
                return Err(format!("{name} · {reason}."));
            }
            if self.peak[i] < 32 {
                *warning = Some(
                    if i == 0 {
                        tr((
                            "Quiet or silent system audio",
                            "Тихий системный звук или тишина",
                        ))
                    } else {
                        tr(("Quiet or silent microphone", "Тихий микрофон или тишина"))
                    }
                    .into(),
                );
            }
        }
        if self.mixed < 32 {
            *warning = Some(
                tr((
                    "Quiet or silent mix. Check audio.",
                    "Тихий микс или тишина. Проверьте звук.",
                ))
                .into(),
            );
        }
        Ok(())
    }
}

fn encode(
    p: &Plan,
    rx: mpsc::Receiver<Message>,
    c: &Control,
    ready: mpsc::Sender<()>,
    recycle: mpsc::SyncSender<Vec<u8>>,
) -> Result<u128, String> {
    let _apt = Apartment::start()?;
    let (w, h) = (p.width, p.height);
    let mut video = None;
    let mut gif = None;
    let stage = crate::file::Stage::new(&p.path, p.gif)?;
    stage.check()?;
    if p.gif {
        c.step(step::OPEN);
        gif = Some(animation::Animation::open(
            stage.path(),
            w,
            h,
            p.palette,
            &c.recovery,
        )?);
        let _ = c.encoder.set("GIF");
    } else {
        video = Some(mp4::Mp4::open(stage.path(), p, c)?);
    }
    c.step(step::WAIT);
    ready.send(()).map_err(|_| slow())?;
    let mut next = 0;
    loop {
        c.step(step::WAIT);
        match rx.recv().map_err(|_| slow())? {
            Message::End => break,
            Message::Frame(pkt) => {
                c.queued.fetch_sub(1, Relaxed);
                if pkt.start >= next {
                    c.step(step::OPEN);
                    stage.check()?;
                    next = pkt.start + 10_000_000;
                }
                c.step(step::VIDEO);
                if let Some(v) = video.as_mut() {
                    v.video(&pkt.pixels, pkt.start, pkt.end - pkt.start)?;
                    if !pkt.audio.is_empty() {
                        c.step(step::AUDIO);
                        v.audio(&pkt.audio, pkt.start)?
                    }
                }
                if let Some(g) = gif.as_mut() {
                    g.frame(&pkt.pixels, pkt.start, pkt.end)?
                }
                // Neither encoder borrows pixels after submission. Never
                // block the writer on an interrupted capture or paused UI.
                if let Some(buffer) = Arc::into_inner(pkt.pixels) {
                    let _ = recycle.try_send(buffer);
                }
            }
        }
    }
    let end = Instant::now();
    c.step(step::FINALIZE);
    let finalized = if let Some(v) = video {
        v.finish()?
    } else {
        gif.ok_or_else(slow)?.finish()?
    };
    c.step(step::PUBLISH);
    stage.publish_if(finalized, || c.permit_publish())?;
    Ok(end.elapsed().as_millis())
}
fn scaled(
    src: Arc<Vec<u8>>,
    w: usize,
    h: usize,
    ow: usize,
    oh: usize,
    spare: impl FnOnce() -> Vec<u8>,
) -> Arc<Vec<u8>> {
    if (w, h) == (ow, oh) {
        return src;
    }
    let mut out = spare();
    out.resize(ow * oh * 4, 0);
    for y in 0..oh {
        let row = (y * 2 + 1) * h / (oh * 2) * w;
        for x in 0..ow {
            let offset = 4 * (row + (x * 2 + 1) * w / (ow * 2));
            let i = 4 * (y * ow + x);
            out[i..i + 4].copy_from_slice(&src[offset..offset + 4]);
        }
    }
    Arc::new(out)
}
fn tick(n: u64, fps: u32) -> i64 {
    (n * 10_000_000 / fps as u64) as i64
}
// Only retain verified blocks of our reference tone. 48 samples per
// cycle at 48 kHz. Reject extraneous energy before crossing the queue.
#[cfg(all(test, feature = "timing"))]
pub(crate) fn validate_test_audio(pcm: &[i16]) -> Result<(), String> {
    validate_tone(pcm, 1)
}

#[cfg(all(test, feature = "timing"))]
pub(crate) fn validate_tone(pcm: &[i16], khz: usize) -> Result<(), String> {
    if pcm.iter().any(|s| s.unsigned_abs() > 600) || !pcm.len().is_multiple_of(2) {
        return Err("invalid PCM".into());
    }
    // Reference samples satisfy this second-order recurrence at every
    // phase, including partial cycles. Allow quantization and 5 ms fades.
    let a = 2. * (std::f64::consts::TAU * khz as f64 / 48.).cos();
    for window in pcm.windows(5) {
        // Stereo interleaving places consecutive same-channel samples two apart.
        if (f64::from(window[4]) - a * f64::from(window[2]) + f64::from(window[0])).abs() > 10. {
            return Err("Unexpected loopback signal".into());
        }
    }
    Ok(())
}

#[cfg(test)]
fn full_motion_id(raw: &[u8]) -> usize {
    let mut index = 0usize;
    for bit in (0..12).rev() {
        let guess = usize::from(raw[bit * 32 * 4 + 1] == 192);
        index = (index << 1) | ((index & 1) ^ guess);
    }
    index
}

#[cfg(test)]
fn full_motion_matches(raw: &[u8], width: usize) -> bool {
    if !motion_layout(raw, width) {
        return false;
    }
    // Validate every RGB sample, including the Gray-coded marker. A tear
    // between marker and moving body must fail before crossing the queue.
    let index = full_motion_id(raw);
    let code = index ^ (index >> 1);
    for (y, row) in raw.chunks_exact(4 * width).enumerate() {
        let phase = (y + 3 * index) as u8;
        let green = 64 + phase.min(255 - phase);
        let pixels = row.as_chunks::<4>().0;
        let red = (17 * (y >> 8) + 37) as u32;
        let marker = if y < 64 { 384 } else { 0 };
        for (x, pixel) in pixels[..marker].iter().enumerate() {
            let g = 64 + 128 * ((code >> (x / 32)) & 1);
            if pixel[..3] != [x as u8, g as u8, (red + (x >> 8) as u32) as u8] {
                return false;
            }
        }
        // A branchless reduction over the body lets LLVM vectorize the
        // complete RGB oracle. Never sample a subset for timing runs.
        let mut mismatch = 0u32;
        for (x, pixel) in pixels[marker..].iter().enumerate() {
            let x = (x + marker) as u32;
            let expected = (x & 255) | (u32::from(green) << 8) | ((red + (x >> 8)) << 16);
            mismatch |= u32::from_le_bytes(*pixel) ^ expected;
        }
        if mismatch & 0x00ff_ffff != 0 {
            return false;
        }
    }
    raw.len().is_multiple_of(width * 4)
}

// The active epoch restarts at base on resume. Work with ns * fps so
// fractional periods never accumulate rounding error across a recording.
fn next_slot(base: u64, n: u64, max: u64, elapsed: u128) -> u64 {
    (base + (elapsed / 1_000_000_000) as u64 + 1)
        .max(n + 1)
        .min(max)
}

// Never skip a still-usable slot just because the previous image finished
// a few milliseconds late. Keep the original epoch and require at least half
// a slot for the next acquisition. A long stall still advances the clock.
fn recoverable(base: u64, n: u64, next: u64, elapsed: u128) -> bool {
    let deadline = u128::from(n + 1 - base) * 1_000_000_000;
    next > n + 1 && elapsed <= deadline + 500_000_000
}

fn paced_output(fps: u32, source: (usize, usize), output: (u32, u32), single_output: bool) -> bool {
    single_output
        && fps == 60
        && source == (output.0 as usize, output.1 as usize)
        && source.0 * source.1 <= 1920 * 1080
}

// Keep the trial counters independent of whether recovery is enabled.
#[cfg(all(test, feature = "timing"))]
fn trial_slot(
    stats: &mut Stats,
    enabled: bool,
    base: u64,
    n: u64,
    next: u64,
    elapsed: u128,
) -> u64 {
    if recoverable(base, n, next, elapsed) {
        stats.catchup_candidates += 1;
        if enabled {
            stats.catchup_attempts += 1;
            return n + 1;
        }
    }
    next
}

// Timing fixture only. Two reversed three-way comparisons share one
// presentation surface, capture session and encoder. Keep the epoch and
// scheduled frame number continuous across all six two-second blocks.
#[cfg(all(test, feature = "timing"))]
fn crossover_policy(n: u64) -> (bool, Duration) {
    let arm = [0, 1, 2, 2, 1, 0][(n / 120) as usize];
    (
        arm != 0,
        Duration::from_millis(if arm == 2 { 11 } else { 8 }),
    )
}

#[cfg(test)]
fn motion_layout(raw: &[u8], width: usize) -> bool {
    (384..=1920).contains(&width)
        && raw.len() >= 128 * width * 4
        && raw.len().is_multiple_of(width * 4)
}

#[cfg(all(test, feature = "timing"))]
fn mismatch_class(raw: &[u8], width: usize) -> &'static str {
    // Called only on abort. Never emit bytes, coordinates or unknown IDs.
    // Distinguish broken fixed signatures from inconsistent motion data.
    if !motion_layout(raw, width) {
        return "layout";
    }
    let mut marker = false;
    let mut body = false;
    let id = full_motion_id(raw);
    // Keep a candidate only if every differing pixel agrees with that
    // same adjacent presentation. This is diagnostic only, never a pass.
    let mut adjacent = [true, true];
    for (i, p) in raw.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        if p[0] != x as u8 || p[2] != ((x >> 8) + 17 * (y >> 8) + 37) as u8 {
            return "signature";
        }
        let header = y < 64 && x < 384;
        let green = |n: usize| {
            if header {
                64 + 128 * (((n ^ (n >> 1)) >> (x / 32)) & 1) as u8
            } else {
                let phase = (y + 3 * n) as u8;
                64 + phase.min(255 - phase)
            }
        };
        if p[1] != green(id) {
            marker |= header;
            body |= !header;
            adjacent[0] &= p[1] == green((id + 4095) & 4095);
            adjacent[1] &= p[1] == green((id + 1) & 4095);
        }
    }
    if (marker || body) && adjacent.contains(&true) {
        return "adjacent-compatible";
    }
    match (marker, body) {
        (true, false) => "marker",
        (false, true) => "body",
        (true, true) => "both",
        _ => "layout",
    }
}

fn acquire(
    p: &Plan,
    c: &Control,
    tx: mpsc::SyncSender<Message>,
    spare: mpsc::Receiver<Vec<u8>>,
) -> Result<Stats, String> {
    let start = Instant::now();
    let _apt = Apartment::start()?;
    let mut stats = Stats::default();
    let [l, t, r, b] = p.rect;
    let (w, h) = ((r - l) as usize, (b - t) as usize);
    let mut raw = vec![0; w * h * 4];
    #[cfg(all(feature = "timing", test))]
    let pattern = p.pattern;
    #[cfg(not(all(feature = "timing", test)))]
    let pattern = false;
    let mut n = 0;
    let fps = p.fps;
    let max = u64::from(p.seconds) * u64::from(fps);
    let mut topology = Instant::now();
    let mut previous = None;
    let mut mix = None;
    #[cfg(test)]
    let fixture = std::env::var("KIRIZEN_SAMPLE").unwrap_or_default();
    // At 60 Hz a non-blocking read can miss a present by a fraction of a
    // refresh. The cutoff stays relative to the slot, even on a late wake.
    let grace = if fps == 60 {
        Duration::from_millis(8)
    } else {
        Duration::ZERO
    };
    #[cfg(test)]
    let grace = if fixture.split(',').any(|s| s == "immediate") {
        Duration::ZERO
    } else {
        grace
    };
    #[cfg(all(test, feature = "timing"))]
    let sample = fixture.split(',').nth(4);
    // Exercise the same recovery branch with synthetic video and software
    // PCM only. No desktop or audio endpoint participates in this probe.
    #[cfg(all(test, feature = "timing"))]
    let sync_probe = pattern && fixture == "320,240,60,30,dual,software,pause,half-input,recovery";
    #[cfg(all(test, feature = "timing"))]
    let mut recovered = false;
    #[cfg(test)]
    let full = fixture.split(',').any(|s| s == "full");
    #[cfg(all(test, feature = "timing"))]
    let motion = p.check_scene && full && fixture.split(',').any(|s| s == "moving8");
    #[cfg(all(test, feature = "timing"))]
    let _trace = (motion && std::env::var("KIRIZEN_FRAME_TRACE").as_deref() == Ok("1"))
        .then(timeline::Trace::start);
    #[cfg(all(test, feature = "timing"))]
    let production = motion && std::env::var("KIRIZEN_PACING").as_deref() == Ok("production");
    #[cfg(all(test, feature = "timing"))]
    let catchup = motion
        && fps == 60
        && (production || std::env::var("KIRIZEN_PACING").as_deref() == Ok("catchup"));
    #[cfg(all(test, feature = "timing"))]
    let crossover = motion
        && timeline::enabled()
        && !catchup
        && max == 720
        && fps == 60
        && fixture == "1920,1080,60,12,fixture,auto,moving8,full,crossover";
    #[cfg(all(test, feature = "timing"))]
    if motion {
        println!(
            "timing_counters=motion shared_frames=true catchup={catchup} crossover={crossover} trace={}",
            timeline::enabled()
        );
    }
    let mut grab = None;
    #[cfg(all(test, feature = "timing"))]
    let loop_test = pattern && sample == Some("loopback");
    #[cfg(all(test, feature = "timing"))]
    let loop_test = loop_test
        || (p.check_scene
            && sample == Some("fixture")
            && fixture.split(',').any(|s| s == "loopback"));
    #[cfg(all(test, feature = "timing"))]
    let mut playback: Option<crate::loop_fixture::Playback> = None;
    #[cfg(all(test, feature = "timing"))]
    let mut software = audio::SoftwarePair::default();
    #[cfg(all(test, feature = "timing"))]
    let mut pinned = None;
    let mut totals = [0u64; 2];
    let requested = [p.system.is_some(), p.mic.is_some()];
    let mut health = Health::default();
    let mut last = None;
    let mut audio = Vec::new();
    let mut held = None;
    let mut retained = None;
    while n < max && c.mode.load(Relaxed) != STOP {
        if matches!(c.mode.load(Relaxed), PAUSE | PAUSED) {
            if health.finish(requested, &mut stats.warning).is_err() {
                break;
            }
            health = Health::default();
            c.receiving.store(0, Relaxed);
            grab = None;
            close_audio(mix.take());
            totals = stats.packets;
            c.signal.store(0, Relaxed);
            #[cfg(all(test, feature = "timing"))]
            {
                playback = None;
                software = audio::SoftwarePair::default();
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
            let high_rate = fps == 60;
            grab = Some(desktop::Grabber::new(
                &p.desktop, p.rect, p.cursor, high_rate,
            )?);
        }
        // Keep one absolute cutoff across preemption, device dispatch and
        // the optional second read. Startup uses its own first-frame timeout.
        let due = previous.map(|(base, epoch): (u64, Instant)| {
            epoch + Duration::from_nanos((n - base) * 1_000_000_000 / fps as u64)
        });
        // Single-output WGC delivered notifications 9.3–12.4 ms
        // after the scheduled read on the dual-SDR fixture. Reserve the
        // last 3.67 ms for readback. Larger or scaled frames, duplication
        // and multi-output sessions keep their original budgets.
        let paced = paced_output(
            fps,
            (w, h),
            (p.width, p.height),
            grab.as_ref().is_some_and(desktop::Grabber::single_output),
        );
        #[cfg(test)]
        let paced = paced && !grace.is_zero(); // Preserve the immediate-read control.
        // The instrumented moving8 profiles reproduce the archived control
        // and its crossover experiments. The default-build probe below uses
        // exactly the production path, with the additional full RGB check.
        #[cfg(all(test, feature = "timing"))]
        let paced = (paced && (!motion || production)) || sync_probe;
        #[cfg(all(test, feature = "timing"))]
        if production && !paced {
            return Err("Expected single-output pacing".into());
        }
        let paced_wgc = paced
            && grab
                .as_ref()
                .is_some_and(desktop::Grabber::single_compositor);
        let grace = if paced_wgc {
            Duration::from_millis(13)
        } else {
            grace
        };
        #[cfg(test)]
        if n == 0 && paced_wgc {
            println!("wgc_slot_budget_us=13000 bounded_recovery=true");
        }
        #[cfg(all(test, feature = "timing"))]
        let (catchup, grace) = if crossover {
            crossover_policy(n)
        } else {
            (catchup, grace)
        };
        let until = due.filter(|_| !grace.is_zero()).map(|at| at + grace);
        #[cfg(all(feature = "timing", test))]
        let before_read = Instant::now();
        #[cfg(all(feature = "timing", test))]
        if timeline::enabled() {
            timeline::mark("read", n);
            let late = due.map_or(Duration::ZERO, |at| {
                before_read.saturating_duration_since(at)
            });
            timeline::mark("late_us", late.as_micros() as u64);
            if crossover {
                timeline::mark("policy", grace.as_millis() as u64 * 10 + u64::from(catchup));
            }
        }
        // A still-busy encoder may own the previous allocation. Reclaim
        // only same-size spares here. Smaller buffers belong to the scaler.
        if raw.is_empty() {
            if (w, h) == (p.width as usize, p.height as usize) {
                raw = spare.try_recv().unwrap_or_default();
            }
            if raw.is_empty() {
                raw.try_reserve_exact(w * h * 4).map_err(|_| bounds())?;
                raw.resize(w * h * 4, 0);
            }
        }
        let (changed, image) = match &mut grab {
            Some(g) => g.read(&mut raw, until)?,
            None => {
                #[cfg(all(test, feature = "timing"))]
                {
                    raw.fill(if n % (fps as u64) < 3 { 235 } else { 20 });
                    let x = (n * 5 % w as u64) as usize;
                    for row in raw.chunks_exact_mut(w * 4) {
                        row[x * 4..x * 4 + 4].fill(170)
                    }
                }
                (true, Arc::new(std::mem::take(&mut raw)))
            }
        };
        let reused = !changed;
        #[cfg(all(feature = "timing", test))]
        let before_oracle = {
            stats.read_us += before_read.elapsed().as_micros();
            timeline::mark("reused", u64::from(reused));
            Instant::now()
        };
        #[cfg(test)]
        // Unchanged frames share the validated immutable cache.
        // The small-marker profile can change only the red channel by 32.
        if p.check_scene && (!reused || n == 0) {
            if full {
                if !full_motion_matches(&image, w) {
                    #[cfg(feature = "timing")]
                    println!("fixture_rejected={}", mismatch_class(&image, w));
                    return Err("Full-motion fixture mismatch".to_owned());
                }
            } else {
                for (y, row) in image.chunks_exact(4 * w).enumerate() {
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
        }
        #[cfg(all(feature = "timing", test))]
        {
            let after_oracle = Instant::now();
            stats.oracle_us += after_oracle.duration_since(before_oracle).as_micros();
            if p.check_scene
                && (!reused || n == 0)
                && let Some((base, epoch)) = previous
            {
                let due = u128::from(n + 1 - base) * 1_000_000_000;
                let elapsed = |at: Instant| at.duration_since(epoch).as_nanos() * u128::from(fps);
                if elapsed(before_oracle) < due && elapsed(after_oracle) >= due {
                    stats.oracle_crossings += 1;
                }
            }
            if timeline::enabled() {
                timeline::mark("id", full_motion_id(&image) as u64);
            }
        }
        if c.mode.load(Relaxed) != 0 {
            continue;
        }
        #[cfg(all(test, feature = "timing"))]
        if loop_test && mix.is_none() {
            if p.mic.is_some() || p.gif || p.seconds > 60 {
                return Err(bounds());
            }
            let offset = (n % u64::from(fps)) as u32 * (48000 / fps);
            let (tone, opened) = crate::loop_fixture::start(pinned.as_deref(), offset)?;
            pinned = Some(tone.id.clone());
            mix = Some(opened);
            playback = Some(tone);
        }
        if mix.is_none() && !pattern && (p.system.is_some() || p.mic.is_some()) {
            mix = audio::Mix::start_unless(
                p.system.as_ref().map(|(s, v)| (s.as_str(), *v)),
                p.mic.as_ref().map(|(s, v)| (s.as_str(), *v)),
                || c.mode.load(Relaxed) != 0,
            )?;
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
        // Delay real work well away from a flash boundary. Keep the actual
        // monotonic clock, including any overshoot in a busy guest.
        #[cfg(all(test, feature = "timing"))]
        let delayed = sync_probe && n % 120 == 90;
        #[cfg(all(test, feature = "timing"))]
        if delayed {
            let late = epoch
                + Duration::from_nanos((n + 1 - base) * 1_000_000_000 / fps as u64)
                + Duration::from_millis(4);
            thread::sleep(late.saturating_duration_since(Instant::now()));
        }
        let elapsed_ns = epoch.elapsed().as_nanos();
        let elapsed = elapsed_ns * fps as u128;
        let next = next_slot(base, n, max, elapsed);
        #[cfg(all(test, feature = "timing"))]
        let nominal = next;
        let next = if paced && recoverable(base, n, next, elapsed) {
            #[cfg(all(test, feature = "timing"))]
            if delayed && !recovered {
                recovered = true;
                println!("recovery_exercised=true");
            }
            n + 1
        } else {
            next
        };
        #[cfg(all(test, feature = "timing"))]
        let next = {
            timeline::mark("schedule_ns", elapsed_ns as u64);
            if motion && fps == 60 {
                // Observe the same recovery candidate before the production
                // branch consumes it. Never apply recovery a second time.
                let trial = trial_slot(&mut stats, catchup, base, n, nominal, elapsed);
                if production {
                    assert_eq!(trial, next);
                    next
                } else {
                    trial
                }
            } else {
                next
            }
        };
        #[cfg(all(test, feature = "timing"))]
        timeline::mark("ready", next);
        if next - n > fps as u64 / 2 + 1 {
            return Err(slow());
        }
        #[cfg(all(feature = "timing", test))]
        let before_scale = Instant::now();
        let pixels = retained.take().unwrap_or_else(|| {
            scaled(image, w, h, p.width as usize, p.height as usize, || {
                spare.try_recv().unwrap_or_default()
            })
        });
        #[cfg(all(feature = "timing", test))]
        {
            stats.scale_us += before_scale.elapsed().as_micros();
        }
        let deadline = epoch + Duration::from_nanos((next - base) * 1_000_000_000 / fps as u64);
        while c.mode.load(Relaxed) == 0 && Instant::now() < deadline {
            thread::sleep(
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(12)),
            );
        }
        #[cfg(all(test, feature = "timing"))]
        timeline::mark("wake", deadline.elapsed().as_micros() as u64);
        if c.mode.load(Relaxed) != 0 {
            if held.is_some() {
                retained = Some(pixels)
            }
            continue;
        }
        let count = (next - n) as usize * 48000 / fps as usize;
        let block = if let Some(m) = mix.as_mut() {
            let pcm = m.read(count)?;
            #[cfg(all(test, feature = "timing"))]
            if let Some(tone) = playback.as_ref() {
                tone.check(&m.loop_id()?)?;
                validate_test_audio(&pcm)?;
            }
            Some((pcm, m.packets(), m.peaks()))
        } else {
            None
        };
        #[cfg(all(test, feature = "timing"))]
        let block = if pattern && matches!(sample, Some("dual" | "mic-fixture" | "system-fixture"))
        {
            let sys = p.system.as_ref().map_or(0, |v| v.1);
            let mic = p.mic.as_ref().map_or(0, |v| v.1);
            let lose_input = fixture.split(',').any(|s| s == "lost") && n >= u64::from(fps);
            if n >= u64::from(fps) && fixture.split(',').any(|s| s == "invalidated") {
                return Err(audio::simulated_removal());
            }
            let start = n as usize * (48000 / fps as usize);
            Some(software.read(start, count, [sys, mic], lose_input)?)
        } else {
            block
        };
        if let Some((pcm, packets, levels)) = block {
            let mixed = pcm
                .iter()
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap_or_default();
            health.observe(count, packets, levels, mixed, c);
            for (i, peak) in health.peak.iter().copied().enumerate() {
                stats.packets[i] = totals[i] + health.packets[i];
                stats.source_peaks[i] = stats.source_peaks[i].max(peak);
            }
            stats.mix_peak = stats.mix_peak.max(mixed);
            audio.extend(pcm);
        }
        #[cfg(all(test, feature = "timing"))]
        if pattern
            && !loop_test
            && !matches!(sample, Some("dual" | "system-fixture"))
            && p.system.is_some()
        {
            let quiet = sample == Some("quiet");
            let missing_test = sample == Some("silent");
            if quiet {
                health.observe(count, [next, 0], [0; 2], 0, c);
            } else if missing_test {
                health.observe(count, [0; 2], [0; 2], 0, c);
            }
            for i in 0..count {
                let sample = if !missing_test
                    && !quiet
                    && (n as usize * (48000 / fps as usize) + i) % 48000 < 800
                {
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
                #[cfg(all(feature = "timing", test))]
                {
                    stats.queue_full += 1;
                }
                c.queued.fetch_sub(1, Relaxed);
                retained = Some(pkt.pixels);
                audio = pkt.audio;
            }
            Err(_) => return Err(slow()),
        }
        // Count only completed acquisition intervals. Pausing mid-read
        // discards that sample, while a full channel coalesces its time.
        #[cfg(all(test, feature = "timing"))]
        timeline::mark("sent", u64::from(held.is_none()));
        stats.acquired += 1;
        stats.duplicate += u64::from(reused);
        n = next;
        stats.dropped = n - stats.samples;
        c.dropped.store(stats.dropped, Relaxed);
        c.millis.store(n * 1000 / fps as u64, Relaxed);
        if health.lost(requested) {
            break;
        }
    }
    close_audio(mix);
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
    let quality = health.finish(requested, &mut stats.warning);
    if quality.is_err() {
        let _ = c.publish.compare_exchange(0, 3, Relaxed, Relaxed);
    }
    drain(&tx, Message::End)?;
    quality?;
    Ok(stats)
}
fn close_audio(mix: Option<audio::Mix>) {
    if let Some(active) = mix {
        #[cfg(all(test, feature = "timing"))]
        let start = Instant::now();
        drop(active);
        #[cfg(all(test, feature = "timing"))]
        println!("audio_close_us={}", start.elapsed().as_micros());
    }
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
    let (recycle, spare) = mpsc::sync_channel(2);
    let (done, result) = mpsc::channel();
    let shared = p.clone();
    let counter = c.clone();
    let (ready, go) = mpsc::channel();
    thread::Builder::new()
        .spawn(move || {
            let _ = done.send(encode(&shared, rx, &counter, ready, recycle));
        })
        .map_err(|_| {
            tr((
                "Could not start the writer.",
                "Не удалось запустить запись файла.",
            ))
        })?;
    let auto = p.hardware && !p.gif;
    #[cfg(all(feature = "timing", test))]
    let begin = Instant::now();
    let stats = match go.recv_timeout(Duration::from_secs(10)) {
        Ok(()) => {
            #[cfg(all(feature = "timing", test))]
            println!("encoder_ready_ms={}", begin.elapsed().as_millis());
            acquire(&p, &c, tx, spare)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            drop(tx);
            Err(slow())
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // No input was ever acquired. Drop both channels and refuse all
            // later publication. The UI closes this recorder process after
            // reporting the failure, even if a driver never returns.
            return Err(c.timeout(START_TIMEOUT, auto));
        }
    };
    let elapsed = match result.recv_timeout(Duration::from_secs(20)) {
        Ok(value) => value,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let timeout = c.timeout(WRITE_TIMEOUT, auto);
            return Err(match stats {
                Err(e) if e != slow() => format!("{e}\n{timeout}"),
                _ => timeout,
            });
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => return Err(stall_advice(slow(), auto)),
    };
    match (stats, elapsed) {
        (Ok(s), Ok(finalize_ms)) => Ok(Stats { finalize_ms, ..s }),
        (Err(e), _) if e != slow() => Err(e),
        (_, Err(e)) | (Err(e), _) => Err(e),
    }
    .map_err(|e| stall_advice(e, p.hardware && !p.gif))
}
fn stall_advice(mut reason: String, auto: bool) -> String {
    if auto && (reason == slow() || reason == tr(START_TIMEOUT) || reason == tr(WRITE_TIMEOUT)) {
        reason.push_str(tr((
            " Try a new recording with Software · H.264.",
            " Попробуйте новую запись с программным H.264.",
        )));
    }
    reason
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paced_output_preserves_other_capture_paths() {
        let hd = (1920, 1080);
        assert!(paced_output(60, hd, (1920, 1080), true));
        assert!(!paced_output(30, hd, (1920, 1080), true));
        assert!(!paced_output(60, hd, (1920, 1080), false));
        assert!(!paced_output(60, hd, (1280, 720), true));
        assert!(!paced_output(60, (3840, 2160), (3840, 2160), true));
    }

    #[test]
    fn bounded_recovery_after_resume_or_pack_delay() {
        for base in [0, 120] {
            let n = base + 1;
            let max = base + 1800;
            let due = 2_000_000_000;
            for (overrun, recover) in [
                (4_308_000 * 60, true),
                (5_000_000 * 60, true),
                (500_000_000, true),
                (500_000_001, false),
                (36_000_000_000, false),
            ] {
                let elapsed = due + overrun;
                let next = next_slot(base, n, max, elapsed);
                assert_eq!(recoverable(base, n, next, elapsed), recover);
                assert!(!recoverable(base, n, n + 1, elapsed));
            }
        }
    }

    #[cfg(feature = "timing")]
    #[test]
    fn late_read_experiment_requires_half_of_next_slot_remaining() {
        let max = 60 * 7200;
        for (base, n) in [(0, 3), (123, 124), (0, max - 2)] {
            let due = u128::from(n + 1 - base) * 1_000_000_000;
            for (elapsed, candidate) in [
                (due - 1, false),
                (due, true),
                (due + 500_000_000, true),
                (due + 500_000_001, false),
                (due + 1_000_000_000, false),
            ] {
                let next = next_slot(base, n, max, elapsed);
                for enabled in [false, true] {
                    let mut stats = Stats::default();
                    let end = trial_slot(&mut stats, enabled, base, n, next, elapsed);
                    assert_eq!(end, if enabled && candidate { n + 1 } else { next });
                    assert_eq!(stats.catchup_candidates, u64::from(candidate));
                    assert_eq!(stats.catchup_attempts, u64::from(candidate && enabled));
                }
            }
        }
        let mut stats = Stats::default();
        let end = next_slot(max - 1, max - 1, max, 1_100_000_000);
        assert_eq!(
            trial_slot(&mut stats, true, max - 1, max - 1, end, 1_100_000_000),
            max
        );
        assert_eq!(stats.catchup_candidates, 0);
    }
    #[cfg(feature = "timing")]
    #[test]
    fn intermittent_overruns_recover_without_extending_the_clock() {
        // Virtual acquisition only. A 17 ms read every third slot followed
        // by a 4 ms read can catch up. No assumption of fresh source pixels.
        for enabled in [false, true] {
            let mut stats = Stats::default();
            let mut n = 0;
            let mut now = 0u128;
            let mut frames = 0;
            let mut ticks = 0;
            while n < 180 {
                let cost_ns = if n % 3 == 1 { 17_000_000 } else { 4_000_000 };
                now = now.max(u128::from(n) * 1_000_000_000) + cost_ns * 60;
                let next = next_slot(0, n, 180, now);
                let end = trial_slot(&mut stats, enabled, 0, n, next, now);
                assert!(n < end && end <= 180);
                ticks += tick(end, 60) - tick(n, 60);
                frames += 1;
                n = end;
            }
            assert_eq!(ticks, 30_000_000);
            assert_eq!(stats.catchup_candidates, 60);
            assert_eq!(stats.catchup_attempts, if enabled { 60 } else { 0 });
            assert_eq!(frames, if enabled { 180 } else { 120 });
        }
    }
    #[cfg(feature = "timing")]
    #[test]
    fn catchup_cannot_hide_a_long_stall() {
        let mut stats = Stats::default();
        let elapsed = 600_000_000 * 60;
        let next = next_slot(0, 1, 180, elapsed);
        assert_eq!(trial_slot(&mut stats, true, 0, 1, next, elapsed), 37);
        assert_eq!(stats.catchup_attempts, 0);
    }
    #[cfg(feature = "timing")]
    #[test]
    fn crossover_pairs_are_symmetric_and_keep_equal_slot_counts() {
        let mut totals = [0; 3];
        for n in 0..720 {
            let policy = crossover_policy(n);
            assert_eq!(policy, crossover_policy(719 - n));
            let index = match (policy.0, policy.1.as_millis()) {
                (false, 8) => 0,
                (true, 8) => 1,
                (true, 11) => 2,
                _ => panic!("unexpected policy"),
            };
            totals[index] += 1;
        }
        assert_eq!(totals, [240; 3]);
    }

    #[test]
    fn full_motion_checks_every_pixel_including_marker_and_last_row() {
        let mut pixels = vec![0u8; 384 * 128 * 4];
        assert!(!full_motion_matches(&pixels, 0));
        #[cfg(feature = "timing")]
        assert_eq!(mismatch_class(&[], 384), "layout");
        for n in [0usize, 1, 21, 512, 4095] {
            let code = n ^ (n / 2);
            for (p, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (p % 384, p / 384);
                let t = (y + 3 * n) % 256;
                let green = if y < 64 {
                    64 + 128 * ((code >> (x / 32)) & 1)
                } else {
                    64 + t.min(255 - t)
                };
                pixel[..3].copy_from_slice(&[x as u8, green as u8, 37 + (x / 256) as u8]);
            }
            assert!(full_motion_matches(&pixels, 384));
            #[cfg(feature = "timing")]
            if n == 0 {
                let body = 384 * 64 * 4 + 1;
                pixels[body] += 3;
                assert!(!full_motion_matches(&pixels, 384));
                assert_eq!(mismatch_class(&pixels, 384), "adjacent-compatible");
                pixels[body + 4] -= 3;
                assert_eq!(mismatch_class(&pixels, 384), "body");
                pixels[body] -= 3;
                pixels[body + 4] += 3;
                pixels.push(0);
                assert!(!full_motion_matches(&pixels, 384));
                pixels.pop();
            }
            pixels[1] ^= 128;
            assert!(!full_motion_matches(&pixels, 384));
            pixels[1] ^= 128;
            #[cfg(feature = "timing")]
            {
                pixels[5] ^= 1;
                assert_eq!(mismatch_class(&pixels, 384), "marker");
                pixels[5] ^= 1;
                let last = pixels.len() - 3;
                let saved = pixels[last];
                pixels[last] = 0; // Outside every synthetic green range.
                assert_eq!(mismatch_class(&pixels, 384), "body");
                pixels[last] = saved;
            }
            pixels[384 * 128 * 4 - 2] ^= 1;
            assert!(!full_motion_matches(&pixels, 384));
            #[cfg(feature = "timing")]
            assert_eq!(mismatch_class(&pixels, 384), "signature");
        }
    }
    #[test]
    fn stall_fallback_is_advice_only_for_auto() {
        assert_ne!(stall_advice(slow(), true), slow());
        assert_eq!(stall_advice(slow(), false), slow());
        assert_eq!(stall_advice("audio".into(), true), "audio");
    }
    #[test]
    fn startup_timeout_identifies_the_step_and_vetoes_late_publication() {
        let control = Control::default();
        control.step(step::BEGIN);
        let message = control.timeout(START_TIMEOUT, true);
        assert!(message.contains("BeginWriting"));
        assert!(!control.permit_publish());
        assert_eq!(control.publish.load(Relaxed), 2);
    }

    #[test]
    fn stalled_acquisition_vetoes_publication_and_requests_stop() {
        let control = Control::default();
        control.mode.store(PAUSE, Relaxed);
        let warning = control.abort_stalled_job();
        assert!(!warning.is_empty());
        assert_eq!(control.mode.load(Relaxed), STOP);
        assert!(!control.permit_publish());
    }

    #[test]
    fn timeout_during_rename_reports_an_uncertain_destination() {
        let control = Control::default();
        assert!(control.permit_publish());
        let message = control.timeout(WRITE_TIMEOUT, true);
        assert!(!message.contains(tr(WRITE_TIMEOUT)));
        assert_eq!(control.publish.load(Relaxed), 2);
    }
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
    fn valid_silence_quiet_audio_and_cancellation_warn_but_publish() {
        for (levels, mix) in [([0, 0], 0), ([1, 1], 2), ([500, 500], 0), ([0, 500], 500)] {
            let mut quality = Health::default();
            quality.observe(1600, [3, 3], levels, mix, &Control::default());
            let mut warning = None;
            quality.finish([true, true], &mut warning).unwrap();
            assert!(warning.is_some());
        }
    }

    #[test]
    fn packet_and_signal_clocks_are_independent_across_pause() {
        let c = Control::default();
        let mut h = Health::default();
        h.observe(1600, [2, 1], [300, 100], 200, &c);
        assert_eq!(c.signal.load(Relaxed), 3);
        for n in 3..=63 {
            h.observe(1600, [n, 1], [0, 0], 0, &c);
        }
        assert_eq!(c.receiving.load(Relaxed), 1);
        assert_eq!(c.signal.load(Relaxed), 0);
        assert!(h.lost([true, true]));
        assert!(h.finish([true, true], &mut None).is_err());
        assert!(!h.lost([true, false]));
        h.observe(1600, [64, 1], [100, 0], 100, &c);
        assert_eq!(c.signal.load(Relaxed), 1);
        assert!(h.finish([true, false], &mut None).is_ok());
        let mut resumed = Health::default();
        resumed.observe(1600, [0, 1], [0, 500], 500, &c);
        assert!(resumed.finish([true, true], &mut None).is_err());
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
        let raw = Arc::new(vec![1, 1, 1, 1, 3, 3, 3, 3]);
        let small = scaled(raw.clone(), 2, 1, 1, 1, || vec![7; 4]);
        assert_eq!(&**small, &[3; 4]);
        let frame = scaled(raw.clone(), 2, 1, 2, 1, || unreachable!());
        assert!(Arc::ptr_eq(&frame, &raw));
        assert_eq!(&**frame, &[1, 1, 1, 1, 3, 3, 3, 3]);
    }
}
