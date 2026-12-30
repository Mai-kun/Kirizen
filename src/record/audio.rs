//! WASAPI capture on the recorder's COM thread. Drop the whole mix at pause
//! or stop, before COM teardown. Enumeration never activates an audio client.
use kirizen::locale::tr;
use std::collections::VecDeque;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG},
        Media::Audio::*,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Variant::VT_LPWSTR,
        },
    },
    core::{Error, HSTRING, Interface, Result as Native},
};

const RATE: usize = 48_000;
const TICKS: i64 = 10_000_000;
const DELAY: i64 = 30 * RATE as i64 / 1000;
// Allow at most one requested WASAPI buffer of successive discarded
// packets or extra lead beyond the current video interval.
const CLOCK_LIMIT: usize = RATE / 2;
type Stereo = [i16; 2];

fn clock_error() -> String {
    tr((
        "Audio timing failed. Check the selected devices and try again.",
        "Сбой синхронизации звука. Проверьте выбранные устройства и повторите попытку.",
    ))
    .into()
}

fn failure(error: Error) -> String {
    let message = match error.code() {
        E_ACCESSDENIED => tr((
            "Audio access denied. Check Windows privacy settings.",
            "Доступ к звуку запрещён. Проверьте параметры конфиденциальности Windows.",
        )),
        AUDCLNT_E_DEVICE_IN_USE => tr((
            "Audio device in use. Close the other audio session or select a different device.",
            "Аудиоустройство занято. Закройте другой сеанс или выберите иное устройство.",
        )),
        AUDCLNT_E_DEVICE_INVALIDATED => tr((
            "Audio device disconnected. Reopen the recorder to select a device.",
            "Аудиоустройство отключено. Откройте окно записи заново и выберите устройство.",
        )),
        AUDCLNT_E_UNSUPPORTED_FORMAT => tr((
            "This audio device cannot supply 48 kHz stereo.",
            "Аудиоустройство не поддерживает стереозвук с частотой 48 кГц.",
        )),
        _ => tr((
            "Audio unavailable. Check the selected devices or turn off audio.",
            "Звук недоступен. Проверьте выбранные устройства или отключите запись звука.",
        )),
    };
    format!("{message} (0x{:08X})", error.code().0)
}

fn enumerator() -> Native<IMMDeviceEnumerator> {
    // SAFETY: COM is initialized on the caller's thread. No aggregation.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn flow(mic: bool) -> EDataFlow {
    if mic { eCapture } else { eRender }
}

pub fn devices(mic: bool) -> Result<Vec<(String, String)>, String> {
    enumerate(mic).map_err(failure)
}

fn endpoint_id(device: &IMMDevice) -> Native<String> {
    // SAFETY: GetId returns an owned NUL-terminated COM allocation. Copy
    // before freeing on both valid and malformed UTF-16 paths.
    unsafe {
        let raw = device.GetId()?;
        if raw.is_null() {
            return Err(E_FAIL.into());
        }
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        id.ok()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| E_FAIL.into())
    }
}

/// Only used to resolve a new overlay request without a device preference.
/// Never pick by enumeration order or substitute an endpoint at resume.
pub fn default_id(mic: bool) -> Option<String> {
    // SAFETY: the recorder STA owns the enumerator and temporary device.
    let device = unsafe {
        enumerator()
            .ok()?
            .GetDefaultAudioEndpoint(flow(mic), eMultimedia)
    }
    .ok()?;
    endpoint_id(&device).ok()
}

fn describe(device: &IMMDevice) -> Native<(String, String)> {
    let id = endpoint_id(device)?;
    // SAFETY: borrow the property string only for VT_LPWSTR, before the
    // owning PROPVARIANT drops. No display name is used as an identity.
    unsafe {
        let value = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        if value.vt() != VT_LPWSTR {
            return Err(E_FAIL.into());
        }
        let name = value.Anonymous.Anonymous.Anonymous.pwszVal;
        if name.is_null() || name.is_empty() {
            return Err(E_FAIL.into());
        }
        Ok((id, String::from_utf16_lossy(name.as_wide())))
    }
}

