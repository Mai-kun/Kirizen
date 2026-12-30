//! Recorder-thread Media Foundation writer. COM must remain initialized on
//! this MTA thread until the last writer has been finalized or dropped.
use crate::{
    engine::{Control, Plan, step},
    file::{Finalized, Witness},
};
use kirizen::locale::{Message, tr};
use std::{mem::MaybeUninit, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    Win32::{Foundation::E_POINTER, Media::MediaFoundation::*, System::Com::CoTaskMemFree},
    core::{Error, GUID, PCWSTR, Result as Native},
};

fn failure(stage: Message) -> impl FnOnce(Error) -> String {
    // Keep diagnostic HRESULTs, never include the destination or input content.
    move |err| format!("{} (0x{:08X})", tr(stage), err.code().0)
}

struct Runtime;

impl Runtime {
    fn start() -> Result<Self, String> {
        // SAFETY: Called on our MTA worker, outside MF work queues. No network use.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }.map_err(failure((
            "Media Foundation unavailable",
            "Media Foundation недоступна",
        )))?;
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: One shutdown per successful start, after MF interfaces drop.
        unsafe {
            let _ = MFShutdown();
        }
    }
}

fn attribute<'a>(attrs: &IMFAttributes, key: &GUID, buf: &'a mut [u16]) -> Option<&'a [u16]> {
    let mut len = 0;
    // SAFETY: The caller holds the COM reference on its owning thread.
    // GetString writes into the supplied buffer including a terminator.
    unsafe { attrs.GetString(key, buf, Some(&mut len)) }.ok()?;
    (len > 0 && len < buf.len() as u32).then(|| &buf[..len as usize])
}

fn friendly_name(attrs: &IMFAttributes) -> Option<String> {
    attribute(attrs, &MFT_FRIENDLY_NAME_Attribute, &mut [0; 512]).map(String::from_utf16_lossy)
}

// Match only the transform actually connected to this writer. Keep the
// enumeration off the UI thread and within the startup deadline.
fn visit_hardware(mut visit: impl FnMut(&IMFAttributes)) -> Result<(), String> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let mut list = std::ptr::null_mut();
    let mut count = 0;
    // SAFETY: Both filters and output slots are live for the synchronous call.
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        )
    }
    .map_err(failure((
        "H.264 discovery failed",
        "Ошибка поиска кодировщиков H.264",
    )))?;
    if !list.is_null() {
        // SAFETY: The returned array owns count activation references. Move
        // each out once, borrow its attributes, then free the outer allocation.
        unsafe {
            for entry in std::slice::from_raw_parts_mut(list, count as usize) {
                if let Some(transform) = entry.take() {
                    visit(&transform);
                }
            }
            CoTaskMemFree(Some(list.cast()));
        }
    }
    Ok(())
}

fn pair(a: u32, b: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(b)
}

fn video_type(w: u32, h: u32, fps: u32, bitrate: Option<u32>) -> Native<IMFMediaType> {
    // SAFETY: A local COM owner holds the media type while the GUIDs are
    // copied. Geometry has been checked for even dimensions and byte size.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        if let Some(bps) = bitrate {
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            t.SetUINT32(&MF_MT_AVG_BITRATE, bps)?;
            t.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
        } else {
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
            t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
            t.SetUINT32(&MF_MT_SAMPLE_SIZE, w * h * 3 / 2)?;
        }
        t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        Ok(t)
    }
}

fn audio_type(aac: bool) -> Native<IMFMediaType> {
    // SAFETY: Valid local attributes and a single stereo PCM16 input contract.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        if aac {
            t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
            t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
        } else {
            t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 192_000)?;
        }
        Ok(t)
    }
}

fn create_stream(
    path: &Path,
    recovery: &crate::file::Recovery,
) -> Result<(IMFByteStream, Witness, std::fs::File), String> {
    let mut url: Vec<_> = path.as_os_str().encode_wide().collect();
    if url.is_empty() || url.contains(&0) {
        return Err(crate::file::failed());
    }
    url.push(0);
    let pin = Witness::reserve(path)?;
    recovery.created(path, &pin);
    let witness = Witness::open(path)?;
    // SAFETY: The terminated path lives through this synchronous create.
    // The returned COM owner drops on this MTA before MF shutdown.
    let stream = unsafe {
        MFCreateFile(
            MF_ACCESSMODE_WRITE,
            MF_OPENMODE_FAIL_IF_NOT_EXIST,
            MF_FILEFLAGS_NONE,
            PCWSTR(url.as_ptr()),
        )
    }
    .map_err(failure((
        "Cannot create MP4 staging file",
        "Не удалось создать временный файл MP4",
    )))?;
    Ok((stream, witness, pin))
}

