//! Recorder-thread Media Foundation writer. COM must remain initialized on
//! this MTA thread until the last writer has been finalized or dropped.
use crate::file::{Finalized, Witness};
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

/// Registered hardware candidates accepting our input. Actual negotiation
/// still depends on the selected resolution, rate, driver and active sessions.
pub fn hardware() -> Result<Vec<String>, String> {
    let _runtime = Runtime::start()?;
    let mut names = Vec::new();
    visit_hardware(|attrs| {
        if let Some(name) = friendly_name(attrs) {
            // The synthetic recording test logs this list. Keep arbitrary
            // registration strings out of its evidence too.
            #[cfg(all(feature = "timing", test))]
            let name = diagnostics::public_name(&name).to_owned();
            names.push(name);
        }
    })?;
    Ok(names)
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

// Both callers keep Media Foundation active throughout enumeration.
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

fn create_stream(path: &Path) -> Result<(IMFByteStream, Witness, std::fs::File), String> {
    let mut url: Vec<_> = path.as_os_str().encode_wide().collect();
    if url.is_empty() || url.contains(&0) {
        return Err(crate::file::failed());
    }
    url.push(0);
    let pin = Witness::reserve(path)?;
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
}

impl Track {
    fn new(index: u32) -> Self {
        Self {
            index,
            previous: None,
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
        let sample = make_sample(size, start, duration, fill)
            .map_err(failure(("Media buffer failure", "Ошибка буфера записи")))?;
        // SAFETY: The stream index belongs to this writer. Each call transfers
        // a fresh immutable sample by COM reference. Keep writer throttling on.
        unsafe { writer.WriteSample(self.index, &sample) }
            .map_err(failure(("MP4 write failed", "Ошибка записи MP4")))?;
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
    pub fn open(
        path: &Path,
        w: u32,
        h: u32,
        fps: u32,
        bitrate: u32,
        audio: bool,
        hardware: bool,
    ) -> Result<Self, String> {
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
        let runtime = Runtime::start()?;
        let (stream, witness, pin) = create_stream(path)?;
        let writer = create_writer(&stream, hardware).map_err(failure((
            "Cannot create MP4 staging file",
            "Не удалось создать временный файл MP4",
        )))?;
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
            writer.BeginWriting().map_err(failure((
                "Cannot start MP4 encoder",
                "Ошибка запуска кодировщика MP4",
            )))?;
            #[cfg(all(feature = "timing", test))]
            diagnostics::report(&writer, video);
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
        self.video.write(
            &self.writer,
            self.pixels * 3 / 2,
            start_100ns,
            duration_100ns,
            |out| {
                nv12(top_down_bgrx, self.width, out);
            },
        )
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

#[cfg(all(feature = "timing", test))]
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

    pub(super) fn report(writer: &IMFSinkWriter, video: u32) {
        let mut found = false;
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
                    let (encoder, source) = attrs
                        .as_ref()
                        .zip(hardware)
                        .map_or(("unknown", "no_attributes"), |(a, hw)| identify(a, hw));
                    println!("encoder_hardware_attribute={hardware:?}");
                    println!("encoder_negotiated={encoder:?} encoder_identity_source={source}");
                    found = true;
                }
            }
        }
        if !found {
            println!("encoder_negotiated=\"unknown\" encoder_identity_source=no_transform");
        }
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
    for ((rows, luma), chroma) in src
        .chunks_exact(8 * width)
        .zip(y.chunks_exact_mut(2 * width))
        .zip(uv.chunks_exact_mut(width))
    {
        let (top, bottom) = rows.split_at(4 * width);
        for x in (0..width).step_by(2) {
            let (mut r, mut g, mut b) = (0, 0, 0);
            for (row, base) in [(top, x), (bottom, width + x)] {
                for i in 0..2 {
                    let p = (x + i) * 4;
                    let (blue, green, red) = (row[p] as i32, row[p + 1] as i32, row[p + 2] as i32);
                    luma[base + i].write(
                        (16 + ((11966 * red + 40254 * green + 4064 * blue + 32768) >> 16)) as u8,
                    );
                    r += red;
                    g += green;
                    b += blue;
                }
            }
            chroma[x].write((128 + ((-6596 * r - 22188 * g + 28784 * b + 131072) >> 18)) as u8);
            chroma[x + 1].write((128 + ((28784 * r - 26145 * g - 2639 * b + 131072) >> 18)) as u8);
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
            let (stream, witness, pin) = create_stream(stage.path()).unwrap();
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

    fn block(pixels: [u8; 16]) -> [u8; 6] {
        let mut out = [MaybeUninit::new(0); 6];
        nv12(&pixels, 2, &mut out);
        // SAFETY: All six bytes initialized even if conversion were to skip one.
        out.map(|b| unsafe { b.assume_init() })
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
