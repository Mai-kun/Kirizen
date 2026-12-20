# Phase 8.1 · Windows recording audio

**Independent source and evidence review, execution-unverified by the reviewer.** The [Phase 8.1 recordings](media-audio.jsonl) show that the controlled playback tone reached both decoded AAC channels before and after pause. The [owner's missing sound](../PHASE_8_REPORT.md) remains unexplained. There is no matching recording, settings snapshot or endpoint trace for that incident. Apply the [Windows candidate gates](../../REQUIREMENTS.md#windows-candidate-gates) separately to playback, microphone and simultaneous capture.

## What the baseline establishes

The [pre-change baseline](baseline-audio.jsonl) used generated video and a non-default render endpoint for `640,360,30,3,loopback,auto`. The binary digest begins `5c47e363`. The timing harness reported 301 playback packets, source and mix peaks of 513, 89 video samples and one dropped slot in three active seconds. The observer logged one sampling error.

The separate reader decoded 89 video samples and 141 audio samples. Both channels peaked at 520 and had substantially more energy at 1 kHz than at 750 or 1250 Hz. On **each** channel the pulses followed the three flashes by 43.0832, 43.0833 and 43.0832 ms. The video ended at 2.9999999 s and audio at 3.0079999 s. Equal first and last offsets over two seconds cannot establish sustained synchronization. This run omitted pause, the production device picker and desktop acquisition. The [session observations](isolation.jsonl) also include an endpoint-in-use error. They do not identify which attempts shared a route.

## Short and sustained loopback after the changes

Both [timing runs](media-audio.jsonl) used binary digest prefix `908b8bde`, generated 640 × 360 video at 30 requested FPS, Auto encoding and non-default playback. Both acknowledged pause at **500 ms of active media**. The media clock stayed at that value during a 500 ms wait. The first pulse preceded pause and all subsequent pulses followed resume.

| Active duration | Accepted playback packets | Decoded video samples / dropped slots | Decoded audio samples | Stereo peaks | Pulses per channel | First / last audio lag | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 s | 402 | 120 / 0 | 188 | 526 / 526 | 4 | 42.5208 / 42.1041 ms | −0.4167 ms |
| 30 s | 2,999 | 895 / 5 | 1,407 | 521 / 521 | 30 | 42.4791 / 42.3749 ms | −0.1042 ms |

Both logs report a playback and mix peak of 513 and no warning. The reader found native 48 kHz stereo AAC, decoded stereo PCM16 and dominant 1 kHz energy against the two comparison frequencies on each channel. Both channels had identical onset timestamps for every pulse. In the 30 s run the 29 post-resume offsets ranged from 42.3749 to 42.3750 ms. The audio track ended about 16 ms after video. The resource observer reported one sampling error in this run.

The change column compares the first and last flash-to-tone offsets across a client restart. It includes restart alignment and cannot establish a continuous clock drift rate. The pause fell in a quiet interval, so this test cannot reveal clipping of an active tone at the boundary.

The [engine](../../../src/record/engine.rs) timed dropping the capture mix at pause and stop. Those calls took 2.024 and 2.678 ms in the short run and 1.737 and 4.061 ms in the sustained run. These figures exclude playback teardown and encoder finalization. The [post-run snapshot](post-audio.jsonl) recorded zero active sessions on each of two non-default render endpoints. The [metadata probe](../../../tests/metadata8.py) reports one count per endpoint without identities or timestamps. These are point observations with no per-run attribution or bound on when the device became idle.

## From selection to saved output

The [console](../../../src/record/ui.rs) starts a fresh profile with both inputs off. A saved playback ID can restore an exact match. A preferred microphone only labels a choice. Starting consumes the live microphone selection even on cancellation. GIF disables both inputs. Missing saved devices produce a warning. See the [privacy review](PRIVACY.md) for storage and consent limits.

[WASAPI capture](../../../src/record/audio.rs) checks direction and active state, requests shared 48 kHz stereo PCM16 and enables loopback only for playback. Silent flags supply zero samples. The queue trims old data, estimates missing or repeated timestamps and lets fresh timestamps correct unplayed estimates. It counts a packet when at least one frame enters the timeline. A queued frame may still be replaced or dropped before consumption. The 30 ms delivery allowance can discard the end of each active segment on pause or stop.

The [engine](../../../src/record/engine.rs) measures each consumed source after gain and the saturated mix. Pause checks the current segment, clears live status and releases clients. Resume opens the same IDs and starts fresh counters. The [MP4 writer](../../../src/record/mp4.rs) requests one stereo AAC track for either or both sources. A required track with no writes fails finalization.

| Observation in an active segment | Reviewed behavior |
| --- | --- |
| No accepted packets for a requested source | A nonempty segment fails at pause or stop. Two seconds of active media without packet progress also ends acquisition. The engine vetoes destination publication before sending the end message. A sensitive incomplete file can remain. |
| Accepted packets with silence, low gain or cancellation | A source or mix peak below 32 PCM units produces a warning. Publication can proceed after successful finalization. |
| Recent packet and level changes | The bilingual strip distinguishes no data, silence and signal. Packet progress and nonzero post-gain samples age independently over 500 ms of active media. A signal can coexist with a final quiet warning. |

Packet loss alone cannot distinguish an idle output from a broken route. One transient can suppress a warning for the rest of that segment. Neither the live status nor a peak proves continuous audible content after encoding.

## What the fixtures cover

- The [timing harness](../../../src/bin/kirizen-recorder.rs) uses `quiet` to simulate packet progress with zero PCM. It expects a warning and a saved file. The [independent reader](../../../tests/video7.rs) checks for AAC, stereo 48 kHz output and decoded peaks at most 5 on both channels. This does not demonstrate preservation of a faint nonzero signal.
- The fixture named `silent` simulates **no packets**. It expects an error, a publication veto and an absent destination. Both cases bypass real endpoints. Separate queue and health unit tests cover gain, clipping, cancellation, stale timestamps, a lost input alongside a healthy one and a fresh segment with a missing source.
- The [loopback fixture](../../../src/record/loop_fixture.rs) emits a 100 ms faded 1 kHz tone each second. It excludes default outputs, checks active sessions and pins the route on resume. The waveform guard can accept unrelated low-frequency or quiet samples. Session snapshots can miss short sounds. Use only externally isolated synthetic routes throughout, including any fallback candidates. Never sample personal or ambient audio.

## Remaining gaps

The two loopback records cover neither synthetic failure handling nor the production device picker. Keep quiet publication and missing-packet veto results separate. The reader's 100 ms onset tolerance and aggregate spectral comparison leave room for partial pulses and intervening distortion. Check per-channel duration and quiet gaps, pause during an active pulse and longer sessions with actual desktop acquisition under load. Capture-device denial, removal, independent synthetic microphone input and distinct simultaneous signals need their own controlled evidence. Keep raw media and endpoint identities private.