fn enumerate(mic: bool) -> Native<Vec<(String, String)>> {
    let mut result = Vec::new();
    // SAFETY: All interfaces stay in this apartment. Query only enumerated
    // indices. A single removed device must not hide all healthy endpoints.
    unsafe {
        let list = enumerator()?.EnumAudioEndpoints(flow(mic), DEVICE_STATE_ACTIVE)?;
        let count = list.GetCount()?;
        if count > 256 {
            return Err(E_FAIL.into());
        }
        for i in 0..count {
            if let Ok(entry) = list.Item(i).and_then(|device| describe(&device)) {
                result.push(entry);
            }
        }
    }
    Ok(result)
}

struct Source {
    // Release the service on its acquisition thread before the owning client.
    capture: IAudioCaptureClient,
    client: IAudioClient,
    mono: Option<Vec<Stereo>>,
    volume: u8,
    queue: Queue,
}

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: The client is initialized, possibly not yet started after
        // partial setup. Release follows even if the device has disappeared.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

impl Source {
    fn open(mic: bool, id: &str, volume: u8) -> Native<Self> {
        match Self::open_pcm(mic, id, volume, 2) {
            // Some capture devices reject even OS-assisted stereo. Retry
            // only that same microphone and rate with one PCM channel.
            Err(error) if mic && error.code() == AUDCLNT_E_UNSUPPORTED_FORMAT => {
                Self::open_pcm(mic, id, volume, 1)
            }
            other => other,
        }
    }

    fn open_pcm(mic: bool, id: &str, volume: u8, channels: u16) -> Native<Self> {
        let api = enumerator()?;
        // SAFETY: A live NUL-terminated id is borrowed for GetDevice only.
        // Check direction before activating. Shared-mode engine conversion
        // supplies exactly the packed PCM layout below or Initialize fails.
        unsafe {
            let device = api.GetDevice(&HSTRING::from(id))?;
            if device.cast::<IMMEndpoint>()?.GetDataFlow()? != flow(mic)
                || device.GetState()? != DEVICE_STATE_ACTIVE
            {
                return Err(E_INVALIDARG.into());
            }
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: channels,
                nSamplesPerSec: RATE as u32,
                nAvgBytesPerSec: 2 * u32::from(channels) * RATE as u32,
                nBlockAlign: 2 * channels,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let mut flags =
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            if !mic {
                flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
            }
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, TICKS / 2, 0, &format, None)?;
            Ok(Self {
                capture: client.GetService()?,
                client,
                mono: (channels == 1).then(Vec::new),
                volume,
                queue: Queue::default(),
            })
        }
    }

    fn drain(&mut self, epoch: i64, cursor: i64) -> Result<(), String> {
        // Never wait for the next packet or chase a producer indefinitely.
        for _ in 0..256 {
            let (mut data, mut frames, mut flags, mut stamp) = (std::ptr::null_mut(), 0, 0, 0);
            // SAFETY: Single consumer on the service thread. Outputs are live.
            // Successful nonempty packets have frames * 2 * channels readable bytes
            // until release, except silent packets whose data we never touch.
            // Copy synchronously and always release before propagating errors.
            unsafe {
                if self.capture.GetNextPacketSize().map_err(failure)? == 0 {
                    return Ok(());
                }
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut stamp))
                    .map_err(failure)?;
                if frames == 0 {
                    return Ok(());
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let result = if frames as usize > RATE
                    || (!silent && (data.is_null() || !data.cast::<Stereo>().is_aligned()))
                {
                    Err(failure(E_FAIL.into()))
                } else {
                    let samples = if silent {
                        None
                    } else if let Some(expanded) = &mut self.mono {
                        let mono = std::slice::from_raw_parts(data.cast::<i16>(), frames as usize);
                        stereo(mono, expanded);
                        Some(expanded.as_slice())
                    } else {
                        Some(std::slice::from_raw_parts(
                            data.cast::<Stereo>(),
                            frames as usize,
                        ))
                    };
                    let start = packet_time(stamp, epoch, flags);
                    let gap = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
                    self.queue
                        .append(cursor, start, gap, frames as usize, samples)
                };
                self.capture.ReleaseBuffer(frames).map_err(failure)?;
                result?;
            }
        }
        Err(failure(E_FAIL.into()))
    }
}

