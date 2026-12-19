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
    mut inspect: impl FnMut(i64, &[u8]),
) -> Result<()> {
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
    let kind = if stream == VIDEO { "video" } else { "audio" };
    println!("{kind} samples={count} end_100ns={end}");
    // Allow MP4 clock rounding and AAC priming/padding. A missing whole
    // second must fail independently of whether both tracks stop together.
    assert!(count > 0 && (end - seconds * SECOND).abs() <= SECOND / 10);
    Ok(())
}

fn check_indexed(frame: &[u8], width: usize, height: usize, stride: usize) {
    // Indexed desktop B=x, G=y, R=tile ID. Sample a grid against limited
    // range BT.709 luma, allowing for lossy H.264 quantization.
    let mut error = 0.0;
    for row in 0..8 {
        for col in 0..8 {
            let x = width * (2 * col + 1) / 16;
            let y = height * (2 * row + 1) / 16;
            let r = ((x >> 8) + 17 * (y >> 8) + 37) as u8;
            let luma =
                0.2126 * f64::from(r) + 0.7152 * f64::from(y as u8) + 0.0722 * f64::from(x as u8);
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
        if fixture {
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
    let mut flashes = Vec::new();
    let mut bright = false;
    samples(&video, VIDEO, seconds, |pts, frame| {
        assert!(frame.len() >= stride * h);
        if fixture {
            check_indexed(frame, w, h, stride);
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
    if fixture {
        return Ok(());
    }

    let audio = reader(&path, AUDIO)?;
    // SAFETY: Query the negotiated PCM layout before interpreting any bytes.
    unsafe {
        let ty = audio.GetCurrentMediaType(AUDIO)?;
        assert_eq!(ty.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, 48_000);
        assert_eq!(ty.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)?, 16);
        assert_eq!(ty.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?, 2);
    }
    let mut pulses = Vec::new();
    let mut last_loud = -SECOND;
    samples(&audio, AUDIO, seconds, |pts, pcm| {
        assert!(pcm.len().is_multiple_of(4));
        for (i, pair) in pcm.as_chunks::<4>().0.iter().enumerate() {
            if i16::from_le_bytes([pair[0], pair[1]]).unsigned_abs() > 3000 {
                let at = pts + i as i64 * SECOND / 48_000;
                // Group the cycles of one 800-frame tone across AAC packets.
                if at - last_loud > SECOND / 10 {
                    pulses.push(at);
                }
                last_loud = at;
            }
        }
    })?;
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
        assert!((flash - expected).abs() <= SECOND / 10 && (tone - expected).abs() <= SECOND / 10);
    }
    assert!(peak <= SECOND / 10, "A/V offset exceeds 100 ms");
    Ok(())
}
