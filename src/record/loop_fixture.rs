//! Controlled WASAPI playback for the opt-in recorder test. Keep all interfaces
//! on the acquisition MTA. Only the test process may use the selected endpoint.
//! Session snapshots can miss short sounds. The caller must also validate the
//! loopback signal before passing any samples to the encoder.
use std::cell::Cell;
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::Audio::*,
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    },
    core::{Error, Interface, Result as Native},
};

const RATE: u32 = 48_000;

// 1 kHz at -36 dBFS peak in both channels, 100 ms per second, 5 ms fades.
fn pulse(frame: u32) -> i16 {
    tone(frame, 1)
}

pub(crate) fn tone(frame: u32, khz: u32) -> i16 {
    let t = frame % RATE;
    let duration = RATE / 10;
    if t >= duration {
        return 0;
    }
    let fade = RATE / 200;
    let gain = t.min(duration - t).min(fade) as f32 / fade as f32;
    let phase = std::f32::consts::TAU * (t * khz % 48) as f32 / 48.0;
    (512.0 * gain * phase.sin()).round() as i16
}

fn endpoint_id(device: &IMMDevice) -> Native<String> {
    // SAFETY: GetId supplies a task-allocated terminated string. Copy it
    // before freeing the original, including on malformed UTF-16.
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

fn endpoints() -> Native<Vec<(bool, String, IMMDevice)>> {
    // SAFETY: COM is initialized by the caller. Only enumerate active render
    // endpoints. Every returned device stays on this MTA thread.
    unsafe {
        let api: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mut defaults = Vec::new();
        for role in [eConsole, eMultimedia, eCommunications] {
            defaults.push(endpoint_id(&api.GetDefaultAudioEndpoint(eRender, role)?)?);
        }
        let devices = api.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let count = devices.GetCount()?;
        if count > 256 {
            return Err(E_FAIL.into());
        }
        let mut choices = Vec::new();
        for i in 0..count {
            let device = devices.Item(i)?;
            let id = endpoint_id(&device)?;
            choices.push((defaults.contains(&id), id, device));
        }
        choices.sort_by_key(|choice| choice.0);
        Ok(choices)
    }
}

fn session_id(session: &IAudioSessionControl) -> Native<String> {
    // SAFETY: copy the COM-allocated session instance identifier before
    // freeing it on this MTA. Never include it in diagnostics or evidence.
    unsafe {
        let text = session
            .cast::<IAudioSessionControl2>()?
            .GetSessionInstanceIdentifier()?;
        if text.is_null() {
            return Err(E_FAIL.into());
        }
        let result = text.to_string();
        CoTaskMemFree(Some(text.0.cast()));
        result
            .ok()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| E_FAIL.into())
    }
}
pub(crate) fn identity(client: &IAudioClient) -> Native<String> {
    // SAFETY: the initialized audio client is alive on its service thread.
    session_id(&unsafe { client.GetService::<IAudioSessionControl>()? })
}

fn isolated(manager: &IAudioSessionManager2, permitted: &[&str]) -> Native<bool> {
    // SAFETY: Fresh snapshot on the endpoint's owning MTA. Check every
    // active session, failing closed on an unknown owner or snapshot error.
    unsafe {
        let sessions = manager.GetSessionEnumerator()?;
        let count = sessions.GetCount()?;
        if !(0..=1024).contains(&count) {
            return Err(E_FAIL.into());
        }
        let mut active = false;
        for i in 0..count {
            let session = sessions.GetSession(i)?;
            if session.GetState()? == AudioSessionStateActive {
                let id = session_id(&session)?;
                if !permitted.contains(&id.as_str()) {
                    let extra = session.cast::<IAudioSessionControl2>()?;
                    println!(
                        "guard capture_open={} other_system_sound={} other_own_process={} other_zero_pid={}",
                        !permitted.is_empty(),
                        extra.IsSystemSoundsSession().0 == 0,
                        extra.GetProcessId()? == std::process::id(),
                        extra.GetProcessId()? == 0
                    );
                    return Err(Error::new(E_FAIL, "Playback endpoint in use"));
                }
                active |= permitted.first().copied() == Some(id.as_str());
            }
        }
        Ok(active)
    }
}

pub struct Playback {
    pub id: String,
    sessions: IAudioSessionManager2,
    // Release the render service on its acquiring thread before its client.
    render: IAudioRenderClient,
    client: IAudioClient,
    capacity: u32,
    next: Cell<Option<u32>>,
    pub offset: u32,
}