fn stereo(mono: &[i16], expanded: &mut Vec<Stereo>) {
    expanded.clear();
    expanded.extend(mono.iter().map(|&sample| [sample; 2]));
}

// WASAPI supplies QPC positions already expressed in 100 ns units.
fn frame_at(stamp: u64, epoch: i64) -> i64 {
    let ticks = i128::from(stamp) - i128::from(epoch);
    ((ticks * RATE as i128 + i128::from(TICKS / 2)).div_euclid(i128::from(TICKS))) as i64
}

fn packet_time(stamp: u64, epoch: i64, flags: u32) -> Option<i64> {
    (stamp != 0 && flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0)
        .then(|| frame_at(stamp, epoch))
}

#[derive(Default)]
struct Queue {
    pending: VecDeque<Stereo>,
    next: Option<i64>,
    last_stamp: Option<i64>,
    confirmed_end: i64,
    discarded: usize,
    packets: u64,
    peak: u16,
}

impl Queue {
    fn append(
        &mut self,
        cursor: i64,
        stamp: Option<i64>,
        gap: bool,
        frames: usize,
        samples: Option<&[Stereo]>,
    ) -> Result<(), String> {
        let queued_end = cursor + self.pending.len() as i64;
        // Only substitute an absent or stuck clock. Preserve a progressing
        // but late stamp so that the next valid packet can re-anchor.
        let usable = stamp.filter(|&t| Some(t) != self.last_stamp);
        let start = match (self.next, usable) {
            // Preserve continuity through <= 2 ms of clock jitter.
            (Some(next), Some(t)) if !gap && next == queued_end && t.abs_diff(next) <= 96 => next,
            (_, Some(t)) => t,
            (_, None) if !gap && (!self.pending.is_empty() || self.next == Some(cursor)) => {
                queued_end.max(0)
            }
            // No reliable anchor at startup or after a break. Use the
            // beginning of this video interval, retaining the delivery delay.
            _ => (cursor + DELAY).max(queued_end),
        };
        let end = start + frames as i64;
        if end > cursor + 2 * RATE as i64 {
            return Err(clock_error());
        }
        // A fresh time can correct the unplayed, estimated tail. Never
        // overwrite confirmed packets or replay already consumed samples.
        let first = if usable.is_some() {
            start.max(cursor).max(self.confirmed_end)
        } else {
            start.max(queued_end).max(0)
        };
        if first < end {
            self.packets += 1;
            self.discarded = 0;
            if usable.is_some() {
                self.confirmed_end = end;
            }
            self.pending.resize((first - cursor) as usize, [0; 2]);
            if let Some(samples) = samples {
                self.pending.extend(&samples[(first - start) as usize..]);
            } else {
                self.pending.resize((end - cursor) as usize, [0; 2]);
            }
        } else {
            self.discarded += frames;
            if self.discarded > CLOCK_LIMIT {
                return Err(clock_error());
            }
        }
        // A missing stamp says nothing about whether the last clock moved.
        self.last_stamp = stamp.or(self.last_stamp);
        self.next = Some(end);
        Ok(())
    }

    fn mix(&mut self, output: &mut [i16], volume: u8) {
        self.peak = 0;
        let count = self.pending.len().min(output.len() / 2);
        for (out, frame) in output
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.pending.drain(..count))
        {
            for (dst, sample) in out.iter_mut().zip(frame) {
                let scaled = (i32::from(sample) * i32::from(volume) / 100) as i16;
                self.peak = self.peak.max(scaled.unsigned_abs());
                *dst = dst.saturating_add(scaled);
            }
        }
    }
}

