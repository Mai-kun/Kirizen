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
type Stereo = [i16; 2];

fn failure(error: Error) -> String {
    let message = match error.code() {
        E_ACCESSDENIED => tr((
            "Audio access denied. Check Windows privacy settings.",
            "Доступ к звуку запрещён. Проверьте параметры конфиденциальности Windows.",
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

fn enumerate(mic: bool) -> Native<Vec<(String, String)>> {
    let mut result = Vec::new();
    // SAFETY: All interfaces stay in this apartment. Each GetId returns an
    // owned terminated string, copied before freeing even on invalid UTF-16.
    // Borrow the property's string only for VT_LPWSTR and before variant drop.
    unsafe {
        let list = enumerator()?.EnumAudioEndpoints(flow(mic), DEVICE_STATE_ACTIVE)?;
        let count = list.GetCount()?;
        if count > 256 {
            return Err(E_FAIL.into());
        }
        for i in 0..count {
            let device = list.Item(i)?;
            let raw = device.GetId()?;
            if raw.is_null() {
                return Err(E_FAIL.into());
            }
            let id = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            let id = id.map_err(|_| Error::from_hresult(E_FAIL))?;
            let value = device
                .OpenPropertyStore(STGM_READ)?
                .GetValue(&PKEY_Device_FriendlyName)?;
            if id.is_empty() || value.vt() != VT_LPWSTR {
                return Err(E_FAIL.into());
            }
            let name = value.Anonymous.Anonymous.Anonymous.pwszVal;
            if name.is_null() || name.is_empty() {
                return Err(E_FAIL.into());
            }
            result.push((id, String::from_utf16_lossy(name.as_wide())));
        }
    }
    Ok(result)
}

struct Source {
    // Release the service on its acquisition thread before the owning client.
    capture: IAudioCaptureClient,
    client: IAudioClient,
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
        let api = enumerator()?;
        // SAFETY: A live NUL-terminated id is borrowed for GetDevice only.
        // Check direction before activating. Shared-mode engine conversion
        // supplies exactly the packed PCM layout below or Initialize fails.
        unsafe {
            let device = if id.is_empty() {
                api.GetDefaultAudioEndpoint(flow(mic), eConsole)?
            } else {
                api.GetDevice(&HSTRING::from(id))?
            };
            if device.cast::<IMMEndpoint>()?.GetDataFlow()? != flow(mic)
                || device.GetState()? != DEVICE_STATE_ACTIVE
            {
                return Err(E_INVALIDARG.into());
            }
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 2,
                nSamplesPerSec: RATE as u32,
                nAvgBytesPerSec: 4 * RATE as u32,
                nBlockAlign: 4,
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
                volume,
                queue: Queue::default(),
            })
        }
    }

    fn drain(&mut self, epoch: i64, cursor: i64) -> Native<()> {
        // Never wait for the next packet or chase a producer indefinitely.
        for _ in 0..256 {
            let (mut data, mut frames, mut flags, mut stamp) = (std::ptr::null_mut(), 0, 0, 0);
            // SAFETY: Single consumer on the service thread. Outputs are live.
            // Successful nonempty packets have frames * 4 readable bytes
            // until release, except silent packets whose data we never touch.
            // Copy synchronously and always release before propagating errors.
            unsafe {
                if self.capture.GetNextPacketSize()? == 0 {
                    return Ok(());
                }
                self.capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut stamp),
                )?;
                if frames == 0 {
                    return Ok(());
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let result = if frames as usize > RATE
                    || (!silent && (data.is_null() || !data.cast::<Stereo>().is_aligned()))
                {
                    Err(E_FAIL.into())
                } else {
                    let samples = if silent {
                        None
                    } else {
                        Some(std::slice::from_raw_parts(
                            data.cast::<Stereo>(),
                            frames as usize,
                        ))
                    };
                    let start = (flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0)
                        .then(|| frame_at(stamp, epoch));
                    let gap = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
                    self.queue
                        .append(cursor, start, gap, frames as usize, samples)
                };
                self.capture.ReleaseBuffer(frames)?;
                result?;
            }
        }
        Err(E_FAIL.into())
    }
}

// WASAPI supplies QPC positions already expressed in 100 ns units.
fn frame_at(stamp: u64, epoch: i64) -> i64 {
    let ticks = i128::from(stamp) - i128::from(epoch);
    ((ticks * RATE as i128 + i128::from(TICKS / 2)).div_euclid(i128::from(TICKS))) as i64
}