fn create_writer(stream: &IMFByteStream, hardware: bool) -> Native<IMFSinkWriter> {
    // SAFETY: The sink retains the live byte stream by COM reference.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 2)?;
        let attrs = attributes.ok_or_else(|| Error::from_hresult(E_POINTER))?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        attrs.SetUINT32(
            &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
            u32::from(hardware),
        )?;
        MFCreateSinkWriterFromURL(PCWSTR::null(), stream, &attrs)
    }
}

struct Track {
    index: u32,
    previous: Option<i64>,
    #[cfg(all(feature = "timing", test))]
    trace: SubmitTrace,
}

#[cfg(all(feature = "timing", test))]
#[derive(Default, Debug)]
struct SubmitTrace {
    samples: u64,
    prepare_us: u128,
    nv12_us: u128,
    submit_us: u128,
    longest_submit_us: u128,
}

#[cfg(all(feature = "timing", test))]
impl Drop for Track {
    fn drop(&mut self) {
        println!("stream={} {:?}", self.index, self.trace);
    }
}

impl Track {
    fn new(index: u32) -> Self {
        Self {
            index,
            previous: None,
            #[cfg(all(feature = "timing", test))]
            trace: SubmitTrace::default(),
        }
    }

    fn write(
        &mut self,
        writer: &IMFSinkWriter,
        size: u32,
        start: i64,
        duration: i64,
        fill: impl FnOnce(&mut [MaybeUninit<u8>]),
    ) -> Result<(), String> {
        if start < 0
            || duration <= 0
            || start.checked_add(duration).is_none()
            || self.previous.is_some_and(|last| start <= last)
        {
            return Err(tr(("Invalid media clock", "Ошибка временных меток записи")).into());
        }
        #[cfg(all(feature = "timing", test))]
        let before = std::time::Instant::now();
        let sample = make_sample(size, start, duration, fill)
            .map_err(failure(("Media buffer failure", "Ошибка буфера записи")))?;
        #[cfg(all(feature = "timing", test))]
        let submit = {
            self.trace.prepare_us += before.elapsed().as_micros();
            std::time::Instant::now()
        };
        // SAFETY: The stream index belongs to this writer. Each call transfers
        // a fresh immutable sample by COM reference. Keep writer throttling on.
        unsafe { writer.WriteSample(self.index, &sample) }
            .map_err(failure(("MP4 write failed", "Ошибка записи MP4")))?;
        #[cfg(all(feature = "timing", test))]
        {
            let elapsed = submit.elapsed().as_micros();
            self.trace.submit_us += elapsed;
            self.trace.longest_submit_us = self.trace.longest_submit_us.max(elapsed);
            self.trace.samples += 1;
        }
        self.previous = Some(start);
        Ok(())
    }
}

fn make_sample(
    size: u32,
    start: i64,
    duration: i64,
    fill: impl FnOnce(&mut [MaybeUninit<u8>]),
) -> Native<IMFSample> {
    // SAFETY: The new buffer has at least size bytes and is uniquely owned
    // while locked. The two private fillers initialize every byte before
    // Unlock and retain no pointer. MF owns the data throughout encoding.
    unsafe {
        let buffer = MFCreateMemoryBuffer(size)?;
        let mut ptr = std::ptr::null_mut();
        buffer.Lock(&mut ptr, None, None)?;
        fill(std::slice::from_raw_parts_mut(ptr.cast(), size as usize));
        buffer.Unlock()?;
        buffer.SetCurrentLength(size)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(start)?;
        sample.SetSampleDuration(duration)?;
        Ok(sample)
    }
}

pub struct Mp4 {
    writer: IMFSinkWriter,
    witness: Witness,
    _pin: std::fs::File,
    video: Track,
    audio: Option<Track>,
    width: usize,
    pixels: u32,
    // Field order matters. Release all transforms and the file before shutdown.
    _runtime: Runtime,
}

