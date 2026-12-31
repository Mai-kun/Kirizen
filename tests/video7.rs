//! Decode only the controlled MP4 produced by synthetic_recording, with the
//! same KIRIZEN_RECORD_PATH and KIRIZEN_SAMPLE. No playback or capture devices.
#![cfg(windows)]

use std::{env, os::windows::ffi::OsStrExt, path::PathBuf};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{PCWSTR, Result},
};

const SECOND: i64 = 10_000_000;
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: Local to this test thread, after all reader objects drop.
        // Each successful initialization is balanced even on assertion failure.
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

fn reader(path: &[u16], index: u32) -> Result<IMFSourceReader> {
    // SAFETY: The caller owns a terminated, absolute local file name. Keep
    // the reader synchronous on this MTA thread. COM retains the byte stream.
    unsafe {
        let file = MFCreateFile(
            MF_ACCESSMODE_READ,
            MF_OPENMODE_FAIL_IF_NOT_EXIST,
            MF_FILEFLAGS_NONE,
            PCWSTR(path.as_ptr()),
        )?;
        let reader = MFCreateSourceReaderFromByteStream(&file, None)?;
        // Decode one track per pass so the other never queues in memory.
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(index, true)?;
        let native = reader.GetNativeMediaType(index, 0)?;
        let ty = MFCreateMediaType()?;
        let (major, encoded, decoded) = if index == VIDEO {
            (MFMediaType_Video, MFVideoFormat_H264, MFVideoFormat_NV12)
        } else {
            ty.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            (MFMediaType_Audio, MFAudioFormat_AAC, MFAudioFormat_PCM)
        };
        assert_eq!(native.GetGUID(&MF_MT_SUBTYPE)?, encoded);
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &major)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &decoded)?;
        reader.SetCurrentMediaType(index, None, &ty)?;
        assert_eq!(
            reader.GetCurrentMediaType(index)?.GetGUID(&MF_MT_SUBTYPE)?,
            decoded
        );
        Ok(reader)
    }
}

struct Locked<'a>(&'a IMFMediaBuffer);
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: Exactly one successful lock, owner still alive, no borrowed
        // data survives the inspection callback, including on panic.
        unsafe {
            let _ = self.0.Unlock();
        }
    }
}

fn samples(
    reader: &IMFSourceReader,
    stream: u32,
    seconds: i64,
    inspect: impl FnMut(i64, &[u8]),
) -> Result<()> {
    let (count, end) = read_samples(reader, stream, inspect)?;
    let kind = if stream == VIDEO { "video" } else { "audio" };
    println!("{kind} samples={count} end_100ns={end}");
    // Allow MP4 clock rounding and AAC priming/padding. A missing whole
    // second must fail independently of whether both tracks stop together.
    assert!(count > 0 && (end - seconds * SECOND).abs() <= SECOND / 10);
    Ok(())
}