/// Prepare an idle render endpoint. Exclude default endpoints. Pin the selection on resume.
pub fn start(pinned: Option<&str>, offset: u32) -> Result<(Playback, crate::audio::Mix), String> {
    let mut reason = "No active render endpoint".to_owned();
    for (default, id, device) in endpoints().map_err(|e| e.to_string())? {
        if default || pinned.is_some_and(|p| p != id) {
            continue;
        }
        match Playback::open(device, id) {
            Ok(mut playback) => {
                println!("loopback default_endpoint={default}");
                playback.offset = offset;
                let opened = match crate::audio::Mix::start(Some((&playback.id, 100)), None) {
                    Ok(mix) => mix,
                    Err(error) => {
                        println!("unavailable synthetic endpoint: {error}");
                        reason = error;
                        continue;
                    }
                };
                // Before reading any samples verify that both clients can
                // coexist without another active session on this endpoint.
                if let Err(e) = playback.check(&opened.loop_id()?) {
                    println!("fixture rejected on first fill");
                    reason = e;
                    continue;
                }
                return Ok((playback, opened));
            }
            Err(error) => reason = error.to_string(),
        }
    }
    Err(format!("No isolated playback endpoint available. {reason}"))
}

impl Playback {
    fn open(device: IMMDevice, id: String) -> Native<Self> {
        // SAFETY: device comes from render-only enumeration. Initialize
        // borrows the exact stereo PCM format for this call. No persistent
        // session state, cross-process sharing or device setting changes.
        unsafe {
            let sessions = device.Activate(CLSCTX_ALL, None)?;
            isolated(&sessions, &[])?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 2,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 4,
                nBlockAlign: 4,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                | AUDCLNT_STREAMFLAGS_NOPERSIST;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_500_000, 0, &format, None)?;
            let capacity = client.GetBufferSize()?;
            if !(1..=RATE).contains(&capacity) {
                return Err(E_FAIL.into());
            }
            Ok(Self {
                id,
                sessions,
                render: client.GetService()?,
                client,
                capacity,
                next: Cell::new(None),
                offset: 0,
            })
        }
    }

    /// Call immediately after starting Mix, then every video interval.
    pub fn check(&self, capture: &str) -> Result<(), String> {
        self.refill(capture).map_err(|e| e.to_string())
    }

    fn refill(&self, capture: &str) -> Native<()> {
        let own = identity(&self.client)?;
        let active = isolated(&self.sessions, &[&own, capture])?;
        let next = self.next.get();
        // SAFETY: Sole producer on the service thread. At most capacity
        // (<= RATE) frames, each four writable bytes until ReleaseBuffer.
        // Write without assuming alignment or initialized storage. No
        // fallible operations between acquisition and release.
        unsafe {
            let padding = self.client.GetCurrentPadding()?;
            if next.is_some() && (!active || padding == 0) {
                return Err(Error::new(E_FAIL, "Playback inactive or underrun"));
            }
            let frames = self.capacity.checked_sub(padding).ok_or(E_FAIL)?;
            if frames == 0 {
                return Ok(());
            }
            let out = self.render.GetBuffer(frames)?.cast::<[i16; 2]>();
            if out.is_null() {
                self.render.ReleaseBuffer(0, 0)?;
                return Err(E_FAIL.into());
            }
            let start = next.unwrap_or(self.offset);
            for i in 0..frames {
                out.add(i as usize).write_unaligned([pulse(start + i); 2]);
            }
            self.render.ReleaseBuffer(frames, 0)?;
            if next.is_none() {
                self.client.Start()?;
            }
            self.next.set(Some((start + frames) % RATE));
        }
        Ok(())
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        // SAFETY: Initialized client on its MTA. Release interfaces even
        // after a failed start or endpoint loss.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

#[test]
fn limited_periodic_signal() {
    for offset in 0..48 {
        for frames in [800, 1600] {
            for start in [0, RATE / 10 - 250] {
                let samples: Vec<_> = (0..frames)
                    .flat_map(|i| [pulse(start + i + offset); 2])
                    .collect();
                crate::engine::validate_test_audio(&samples).unwrap();
            }
        }
    }
    assert!(crate::engine::validate_test_audio(&[42, 42, 400, 400, 42, 42]).is_err());
    assert_eq!(pulse(0), 0);
    assert_eq!(pulse(252), 512);
    assert_eq!(pulse(276), -512);
    let high: Vec<_> = (0..4800).flat_map(|i| [tone(i, 2); 2]).collect();
    crate::engine::validate_tone(&high, 2).unwrap();
    assert!(crate::engine::validate_tone(&high, 1).is_err());
    for t in 0..RATE {
        assert!(pulse(t).unsigned_abs() <= 512);
        assert_eq!(pulse(t), pulse(t + RATE));
        if t >= RATE / 10 {
            assert_eq!(pulse(t), 0);
        }
    }
}