#[derive(Default)]
struct Queue {
    pending: VecDeque<Stereo>,
    next: Option<i64>,
}

impl Queue {
    fn append(
        &mut self,
        cursor: i64,
        stamp: Option<i64>,
        gap: bool,
        frames: usize,
        samples: Option<&[Stereo]>,
    ) -> Native<()> {
        // Preserve packet continuity through <= 2 ms of timestamp jitter.
        // Larger clock drift and discontinuities re-anchor to video time.
        let start = match (self.next, stamp) {
            (Some(next), stamp) if !gap && stamp.is_none_or(|t| t.abs_diff(next) <= 96) => next,
            (_, Some(t)) => t,
            _ => return Err(E_FAIL.into()),
        };
        let end = start + frames as i64;
        if end > cursor + 2 * RATE as i64 {
            return Err(E_FAIL.into());
        }
        self.next = Some(end);
        // Trim pre-start audio, late packets and overlaps. Gaps stay silent.
        let first = start.max(0).max(cursor + self.pending.len() as i64);
        if first < end {
            self.pending.resize((first - cursor) as usize, [0; 2]);
            if let Some(samples) = samples {
                self.pending.extend(&samples[(first - start) as usize..]);
            } else {
                self.pending.resize((end - cursor) as usize, [0; 2]);
            }
        }
        Ok(())
    }

    fn mix(&mut self, output: &mut [i16], volume: u8) {
        let count = self.pending.len().min(output.len() / 2);
        for (out, frame) in output
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.pending.drain(..count))
        {
            for (dst, sample) in out.iter_mut().zip(frame) {
                let scaled = i32::from(sample) * i32::from(volume) / 100;
                *dst = dst.saturating_add(scaled as i16);
            }
        }
    }
}

pub struct Mix {
    sources: Vec<Source>,
    epoch: i64,
    cursor: i64,
}

impl Mix {
    pub fn start(system: Option<(&str, u8)>, mic: Option<(&str, u8)>) -> Result<Self, String> {
        let mut sources = Vec::new();
        for (is_mic, choice) in [(false, system), (true, mic)] {
            if let Some((id, volume)) = choice {
                if volume > 100 || id.contains('\0') {
                    return Err(failure(E_INVALIDARG.into()));
                }
                if volume != 0 {
                    sources.push(Source::open(is_mic, id, volume).map_err(failure)?);
                }
            }
        }
        let (mut frequency, mut counter) = (0, 0);
        // SAFETY: All clients are initialized and remain on this COM thread.
        // Drop stops partial starts. Clock outputs are valid for these calls.
        unsafe {
            QueryPerformanceFrequency(&mut frequency).map_err(failure)?;
            for source in &sources {
                source.client.Start().map_err(failure)?;
            }
            QueryPerformanceCounter(&mut counter).map_err(failure)?;
        }
        let epoch = (i128::from(counter) * i128::from(TICKS) / i128::from(frequency)) as i64;
        Ok(Self {
            sources,
            epoch,
            cursor: -DELAY,
        })
    }

    /// Call at the end of each video interval, up to one second per call.
    /// Hold back 30 ms for packet delivery. Silence fills any missing frames.
    pub fn read(&mut self, frames: usize) -> Result<Vec<i16>, String> {
        if frames > RATE {
            return Err(failure(E_INVALIDARG.into()));
        }
        let mut output = vec![0; 2 * frames];
        for source in &mut self.sources {
            source.drain(self.epoch, self.cursor).map_err(failure)?;
            source.queue.mix(&mut output, source.volume);
        }
        self.cursor += frames as i64;
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_source_never_opens_audio() {
        let mut mix = Mix::start(None, Some(("muted", 0))).unwrap();
        assert!(mix.sources.is_empty());
        assert_eq!(mix.read(800).unwrap(), vec![0; 1600]);
        assert!(mix.read(RATE + 1).is_err());
        assert!(Mix::start(Some(("bad\0id", 100)), None).is_err());
        assert!(Mix::start(None, Some(("", 101))).is_err());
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
        assert!(q.append(5, None, true, 1, None).is_err());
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
        let mut out = [0; 4];
        q.mix(&mut out, 50);
        assert_eq!(out, [-50, 50, 0, 0]);
    }
}