fn read_samples(
    reader: &IMFSourceReader,
    stream: u32,
    mut inspect: impl FnMut(i64, &[u8]),
) -> Result<(usize, i64)> {
    let mut previous = None;
    let mut count = 0;
    let mut end = 0;
    loop {
        let (mut flags, mut pts, mut sample) = (0, 0, None);
        // SAFETY: Synchronous reader and separate live output slots. COM
        // sample ownership lasts until the end of this iteration.
        unsafe {
            reader.ReadSample(
                stream,
                0,
                None,
                Some(&mut flags),
                Some(&mut pts),
                Some(&mut sample),
            )?;
        }
        assert_eq!(flags & MF_SOURCE_READERF_ERROR.0 as u32, 0);
        if let Some(sample) = sample {
            // SAFETY: The sample is exclusively consumed on this thread. Lock
            // reports the initialized extent, borrowed read-only until unlock.
            unsafe {
                assert_eq!(sample.GetSampleTime()?, pts);
                let duration = sample.GetSampleDuration()?;
                assert!(duration > 0 && duration <= SECOND);
                assert!(
                    previous.map_or(pts.abs() < SECOND / 10, |p| pts > p),
                    "PTS {previous:?} -> {pts}"
                );
                previous = Some(pts);
                end = pts.checked_add(duration).unwrap();
                let buffer = sample.ConvertToContiguousBuffer()?;
                let mut ptr = std::ptr::null_mut();
                let mut len = 0;
                buffer.Lock(&mut ptr, None, Some(&mut len))?;
                let _lock = Locked(&buffer);
                assert!(!ptr.is_null() && len != 0);
                inspect(pts, std::slice::from_raw_parts(ptr, len as usize));
                count += 1;
            }
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    Ok((count, end))
}

#[test]
#[ignore = "generated two-display scene from tests/host_record.py only"]
fn host_motion() -> Result<()> {
    host_decode(false)
}

#[test]
#[ignore = "guarded shipped-recorder motion from tests/host_record.py only"]
fn host_indexed() -> Result<()> {
    host_decode(true)
}

fn host_decode(indexed: bool) -> Result<()> {
    let path = PathBuf::from(env::var_os("KIRIZEN_RECORD_PATH").unwrap());
    let base = env::current_dir().unwrap();
    if indexed {
        assert!(
            path.canonicalize()
                .unwrap()
                .starts_with(base.join("target").canonicalize().unwrap())
        );
    } else {
        assert!(
            path.starts_with(base.join("target/stabilize"))
                || path.starts_with(base.join("target/recordux"))
        );
    }
    assert!(path.extension().is_some_and(|s| s == "mp4"));
    let (w, h) = if indexed {
        let name = path.file_stem().unwrap().to_str().unwrap();
        if name.starts_with("motion-720-") {
            (1280usize, 720usize)
        } else {
            assert!(name.starts_with("motion-1080-"));
            (1920, 1080)
        }
    } else if path
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .contains("monitor")
    {
        (1920usize, 1080usize)
    } else {
        (800, 450)
    };
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: private test thread. Balance COM and Media Foundation on
    // startup failure or after all readers have been dropped.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
            CoUninitialize();
            return Err(e);
        }
    }
    let _runtime = Runtime;
    let video = reader(&path, VIDEO)?;
    // SAFETY: live synchronous reader, typed media attributes.
    let stride = unsafe {
        let native = video.GetNativeMediaType(VIDEO, 0)?;
        assert_eq!(native.GetGUID(&MF_MT_SUBTYPE)?, MFVideoFormat_H264);
        assert_eq!(
            native.GetUINT64(&MF_MT_FRAME_SIZE)?,
            ((w as u64) << 32) | h as u64
        );
        assert_eq!(
            video.GetNativeMediaType(1, 0).unwrap_err().code(),
            MF_E_INVALIDSTREAMNUMBER
        );
        video
            .GetCurrentMediaType(VIDEO)?
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .unwrap_or(w as u32) as usize
    };
    if indexed {
        assert!((w..=8192).contains(&stride));
        let mut ids = Vec::new();
        let mut pts = Vec::new();
        let (count, end) = read_samples(&video, VIDEO, |tick, frame| {
            assert!(frame.len() >= stride * h);
            let id = full_motion_id(frame, stride);
            check_indexed(frame, w, h, stride, Some(id));
            ids.push(id);
            pts.push(tick);
        })?;
        assert!(count > 1 && end > 0);
        println!("host_end_100ns={end}");
        println!("host_pts_100ns={pts:?}");
        println!("host_ids={ids:?}");
        return Ok(());
    }
    let (mut dark, mut bright, mut worst) = (0, 0, 0);
    let mut times = Vec::new();
    let mut edge = 0;
    let (count, end) = read_samples(&video, VIDEO, |pts, frame| {
        times.push(pts);
        for y in 0..h {
            if (248..412).contains(&y) {
                continue;
            }
            for x in [0, 1, w - 2, w - 1] {
                edge = edge.max(frame[y * stride + x].abs_diff(68));
            }
        }
        for y in [0, 1, h - 2, h - 1] {
            for x in 0..w {
                edge = edge.max(frame[y * stride + x].abs_diff(68));
            }
        }
        assert!(frame.len() >= stride * h);
        // The entire forced overlap area should contain the generated
        // background even during pause, resume and final frame capture.
        for y in (40..108).step_by(2) {
            for x in (100..644).step_by(2) {
                worst = worst.max(frame[y * stride + x].abs_diff(68));
            }
        }
        match frame[330 * stride + 300] {
            55..=80 => {
                assert_eq!(bright, 0);
                dark += 1
            }
            190..=230 => bright += 1,
            v => panic!("unexpected motion patch luma {v}"),
        }
    })?;
    println!(
        "silent H264 {w}x{h} frames={count} end_100ns={end} dark={dark} bright={bright} panel_max_luma_error={worst}"
    );
    println!("edge_max_luma_error={edge} pts_100ns={times:?}");
    assert!(edge < 12);
    assert!(dark > 0 && bright > 0 && worst < 12 && (18_000_000..26_000_000).contains(&end));
    Ok(())
}