impl Mp4 {
    /// Hardware enables automatic negotiation. False disables hardware MFTs.
    pub fn open(path: &Path, plan: &Plan, c: &Control) -> Result<Self, String> {
        let (w, h, fps, bitrate) = (plan.width, plan.height, plan.fps, plan.bitrate);
        let hardware = plan.hardware;
        let audio = plan.system.is_some() || plan.mic.is_some();
        if w == 0
            || h == 0
            || w > 8192
            || h > 8192
            || (w | h) & 1 != 0
            || !matches!(fps, 30 | 60)
            || bitrate == 0
        {
            return Err(tr(("Invalid MP4 configuration", "Неверные параметры MP4")).into());
        }
        c.step(step::MF_START);
        let runtime = Runtime::start()?;
        c.step(step::OPEN);
        let (stream, witness, pin) = create_stream(path, &c.recovery)?;
        c.step(step::CREATE);
        let writer = create_writer(&stream, hardware).map_err(failure((
            "Cannot initialize the MP4 writer",
            "Не удалось запустить запись MP4",
        )))?;
        c.step(step::NEGOTIATE);
        let video_error = ("H.264 format unavailable", "Формат H.264 недоступен");
        let audio_error = ("AAC format unavailable", "Формат AAC недоступен");
        // SAFETY: Configure all outputs before connecting the corresponding
        // inputs. Stream IDs come from this writer. BeginWriting runs once.
        let (video, audio) = unsafe {
            let out = video_type(w, h, fps, Some(bitrate)).map_err(failure(video_error))?;
            let video = writer.AddStream(&out).map_err(failure(video_error))?;
            let sound = if audio {
                let out = audio_type(true).map_err(failure(audio_error))?;
                Some(writer.AddStream(&out).map_err(failure(audio_error))?)
            } else {
                None
            };
            let input = video_type(w, h, fps, None).map_err(failure(video_error))?;
            writer
                .SetInputMediaType(video, &input, None)
                .map_err(failure(video_error))?;
            if let Some(index) = sound {
                let input = audio_type(false).map_err(failure(audio_error))?;
                writer
                    .SetInputMediaType(index, &input, None)
                    .map_err(failure(audio_error))?;
            }
            c.step(step::BEGIN);
            writer.BeginWriting().map_err(failure((
                "Cannot start MP4 encoder",
                "Ошибка запуска кодировщика MP4",
            )))?;
            c.step(step::IDENTIFY);
            let _ = c.encoder.set(diagnostics::report(&writer, video));
            (Track::new(video), sound.map(Track::new))
        };
        Ok(Self {
            writer,
            witness,
            _pin: pin,
            video,
            audio,
            width: w as usize,
            pixels: w * h,
            _runtime: runtime,
        })
    }

    pub fn video(
        &mut self,
        top_down_bgrx: &[u8],
        start_100ns: i64,
        duration_100ns: i64,
    ) -> Result<(), String> {
        if top_down_bgrx.len() != self.pixels as usize * 4 {
            return Err(tr(("Invalid frame dimensions", "Неверный размер кадра")).into());
        }
        #[cfg(all(feature = "timing", test))]
        let mut conversion = 0;
        self.video.write(
            &self.writer,
            self.pixels * 3 / 2,
            start_100ns,
            duration_100ns,
            |out| {
                #[cfg(all(feature = "timing", test))]
                let before = std::time::Instant::now();
                nv12(top_down_bgrx, self.width, out);
                #[cfg(all(feature = "timing", test))]
                {
                    conversion = before.elapsed().as_micros();
                }
            },
        )?;
        #[cfg(all(feature = "timing", test))]
        {
            self.video.trace.nv12_us += conversion;
        }
        Ok(())
    }