pub struct Mix {
    sources: [Option<Source>; 2],
    epoch: i64,
    cursor: i64,
}

impl Mix {
    #[cfg(test)]
    pub fn start(system: Option<(&str, u8)>, mic: Option<(&str, u8)>) -> Result<Self, String> {
        Self::start_unless(system, mic, || false)?.ok_or_else(|| failure(E_INVALIDARG.into()))
    }

    pub fn start_unless(
        system: Option<(&str, u8)>,
        mic: Option<(&str, u8)>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Self>, String> {
        let mut sources = [None, None];
        for (is_mic, choice) in [(false, system), (true, mic)] {
            if let Some((id, volume)) = choice {
                if volume > 100 || id.is_empty() || id.contains('\0') {
                    return Err(failure(E_INVALIDARG.into()));
                }
                if volume != 0 {
                    if cancelled() {
                        return Ok(None);
                    }
                    sources[usize::from(is_mic)] =
                        Some(Source::open(is_mic, id, volume).map_err(|error| {
                            let source = if is_mic {
                                tr(("Microphone setup", "Настройка микрофона"))
                            } else {
                                tr(("System audio setup", "Настройка системного звука"))
                            };
                            format!("{source} · {}", failure(error))
                        })?);
                }
            }
        }
        let (mut frequency, mut counter) = (0, 0);
        // SAFETY: All clients are initialized and remain on this COM thread.
        // Drop stops partial starts. Clock outputs are valid for these calls.
        unsafe {
            QueryPerformanceFrequency(&mut frequency).map_err(failure)?;
            for source in sources.iter().flatten() {
                if cancelled() {
                    return Ok(None);
                }
                source
                    .client
                    .Start()
                    .map_err(|error| format!("IAudioClient::Start · {}", failure(error)))?;
            }
            QueryPerformanceCounter(&mut counter).map_err(failure)?;
        }
        let epoch = (i128::from(counter) * i128::from(TICKS) / i128::from(frequency)) as i64;
        Ok(Some(Self {
            sources,
            epoch,
            cursor: -DELAY,
        }))
    }

    /// Peak magnitude per source (system, microphone) in the latest read. Measure
    /// only samples actually consumed, after gain and before summation.
    pub fn peaks(&self) -> [u16; 2] {
        self.sources
            .each_ref()
            .map(|s| s.as_ref().map_or(0, |s| s.queue.peak))
    }

    #[cfg(all(test, feature = "timing"))]
    pub(crate) fn loop_id(&self) -> Result<String, String> {
        let src = self.sources[0]
            .as_ref()
            .ok_or_else(|| failure(E_FAIL.into()))?;
        crate::loop_fixture::identity(&src.client).map_err(failure)
    }

    /// WASAPI packets adding at least one frame to the timeline since start.
    /// Count silent packets, exclude wholly stale or overlapping packets.
    pub fn packets(&self) -> [u64; 2] {
        self.sources
            .each_ref()
            .map(|s| s.as_ref().map_or(0, |s| s.queue.packets))
    }

    /// Call at the end of each video interval, up to one second per call.
    /// Hold back 30 ms for packet delivery. Silence fills any missing frames.
    pub fn read(&mut self, frames: usize) -> Result<Vec<i16>, String> {
        if frames > RATE {
            return Err(failure(E_INVALIDARG.into()));
        }
        let mut output = vec![0; 2 * frames];
        for source in self.sources.iter_mut().flatten() {
            source.drain(self.epoch, self.cursor)?;
            if source.queue.pending.len() > frames + DELAY as usize + CLOCK_LIMIT {
                return Err(clock_error());
            }
            source.queue.mix(&mut output, source.volume);
        }
        self.cursor += frames as i64;
        Ok(output)
    }
}

// Exercise the real timestamp queue and mixer independently of device access.
#[cfg(all(test, feature = "timing"))]
#[derive(Default)]
pub(crate) struct SoftwarePair([Queue; 2]);

#[cfg(all(test, feature = "timing"))]
type MixedBlock = (Vec<i16>, [u64; 2], [u16; 2]);

#[cfg(all(test, feature = "timing"))]
pub(crate) fn simulated_removal() -> String {
    failure(AUDCLNT_E_DEVICE_INVALIDATED.into())
}

#[cfg(all(test, feature = "timing"))]
impl SoftwarePair {
    pub(crate) fn read(
        &mut self,
        start: usize,
        count: usize,
        gains: [u8; 2],
        lost: bool,
    ) -> Result<MixedBlock, String> {
        let mut output = vec![0; 2 * count];
        for (i, q) in self.0.iter_mut().enumerate() {
            if gains[i] != 0 && !(i == 1 && lost) {
                let frames: Vec<_> = (start..start + count)
                    .map(|t| [crate::loop_fixture::tone((t % RATE) as u32, i as u32 + 1); 2])
                    .collect();
                q.append(
                    start as i64,
                    Some(start as i64),
                    false,
                    count,
                    Some(&frames),
                )?;
            }
            q.mix(&mut output, gains[i]);
        }
        Ok((
            output,
            self.0.each_ref().map(|q| q.packets),
            self.0.each_ref().map(|q| q.peak),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_capture_preserves_timing_polarity_and_gain_in_both_channels() {
        let mut samples = vec![[1, 2]; 12];
        stereo(&[0, i16::MIN, 600, -900], &mut samples);
        let mut queue = Queue::default();
        queue.append(0, Some(0), false, 4, Some(&samples)).unwrap();
        let mut output = [0; 8];
        queue.mix(&mut output, 50);
        assert_eq!(output, [0, 0, -16384, -16384, 300, 300, -450, -450]);
        assert_eq!((queue.peak, queue.packets), (16384, 1));
    }

    #[test]
    fn no_source_never_opens_audio() {
        assert!(
            Mix::start_unless(None, Some(("unused", 100)), || true)
                .unwrap()
                .is_none()
        );
        let mut mix = Mix::start(None, Some(("muted", 0))).unwrap();
        assert!(mix.sources.iter().all(Option::is_none));
        assert_eq!(mix.peaks(), [0; 2]);
        assert_eq!(mix.packets(), [0; 2]);
        assert_eq!(mix.read(800).unwrap(), vec![0; 1600]);
        assert!(mix.read(RATE + 1).is_err());
        assert!(Mix::start(Some(("bad\0id", 100)), None).is_err());
        assert!(Mix::start(None, Some(("invalid", 101))).is_err());
        assert!(Mix::start(None, Some(("", 100))).is_err());
    }

    #[test]
    fn timeline_trims_before_start_and_pads_discontinuities() {
        let mut q = Queue::default();
        assert_eq!(frame_at(10_000_208, TICKS), 1);
        assert_eq!(frame_at(9_999_792, TICKS), -1);
        q.append(-1, Some(-1), true, 2, Some(&[[9, 9], [2, 3]]))
            .unwrap();
        q.append(-1, Some(3), true, 1, Some(&[[4, 5]])).unwrap();
        q.append(-1, None, false, 1, None).unwrap();
        let mut out = [0; 12];
        q.mix(&mut out, 100);
        assert_eq!(out, [0, 0, 2, 3, 0, 0, 0, 0, 4, 5, 0, 0]);
        assert!(q.append(5, Some(200_000), true, 1, None).is_err());
        assert_eq!(q.packets, 3);
        assert_eq!(q.peak, 5);
    }

    #[test]
    fn missing_clock_at_start_and_discontinuity_respects_delay() {
        let invalid = AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32;
        assert_eq!(packet_time(TICKS as u64, TICKS, 0), Some(0));
        assert_eq!(packet_time(TICKS as u64, TICKS, invalid), None);
        assert_eq!(packet_time(0, TICKS, 0), None);
        let mut q = Queue::default();
        for cursor in [-DELAY, 8000] {
            q.append(cursor, None, true, 1, Some(&[[42, -42]])).unwrap();
            q.append(cursor, None, false, 1, Some(&[[7, -7]])).unwrap();
            let mut out = vec![0; DELAY as usize * 2 + 4];
            q.mix(&mut out, 100);
            assert!(out[..DELAY as usize * 2].iter().all(|&s| s == 0));
            assert_eq!(out[DELAY as usize * 2..], [42, -42, 7, -7]);
        }
    }

    #[test]
    fn missing_stamps_do_not_make_a_stuck_clock_fresh() {
        let invalid = AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32;
        let mut q = Queue::default();
        let mut cursor = -DELAY;
        let mut out = [0; 960];
        for i in 1..=120i16 {
            let stamp = match i % 4 {
                0 => packet_time(0, TICKS, 0),
                2 => packet_time(TICKS as u64, TICKS, invalid),
                _ => packet_time(TICKS as u64, TICKS, 0),
            };
            q.append(cursor, stamp, false, 480, Some(&[[i, -i]; 480]))
                .unwrap();
            out.fill(0);
            q.mix(&mut out, 100);
            let heard = (i - 3).max(0);
            assert!(out.as_chunks::<2>().0.iter().all(|s| *s == [heard, -heard]));
            cursor += 480;
        }
        assert_eq!(q.pending.len(), DELAY as usize);
        assert_eq!(q.packets, 120);
    }

    #[test]
    fn fresh_audio_replaces_only_the_overlapping_estimate() {
        let mut q = Queue::default();
        q.append(0, Some(0), false, 480, Some(&[[1, -1]; 480]))
            .unwrap();
        q.append(0, None, false, 480, Some(&[[2, -2]; 480]))
            .unwrap();
        q.append(0, Some(720), false, 480, Some(&[[3, -3]; 480]))
            .unwrap();
        q.append(0, Some(960), false, 480, Some(&[[4, -4]; 480]))
            .unwrap();
        let mut out = [0; 2880];
        q.mix(&mut out, 100);
        for (frame, stereo) in out.as_chunks::<2>().0.iter().enumerate() {
            let value = match frame {
                0..480 => 1,
                480..720 => 2,
                720..1200 => 3,
                _ => 4,
            };
            assert_eq!(*stereo, [value, -value]);
        }
        assert!(q.pending.is_empty());
    }

    #[test]
    fn progressing_late_packet_is_trimmed_without_shifting_following_audio() {
        let mut q = Queue::default();
        for (stamp, value) in [(4320, 1), (4800, 2), (5280, 3)] {
            q.append(4800, Some(stamp), false, 480, Some(&[[value, -value]; 480]))
                .unwrap();
        }
        let mut out = [0; 1920];
        q.mix(&mut out, 100);
        assert!(out[..960].as_chunks::<2>().0.iter().all(|s| *s == [2, -2]));
        assert!(out[960..].as_chunks::<2>().0.iter().all(|s| *s == [3, -3]));
        assert!(q.pending.is_empty());
        assert_eq!(q.packets, 2);
    }

    #[test]
    fn count_only_packets_that_contribute_to_the_timeline() {
        let mut q = Queue::default();
        q.append(-DELAY, Some(-480), true, 480, None).unwrap();
        assert_eq!(q.packets, 0);
        q.append(-DELAY, Some(-240), true, 480, None).unwrap();
        assert_eq!(q.packets, 1);
        q.append(-DELAY, Some(0), true, 240, None).unwrap();
        assert_eq!(q.packets, 1);
        q.append(-DELAY, Some(120), true, 240, None).unwrap();
        assert_eq!(q.packets, 2);
        assert_eq!(q.pending.len(), DELAY as usize + 360);
    }

    #[test]
    fn sustained_stale_clock_fails_but_silent_packets_keep_time() {
        let mut stale = Queue::default();
        let mut silent = Queue::default();
        for i in 0..=50 {
            let cursor = 480 * i;
            let result = stale.append(cursor, Some(cursor - 480), false, 480, None);
            assert_eq!(result.is_err(), i == 50);
            silent
                .append(cursor, Some(cursor), false, 480, None)
                .unwrap();
            silent.mix(&mut [0; 960], 100);
        }
        assert_eq!(silent.packets, 51);
        assert_eq!(silent.peak, 0);
        assert_eq!(stale.packets, 0);
    }

    #[test]
    fn stuck_clock_does_not_erase_a_stream_but_fresh_times_reanchor() {
        let mut q = Queue::default();
        let block = [[300, -300]; 480];
        for t in [Some(0), Some(0), Some(0), None] {
            q.append(0, t, false, block.len(), Some(&block)).unwrap();
        }
        let mut out = [0; 4 * 480 * 2];
        q.mix(&mut out, 100);
        assert!(out.as_chunks::<2>().0.iter().all(|s| *s == [300, -300]));
        q.append(1920, Some(960), false, block.len(), Some(&block))
            .unwrap();
        assert!(q.pending.is_empty());
        q.append(1920, Some(1920), false, block.len(), Some(&block))
            .unwrap();
        let mut tail = [0; 2];
        q.mix(&mut tail, 100);
        assert_eq!(tail, [300, -300]);
        assert_eq!(q.packets, 5);
    }

    #[test]
    fn counters_distinguish_silent_packets_pending_samples_and_mixed_output() {
        let mut q = Queue::default();
        q.append(0, Some(0), false, 1, None).unwrap();
        q.append(0, Some(1), false, 1, Some(&[[i16::MIN, 0]]))
            .unwrap();
        assert_eq!(q.packets, 2);
        let mut out = [500, -500];
        q.mix(&mut out, 100);
        assert_eq!(q.peak, 0);
        q.mix(&mut out, 100);
        assert_eq!(q.peak, 32768);
        assert_eq!(out, [-32268, -500]);
        q.mix(&mut out, 100);
        assert_eq!(q.peak, 0);
    }

    #[test]
    fn system_and_mic_have_independent_gain_peaks_and_silence() {
        let mut system = Queue::default();
        let mut mic = Queue::default();
        system
            .append(0, Some(0), false, 2, Some(&[[128, -128], [120, -120]]))
            .unwrap();
        mic.append(0, Some(0), false, 1, None).unwrap();
        mic.append(0, Some(1), false, 1, Some(&[[-60, 60]]))
            .unwrap();
        for (expected, peaks) in [([32, -32], [32, 0]), ([0, 0], [30, 30]), ([0, 0], [0, 0])] {
            let mut out = [0; 2];
            system.mix(&mut out, 25);
            mic.mix(&mut out, 50);
            assert_eq!(out, expected);
            assert_eq!([system.peak, mic.peak], peaks);
        }
        assert_eq!([system.packets, mic.packets], [1, 2]);
    }

    #[test]
    fn stereo_gain_and_saturation_survive_split_reads() {
        let mut q = Queue::default();
        q.append(0, Some(0), false, 1, Some(&[[200, -200]]))
            .unwrap();
        q.append(0, Some(2), false, 1, Some(&[[-100, 100]]))
            .unwrap();
        let mut out = [32700, -32700];
        q.mix(&mut out, 50);
        assert_eq!(out, [i16::MAX, i16::MIN]);
        assert_eq!(q.peak, 100);
        let mut out = [0; 4];
        q.mix(&mut out, 50);
        assert_eq!(out, [-50, 50, 0, 0]);
        assert_eq!(q.peak, 50);
    }
}