#[test]
#[ignore = "isolated Sandbox recorder output only"]
fn guest_motion() -> Result<()> {
    assert_eq!(env::var("KIRIZEN_GUEST_QA").unwrap(), "sandbox-v1");
    let dir = env::current_dir().unwrap();
    assert_eq!(dir.parent().unwrap(), std::path::Path::new(r"C:\KirizenQA"));
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("mp4-")
    );
    let path: Vec<u16> = dir
        .join("cancel.mp4")
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    // SAFETY: Dedicated reader thread with a balanced COM and MF lifetime.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
            CoUninitialize();
            return Err(e);
        }
    }
    let _runtime = Runtime;
    let video = reader(&path, VIDEO)?;
    // SAFETY: The synchronous source reader owns its media types during inspection.
    let stride = unsafe {
        let native = video.GetNativeMediaType(VIDEO, 0)?;
        assert_eq!(native.GetUINT64(&MF_MT_FRAME_SIZE)?, (1280 << 32) | 720);
        assert_eq!(
            video.GetNativeMediaType(1, 0).unwrap_err().code(),
            MF_E_INVALIDSTREAMNUMBER
        );
        video
            .GetCurrentMediaType(VIDEO)?
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .unwrap_or(1280) as usize
    };
    assert!((1280..=8192).contains(&stride));
    let mut trajectory = Vec::new();
    let (count, end) = read_samples(&video, VIDEO, |_, frame| {
        assert!(frame.len() >= stride * 1080);
        // The orange marker and blue background have similar luma. Check
        // both NV12 chroma channels well inside each solid patch.
        let orange = |x, y| {
            let i: usize = (720 + y / 2) * stride + x;
            match (frame[i], frame[i + 1]) {
                (0..=110, 150..=255) => true,
                (145..=255, 0..=110) => false,
                _ => panic!("unexpected chroma"),
            }
        };
        if env::var_os("KIRIZEN_CHECK_STRIP").is_some() {
            // In the 1280×720 direct recording the visible controls overlap
            // the blue upper band. Compare chroma and luma with an adjacent
            // patch in every decoded frame, tolerating H.264 ringing.
            for y in (12..96usize).step_by(6) {
                let blue = frame[y * stride + 160];
                for x in (350..930usize).step_by(8) {
                    assert!(!orange(x, y));
                    assert!(blue.abs_diff(frame[y * stride + x]) < 22);
                }
            }
        }
        let mut position = None;
        for x in [320usize, 640, 960] {
            assert!(!orange(x, 180usize));
            if orange(x, 540usize) {
                assert!(position.replace(x).is_none());
            }
        }
        let x = position.expect("missing marker");
        if trajectory.last() != Some(&x) {
            trajectory.push(x);
        }
    })?;
    assert!((3 * SECOND..5 * SECOND).contains(&end) && count >= 3);
    assert_eq!(trajectory, [320, 640, 960]);
    println!("silent_h264_720p_ordered");
    Ok(())
}