    pub fn audio(&mut self, pcm_stereo_48000: &[i16], start_100ns: i64) -> Result<(), String> {
        let n = pcm_stereo_48000.len();
        let invalid = || tr(("Invalid audio block", "Неверный аудиоблок")).to_owned();
        if n == 0 || n > 96_000 || n & 1 != 0 {
            return Err(invalid());
        }
        let duration = n as i64 / 2 * 10_000_000 / 48_000;
        self.audio.as_mut().ok_or_else(invalid)?.write(
            &self.writer,
            (n * 2) as u32,
            start_100ns,
            duration,
            |out| {
                // SAFETY: Windows x64 PCM16 is little endian. Independent
                // destination has exactly n * sizeof(i16) writable bytes.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        pcm_stereo_48000.as_ptr().cast(),
                        out.as_mut_ptr(),
                        out.len(),
                    );
                }
            },
        )
    }

    /// Only successful synchronous finalization permits subsequent publication.
    pub fn finish(self) -> Result<Finalized, String> {
        if self.video.previous.is_none()
            || self.audio.as_ref().is_some_and(|a| a.previous.is_none())
        {
            return Err(tr(("Empty MP4 track", "Пустая дорожка MP4")).into());
        }
        // SAFETY: No callback was configured and ownership precludes later writes.
        unsafe { self.writer.Finalize() }
            .map_err(failure(("Cannot finalize MP4", "Не удалось завершить MP4")))?;
        Ok(Finalized::Mp4(self.witness))
    }
}

mod diagnostics {
    use super::*;
    use windows::core::Interface;

    pub(super) fn public_name(name: &str) -> &'static str {
        [
            "NVIDIA H.264 Encoder MFT",
            "Intel® Quick Sync Video H.264 Encoder MFT",
            "AMD H.264 Encoder MFT",
        ]
        .into_iter()
        .find(|&known| known == name)
        .unwrap_or("unknown")
    }

    fn name(attrs: &IMFAttributes) -> &'static str {
        public_name(&friendly_name(attrs).unwrap_or_default())
    }

    fn resolve(direct: &'static str, matches: &[&'static str]) -> (&'static str, &'static str) {
        match matches {
            [] | ["unknown"] if direct != "unknown" => (direct, "transform_name"),
            [] => ("unknown", "unmatched"),
            ["unknown"] => ("unknown", "unrecognized_registration"),
            [only] if direct == "unknown" || direct == *only => (*only, "registered_url"),
            [_] => ("unknown", "conflict"),
            _ => ("unknown", "ambiguous"),
        }
    }

    fn identify(attrs: &IMFAttributes, hardware: bool) -> (&'static str, &'static str) {
        let direct = name(attrs);
        // SAFETY: Read from the live transform attributes on the writer thread.
        // A missing hardware attribute alone cannot prove software.
        if unsafe { attrs.GetGUID(&MFT_TRANSFORM_CLSID_Attribute) }.ok()
            == Some(CLSID_MSH264EncoderMFT)
        {
            if hardware || direct != "unknown" {
                return ("unknown", "conflict");
            }
            return ("Microsoft H.264 Encoder MFT", "transform_clsid");
        }

        // Compare exact UTF-16 values locally. Never log URLs, even on failure.
        let mut buf = [0; 2048];
        let key = &MFT_ENUM_HARDWARE_URL_Attribute;
        let Some(url) = attribute(attrs, key, &mut buf).filter(|s| !s.contains(&0)) else {
            return resolve(direct, &[]);
        };
        let mut matches = Vec::new();
        if visit_hardware(|candidate| {
            if attribute(candidate, key, &mut [0; 2048]) == Some(url) {
                matches.push(name(candidate));
            }
        })
        .is_err()
        {
            return ("unknown", "enumeration_failed");
        }
        resolve(direct, &matches)
    }

    pub(super) fn report(writer: &IMFSinkWriter, video: u32) -> &'static str {
        if let Ok(ex) = writer.cast::<IMFSinkWriterEx>() {
            for i in 0..8 {
                let mut cat = GUID::zeroed();
                let mut transform = None;
                // SAFETY: This writer has begun writing on the calling thread.
                // The stream belongs to it and both output slots are live.
                if unsafe { ex.GetTransformForStream(video, i, Some(&mut cat), &mut transform) }
                    .is_err()
                {
                    break;
                }
                if cat == MFT_CATEGORY_VIDEO_ENCODER {
                    // SAFETY: The transform and its returned attributes are
                    // owned COM references released before writer shutdown.
                    let attrs = transform.and_then(|m| unsafe { m.GetAttributes() }.ok());
                    let hardware = attrs.as_ref().map(|a| {
                        // SAFETY: Read a length from the live attribute store.
                        unsafe { a.GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute) }.is_ok()
                    });
                    let (encoder, _source) = attrs
                        .as_ref()
                        .zip(hardware)
                        .map_or(("unknown", "no_attributes"), |(a, hw)| identify(a, hw));
                    #[cfg(all(feature = "timing", test))]
                    {
                        println!("encoder_hardware_attribute={hardware:?}");
                        println!(
                            "encoder_negotiated={encoder:?} encoder_identity_source={_source}"
                        );
                    }
                    return match (hardware, encoder) {
                        (Some(true), "NVIDIA H.264 Encoder MFT") => "NVIDIA",
                        (Some(true), "Intel® Quick Sync Video H.264 Encoder MFT") => "Intel QSV",
                        (Some(true), "AMD H.264 Encoder MFT") => "AMD",
                        (Some(true), _) => tr(("Hardware", "Аппаратный")),
                        (_, "Microsoft H.264 Encoder MFT") => "Microsoft H.264",
                        _ => tr(("H.264 · unconfirmed", "H.264 · не подтверждён")),
                    };
                }
            }
        }
        #[cfg(all(feature = "timing", test))]
        println!("encoder_negotiated=\"unknown\" encoder_identity_source=no_transform");
        tr(("H.264 · unconfirmed", "H.264 · не подтверждён"))
    }

    #[test]
    fn only_disclose_known_names_and_reject_ambiguous_matches() {
        let known = "NVIDIA H.264 Encoder MFT";
        assert_eq!(public_name(known), known);
        assert_eq!(public_name("NVIDIA H.264 Encoder MFT/device"), "unknown");
        assert_eq!(resolve("unknown", &[]).0, "unknown");
        assert_eq!(resolve("unknown", &[known]), (known, "registered_url"));
        assert_eq!(resolve(known, &[]), (known, "transform_name"));
        assert_eq!(resolve("unknown", &[known, known]).0, "unknown");
        assert_eq!(resolve(known, &["AMD H.264 Encoder MFT"]).0, "unknown");
    }
}

