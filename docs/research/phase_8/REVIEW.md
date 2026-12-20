# Phase 8 source and evidence review

**Keep the Windows candidate private. The missing-audio report remains a release blocker.** This review is execution-unverified. It covers the recorder and packaging sources through `3a7425b`, the working MSI inspector and the evidence identified below. The lead owns execution and any subsequent results in the [qualification report](../PHASE_8_REPORT.md) and [matrix](MATRIX.md).

## What reached the audio decoder

The [Phase 7 results](../PHASE_7_REPORT.md) established a generated PCM path. The Phase 8 [test recorder](../../../src/bin/kirizen-recorder.rs) still offers that path independently of WASAPI. The following observations apply to the specified test binaries and scenarios.

| Evidence | Observation | Interpretation |
| --- | --- | --- |
| [First five loopback attempts](functional.jsonl) | Three rejected playback sessions. A fourth rejected one session and reported 0x8889000A on another endpoint. The fifth, on test binary `5c47e363`, rejected both candidates on the first fill. | No decoded endpoint signal in these attempts. The guard observed an unrecognized active session. Its identity and cause remain unknown. Preserve isolation. |
| [Generated MP4s on the same test binary](media.jsonl) | The three-second Auto case had 87 video samples and 3 missed slots. The four-second Software preference case had 118 and 2. Both channels had the expected pulse counts. Maximum absolute flash-to-pulse offsets were 10.3333 and 33.3334 ms respectively. | H.264 and AAC decoded on these short fixtures. Zero packet counts and zero source and mix peaks are expected because the engine supplies PCM directly. The Software case reported an unmatched encoder. |
| [No-packet veto](veto.txt) | The harness supplied zeros, left packet counts at zero and asserted the veto and absent destination. | This exercises publication refusal. The silent-packet and cancellation cases have separate [component tests](gate.txt). The stage's playability remains unknown. |
| [Production panel](panel/indicator.json) | The console reported Paused at one second with both sources off, then Saved at 2.07 seconds. The active client image had zero range. | Evidence for control transitions and exit. The [driver](../../../tests/indicator7.py) does not decode that recording or establish visual exclusion of the panel. |

The [reader](../../../tests/video7.rs) checks native stream types, monotone timestamps, end times and pulse onsets on both channels. The spectrum and bounded peak assertions run only for loopback. Pulse onsets alone cannot exclude gaps within a pulse. The generated pause case requests a pause for 500 ms without checking acknowledgement. It cannot prove device reopening or signal recovery.

## Remaining audio risk

The [mixer](../../../src/record/audio.rs) measures consumed samples after gain. The [engine](../../../src/record/engine.rs) also checks the mixed peak and sets the publication veto before sending the end message. This closes a path to successful publication after complete silence. It cannot diagnose the owner's original recording.

Pause clears the live indicators and drops the clients. The session peaks survive. One qualifying sample before pause can satisfy the check even if every packet after resume is silent. The same issue applies to a source that stops delivering packets without returning an error. Reproduce both cases with controlled inputs. Record packet counts and energy for each active interval, then independently decode each channel across the boundary. Keep playback, synthetic capture input and simultaneous mixing as separate qualification cases. See the [audio review](AUDIO_REVIEW.md) for timestamp and isolation limits.

## Build and distribution

- The [gate extract](gate.txt) records formatting, strict Clippy for both feature sets, release tests with timing enabled (109 passed, 15 ignored), and ordinary binary builds in `gate8e`. That invocation ends with exit 1 after the MSI inspection command. Credit the [separate successful inspection](msi.txt) independently. Keep earlier lint, launcher and packaging failures in the record.
- The [inspector](../../../packaging/inspect-msi.ps1) checks selected database rows, architecture and expanded cabinet bytes against staging. The [verification command](../../../packaging/candidate.py) compares current inputs, ZIP members, artifact hashes and saved metadata. Neither proves publisher identity or runs the installation transaction. Keep an independently trusted copy of the [manifest](manifest.json).
- The [portable run](portable.jsonl) reports a limited, non-elevated token and `standard_user=false`. It covers shortcut registration and release, overlay pixels and cancellation, Settings, editor pixels, idle recorder defaults and cleanup. A clean standard account, read-only media, occupied paths, upgrade, repair, rollback and removal still need separate evidence. Retain the [security review](SECURITY_REVIEW.md) gates for provenance, offline operation and redistribution.

## Measurement limits

The first [direct](vs7-direct.jsonl) and [resident](vs7-resident.jsonl) blocks miss both activation targets under load. Keep the [tray measurements](settings.jsonl) separate from a settled minimal listener. Three dismissals above 1 MiB warrant follow-up even if no progressive growth appears.

For media, `peak_queue` estimates occupancy. The producer increments before sending, the consumer decrements after receipt and the final drain bypasses the maximum update. The queue capacity is three. The [moving fixture](../../../tests/moving8.py) measures GDI submissions over the worker lifetime, including startup and finalization. Report distinct decoded IDs separately from these submissions, encoded samples and skipped slots. In the [pointer scenario](../../../tests/record7.py) the driver moves the pointer while the test plan requests exclusion. Cursor inclusion needs its own observation.