fn full_motion_id(frame: &[u8], stride: usize) -> u32 {
    let mut gray = 0u32;
    for bit in 0..12 {
        let mut sum = 0u32;
        // The smooth moving profile encodes each marker cell using a
        // 128-level green difference. Read luma away from block boundaries.
        for y in 4..60 {
            for x in bit * 32 + 4..bit * 32 + 28 {
                sum += u32::from(frame[y * stride + x]);
            }
        }
        let mean = sum / (56 * 24);
        assert!(mean.abs_diff(108) > 16, "ambiguous full-motion ID");
        if mean > 108 {
            gray |= 1 << bit;
        }
    }
    let mut id = 0;
    while gray != 0 {
        id ^= gray;
        gray >>= 1;
    }
    id
}

fn check_indexed(frame: &[u8], width: usize, height: usize, stride: usize, moving_id: Option<u32>) {
    // Indexed desktop B=x, G=y, R=tile ID. Sample a grid against limited
    // range BT.709 luma, allowing for lossy H.264 quantization.
    let mut error = 0.0;
    for row in 0..8 {
        for col in 0..8 {
            let x = width * (2 * col + 1) / 16;
            // Independent samples across the scrolling body, outside the
            // ID band, catch a static background with a moving label.
            let top = if moving_id.is_some() { 64 } else { 0 };
            let y = top + (height - top) * (2 * row + 1) / 16;
            let g = moving_id.map_or(y as u8, |id| {
                let position = (y as u32 + 3 * id) % 256;
                (64 + position.min(255 - position)) as u8
            });
            let r = ((x >> 8) + 17 * (y >> 8) + 37) as u8;
            let luma = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(x as u8);
            error += (f64::from(frame[y * stride + x]) - (16.0 + 219.0 * luma / 255.0)).abs();
        }
    }
    assert!(error / 64.0 < 10.0, "indexed luma MAE {}", error / 64.0);
}