// Limited-range BT.709, fixed-point 16.16. Average chroma across each
// 2x2 block before rounding. NV12 is top-down Y followed by interleaved UV.
fn nv12(src: &[u8], width: usize, dst: &mut [MaybeUninit<u8>]) {
    let (y, uv) = dst.split_at_mut(src.len() / 4);
    // Work on a pair of rows while it fits in cache. Keep luma and chroma
    // in independent loops so LLVM can widen each without strided Y stores,
    // per-channel bounds checks or loop-carried sums.
    for ((rows, luma), chroma) in src
        .chunks_exact(8 * width)
        .zip(y.chunks_exact_mut(2 * width))
        .zip(uv.chunks_exact_mut(width))
    {
        let pixels = rows.as_chunks::<4>().0;
        for (pixel, out) in pixels.iter().zip(luma) {
            let p = u32::from_le_bytes(*pixel);
            let b = p & 255;
            let g = (p >> 8) & 255;
            let r = (p >> 16) & 255;
            out.write((16 + ((11966 * r + 40254 * g + 4064 * b + 32768) >> 16)) as u8);
        }
        let (top, bottom) = pixels.split_at(width);
        for ((upper, lower), out) in top
            .as_chunks::<2>()
            .0
            .iter()
            .zip(bottom.as_chunks::<2>().0)
            .zip(chroma.as_chunks_mut::<2>().0)
        {
            let a = u32::from_le_bytes(upper[0]);
            let b = u32::from_le_bytes(upper[1]);
            let c = u32::from_le_bytes(lower[0]);
            let d = u32::from_le_bytes(lower[1]);
            // Blue and red occupy separate 16-bit lanes. Each sum <= 1020,
            // so blue cannot carry into red. Mask away the unused byte first.
            const RB: u32 = 0x00ff_00ff;
            let rb = (a & RB) + (b & RB) + (c & RB) + (d & RB);
            let red = (rb >> 16) as i32;
            let blue = (rb & 0xffff) as i32;
            let green = (((a & 0xff00) + (b & 0xff00) + (c & 0xff00) + (d & 0xff00)) >> 8) as i32;
            out[0]
                .write((128 + ((-6596 * red - 22188 * green + 28784 * blue + 131072) >> 18)) as u8);
            out[1]
                .write((128 + ((28784 * red - 26145 * green - 2639 * blue + 131072) >> 18)) as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn mf_stage_rejects_same_length_replacement_after_close() {
        let _apt = crate::engine::Apartment::start().unwrap();
        let _runtime = Runtime::start().unwrap();
        let dir = std::env::temp_dir().join(format!("kirizen-stream-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let destination = dir.join("sample.mp4");
        let original = dir.join("original.mp4");
        for replace in [true, false] {
            let stage = crate::file::Stage::new(&destination, false).unwrap();
            let (stream, witness, pin) = create_stream(stage.path(), &Default::default()).unwrap();
            assert!(fs::rename(stage.path(), &original).is_err());
            // SAFETY: MF and COM remain initialized on this thread. The byte
            // slice lives through the synchronous write before stream close.
            unsafe {
                assert_eq!(stream.Write(b"original").unwrap(), 8);
                stream.Close().unwrap();
            }
            drop(stream);
            drop(pin);
            if replace {
                fs::rename(stage.path(), &original).unwrap();
                fs::write(stage.path(), b"impostor").unwrap();
                assert!(stage.publish(Finalized::Mp4(witness)).is_err());
                assert!(!destination.exists());
                assert_eq!(fs::read(&original).unwrap(), b"original");
                assert_eq!(fs::read(stage.path()).unwrap(), b"impostor");
                fs::remove_file(&original).unwrap();
                fs::remove_file(stage.path()).unwrap();
            } else {
                stage.publish(Finalized::Mp4(witness)).unwrap();
                assert!(!stage.path().exists());
                assert_eq!(fs::read(&destination).unwrap(), b"original");
                fs::remove_file(&destination).unwrap();
            }
        }
        fs::remove_dir(dir).unwrap();
    }

    fn convert<const N: usize>(pixels: &[u8], width: usize) -> [u8; N] {
        let mut out = [MaybeUninit::new(0); N];
        nv12(pixels, width, &mut out);
        // SAFETY: All bytes initialized even if conversion were to skip one.
        out.map(|b| unsafe { b.assume_init() })
    }

    fn block(pixels: [u8; 16]) -> [u8; 6] {
        convert(&pixels, 2)
    }

    #[test]
    fn nv12_matches_scalar_for_random_rows_and_tails() {
        // Six scanlines per case. Check all output bytes, including UV order,
        // final columns and odd alignment of the first packed BGRX pixel.
        let mut state = 0x6ae9_b815u32;
        let mut src = vec![0; 1 + 6 * 1920 * 4];
        for byte in &mut src {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *byte = state as u8;
        }
        for width in [2, 6, 8, 14, 16, 18, 30, 32, 34, 66, 478, 1918, 1920] {
            let pixels = &src[1..1 + width * 6 * 4];
            let mut reference = Vec::new();
            for p in pixels.as_chunks::<4>().0 {
                let [b, g, r] = [p[0], p[1], p[2]].map(i32::from);
                reference.push((16 + ((11966 * r + 40254 * g + 4064 * b + 32768) >> 16)) as u8);
            }
            for y in (0..6).step_by(2) {
                for x in (0..width).step_by(2) {
                    let mut rgb = [0i32; 3];
                    for j in y..y + 2 {
                        for i in x..x + 2 {
                            let offset = (j * width + i) * 4;
                            for (sum, byte) in rgb.iter_mut().zip(&pixels[offset..offset + 3]) {
                                *sum += i32::from(*byte);
                            }
                        }
                    }
                    let [b, g, r] = rgb;
                    reference
                        .push((128 + ((-6596 * r - 22188 * g + 28784 * b + 131072) >> 18)) as u8);
                    reference
                        .push((128 + ((28784 * r - 26145 * g - 2639 * b + 131072) >> 18)) as u8);
                }
            }
            let actual = convert::<{ 1920 * 9 }>(pixels, width);
            assert_eq!(&actual[..reference.len()], reference, "width={width}");
            assert!(actual[reference.len()..].iter().all(|v| *v == 0));
        }
    }

    #[test]
    fn limited_range_chroma_order_orientation_and_unused_byte() {
        assert_eq!(
            block([
                0, 0, 0, 255, 0, 0, 0, 1, 255, 255, 255, 0, 255, 255, 255, 99
            ]),
            [16, 16, 235, 235, 128, 128]
        );
        assert_eq!(
            block([0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0]),
            [63, 63, 63, 63, 102, 240]
        );
        assert_eq!(
            block([255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]),
            [32, 32, 32, 32, 240, 118]
        );
    }
}