#[test]
#[ignore = "requires an explicit local synthetic MP4 and the matching KIRIZEN_SAMPLE"]
fn decode_recording() -> Result<()> {
    let spec = env::var("KIRIZEN_SAMPLE").unwrap();
    let args: Vec<_> = spec.split(',').collect();
    let value = |i: usize| args[i].parse::<usize>().unwrap();
    let (w, h, fps, seconds) = (value(0), value(1), value(2), value(3) as i64);
    let pair = args.get(4) == Some(&"dual");
    let microphone = args.get(4) == Some(&"mic-fixture");
    let playback = args.get(4) == Some(&"system-fixture");
    let silent_video = args.get(4) == Some(&"no-audio");
    let loopback = pair || microphone || playback || args.contains(&"loopback");
    let fixture = args.get(4) == Some(&"fixture");
    assert!(matches!(fps, 30 | 60) && (1..=7200).contains(&seconds));
    assert!((16..=4096).contains(&w) && (16..=2160).contains(&h));
    let path = PathBuf::from(env::var_os("KIRIZEN_RECORD_PATH").unwrap());
    assert!(
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
    );
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    assert_eq!(path[1..3], [b':' as u16, b'\\' as u16]);

    // SAFETY: Dedicated test thread, no callbacks or inherited COM owners.
    // The guard below covers both successful initializations in reverse order.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
            CoUninitialize();
            return Err(e);
        }
    }
    let _runtime = Runtime;
    let video = reader(&path, VIDEO)?;
    // SAFETY: Read attributes from live local COM owners on the reader thread.
    let stride = unsafe {
        let size = video
            .GetNativeMediaType(VIDEO, 0)?
            .GetUINT64(&MF_MT_FRAME_SIZE)?;
        assert_eq!((size >> 32, size as u32), (w as u64, h as u32));
        if (fixture || silent_video) && !loopback {
            assert_eq!(
                video.GetNativeMediaType(1, 0).unwrap_err().code(),
                MF_E_INVALIDSTREAMNUMBER
            );
        }
        let ty = video.GetCurrentMediaType(VIDEO)?;
        ty.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(w as u32) as usize
    };
    assert!((w..=8192).contains(&stride));
    println!("video={w}x{h} nominal_fps={fps} requested_seconds={seconds} indexed={fixture}");
    let moving = args.contains(&"moving8");
    let full = args.contains(&"full");
    assert!(!full || (fixture && moving && w >= 384 && h >= 128));
    let mut ids = Vec::new();
    let mut flashes = Vec::new();
    let mut bright = false;
    samples(&video, VIDEO, seconds, |pts, frame| {
        assert!(frame.len() >= stride * h);
        if fixture {
            let moving_id = full.then(|| full_motion_id(frame, stride));
            check_indexed(frame, w, h, stride, moving_id);
            // Compare pulse onsets to the first actual decoded video PTS of
            // each active second. No simulated flashes on the desktop path.
            if loopback && pts >= flashes.len() as i64 * SECOND && flashes.len() < seconds as usize
            {
                flashes.push(pts);
            }
            if let Some(id) = moving_id {
                ids.push(id);
            } else if moving {
                assert!(w >= 384 && h >= 64);
                let mut id = 0u32;
                for bit in 0..12 {
                    let mut delta = 0.0;
                    for y in 4..60 {
                        for x in bit * 32 + 4..bit * 32 + 28 {
                            let r = (x >> 8) + 37;
                            let y0 = 16.0
                                + (219.0 / 255.0)
                                    * (0.2126 * r as f64
                                        + 0.7152 * y as f64
                                        + 0.0722 * (x & 255) as f64);
                            delta += f64::from(frame[y * stride + x]) - y0;
                        }
                    }
                    if delta / (56. * 24.) > 2.9 {
                        id |= 1 << bit
                    }
                }
                ids.push(id);
            }
        } else {
            let y = &frame[h / 2 * stride..][..w];
            let white = y.iter().filter(|&&v| v > 180).count() > w / 2;
            if white && !bright {
                flashes.push(pts);
            }
            bright = white;
        }
    })?;
    drop(video);
    if moving {
        let changes = ids.windows(2).filter(|pair| pair[0] != pair[1]).count();
        let reversals = ids
            .windows(2)
            .filter(|pair| pair[1].wrapping_sub(pair[0]) % 4096 > 2048)
            .count();
        println!("changes={changes} reversals={reversals} frame_ids={ids:?}");
        println!(
            "decoded_updates={} decoded_repeats={} updates_per_s={:.3}",
            changes + 1,
            ids.len() - 1 - changes,
            (changes + 1) as f64 / seconds as f64
        );
        assert!(
            changes > 0 && reversals == 0,
            "ambiguous or static decoded index"
        );
    }
    if fixture && loopback {
        println!("reference=decoded_desktop_second_boundaries");
    }
    if fixture && !loopback {
        return Ok(());
    }

    if silent_video {
        assert_eq!(flashes.len(), seconds as usize);
        return Ok(());
    }
    let audio = reader(&path, AUDIO)?;
    // SAFETY: Query the negotiated PCM layout before interpreting any bytes.
    unsafe {
        let ty = audio.GetCurrentMediaType(AUDIO)?;
        assert_eq!(ty.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, 48_000);
        assert_eq!(ty.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)?, 16);
        assert_eq!(ty.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?, 2);
        let source = audio.GetNativeMediaType(AUDIO, 0)?;
        assert_eq!(source.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, 48_000);
        assert_eq!(source.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?, 2);
        println!("native_aac=48000/stereo decoded_pcm=48000/stereo/16");
    }
    let mut peak = [0u16; 2];
    let mut spectrum = [[0.0_f64; 6]; 2];
    let mut pulses = [Vec::new(), Vec::new()];
    let mut last_loud = [-SECOND; 2];
    samples(&audio, AUDIO, seconds, |pts, pcm| {
        assert!(pcm.len().is_multiple_of(4));
        for channel in 0..2 {
            let sample = |b: &[u8]| i16::from_le_bytes([b[channel * 2], b[channel * 2 + 1]]);
            if loopback {
                for (bucket, freq) in spectrum[channel]
                    .iter_mut()
                    .zip([750., 1000., 1250., 1750., 2000., 2250.])
                {
                    let (mut x, mut y) = (0., 0.);
                    for (i, b) in pcm.as_chunks::<4>().0.iter().enumerate() {
                        let v = f64::from(sample(b));
                        let (sn, cs) = (std::f64::consts::TAU * freq * i as f64 / 48000.).sin_cos();
                        x += cs * v;
                        y += sn * v;
                    }
                    *bucket += x * x + y * y;
                }
            }
            for (i, b) in pcm.as_chunks::<4>().0.iter().enumerate() {
                let v = sample(b).unsigned_abs();
                peak[channel] = peak[channel].max(v);
                if v > if loopback { 48 } else { 3000 } {
                    let at = pts + i as i64 * SECOND / 48000;
                    if at - last_loud[channel] > SECOND / 2 {
                        pulses[channel].push(at);
                    }
                    last_loud[channel] = at;
                }
            }
        }
    })?;
    if args.get(4) == Some(&"quiet") {
        println!("quiet_stereo_peaks={peak:?}");
        assert!(peak.iter().all(|v| *v <= 5));
        return Ok(());
    }
    if loopback {
        println!("decoded_stereo_peaks={peak:?} power_750_1000_1250_1750_2000_2250={spectrum:?}");
        assert!(peak.iter().all(|v| (48..=2048).contains(v)));
        for powers in spectrum {
            if microphone {
                assert!(powers[4] > 20. * powers[1].max(powers[3]).max(powers[5]));
                continue;
            }
            assert!(powers[1] > 20. * powers[0].max(powers[2]));
            if playback {
                assert!(powers[1] > 20. * powers[4]);
            }
            if pair {
                assert!(powers[4] > 20. * powers[3].max(powers[5]));
                let ratio = (powers[4] / powers[1]).sqrt();
                println!("decoded_input_over_system={ratio:.4}");
                let target = if args.contains(&"half-input") {
                    0.5
                } else {
                    1.0
                } / if args.contains(&"half-system") {
                    0.5
                } else {
                    1.0
                };
                assert!((ratio / target - 1.).abs() < 0.15);
            }
        }
    }
    for pulses in pulses {
        println!("flashes_100ns={flashes:?} pulses_100ns={pulses:?}");
        assert_eq!(flashes.len(), seconds as usize);
        assert_eq!(pulses.len(), flashes.len());
        let offsets: Vec<_> = pulses.iter().zip(&flashes).map(|(a, v)| a - v).collect();
        let first = offsets[0];
        let last = *offsets.last().unwrap();
        let peak = offsets.iter().map(|d| d.abs()).max().unwrap();
        println!(
            "audio_minus_video_100ns first={first} last={last} peak_abs={peak} drift={}",
            last - first
        );
        for (i, (&flash, &tone)) in flashes.iter().zip(&pulses).enumerate() {
            let expected = i as i64 * SECOND;
            assert!(
                (flash - expected).abs() <= SECOND / 10 && (tone - expected).abs() <= SECOND / 10
            );
        }
        assert!(peak <= SECOND / 10, "A/V offset exceeds 100 ms");
    }
    Ok(())
}
