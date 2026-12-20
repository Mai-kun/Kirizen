# Phase 12 · Windows 0.1.2 evidence

Static review of the lead's logs and fixture source. The [0.1.1 qualification limits](../phase_8_1/MATRIX.md) remain open. These checks cover one Windows 11 host and private unsigned builds.

## Release and opt-in tests

The [build log](windows/build.txt) records formatting, release Clippy with and without timing, frozen release builds and 123 passing tests with timing enabled. Cargo ignored 16 tests. Separate fixtures exercised 13 of those entries, with the recording failures detailed below.

| Opt-in entries | Observed coverage |
| --- | --- |
| 5 application profiles | [Codecs, history replay, redaction, stitching and OCR](windows/profiles.txt) included three exact synthetic recognitions each in English and Russian. [Independent decoding](windows/decode.txt) found exact PNG and lossless WebP gradients and maximum JPEG channel errors of 5 at quality 60 and 4 at 90. |
| 3 output checks | [DIB preparation](windows/prepare.txt), [clipboard contention](windows/contention.txt) and [54 PNG checks](windows/png.jsonl) for exact RGB and metadata. No clipboard replacement. |
| 2 desktop checks | [Layered fixture](windows/layered.jsonl) on two 1920 × 1080 SDR displays at 96 DPI, including negative X. Three fault rounds and 48 baseline or production source and crop comparisons. |
| 1 publication check | [Redirect to the original file](windows/redirect.txt) rejected through a symlink. |
| 2 media entries | The timing recorder and separate MP4 reader ran per scenario. See below. |
| 3 blocked | `clipboard::tests::isolated_failures`, `clipboard_once` and `clipboard_series` require an isolated window station. No personal clipboard substitution. |

## Portable and native controls

The [portable ZIP](windows/portable.jsonl) matches the build manifest. On build 26300 the account had a limited token and was outside the standard-user test condition. All four programs exited with code zero. Checks covered shortcut registration and release, overlay RGB outside hints and cancellation, English settings with listener and tray off, 130,560 rendered PNG pixels, recorder idle with audio off and temporary directory removal. Zero network endpoints at observation time cannot establish offline isolation. The MSI check covered seven payload files and four shortcut definitions. [Installation, upgrade and removal](../../../packaging/LIFECYCLE.md) remain unqualified.

[Five editor saves](windows/editor.jsonl) decoded successfully across English/light and Russian/dark. [Visual metadata](windows/windows-ui/visual.jsonl) covers both themes, keyboard and pointer interaction. Retained examples include the [editor](windows/windows-ui/editor-dark.png), [settings](windows/windows-ui/settings-light.png) and [history controls](windows/windows-ui/history-dark.png). Physical scaling and assistive technology remain open. Editor and layered checks ran under compiler activity. The [direct comparison](windows/vs81-direct.jsonl) deferred before sampling, leaving no activation score.

The [release recorder panel](windows/panel/indicator.json) exercised a 320 × 180 synthetic region, [countdown](windows/panel/countdown.png), shortcut pause, button resume, shortcut stop and exit with both audio inputs off. It reported 2.07 s saved, 62 duplicates on a static scene and zero drops. The [driver](../../../tests/indicator7.py) checked status and file presence only. Its active client readback had zero intensity range, leaving active strip appearance and the saved MP4 contents unverified.

## Recorder scenarios

The [five media attempts](windows/media.jsonl) used a [test entry point](../../../src/bin/kirizen-recorder.rs) into the engine. The moving trials paired a covered DXGI desktop with controlled non-default WASAPI loopback, pause and resume. No microphone was selected.

| Attempt | Result |
| --- | --- |
| 640 × 360 Auto, 4 s | Failed after 31.25 s. NVIDIA H.264 negotiation was logged, with no loopback or pause acknowledgement. The [engine](../../../src/record/engine.rs) reports the same stall error for several paths, including readiness and completion timeouts. Cause unresolved. |
| 320 × 180 GIF, 3 s | [ImageMagick checks](../../../tests/record7.py) found 30 exact RGB frames at 100 ms each. |
| 3840 × 1080 pointer exclusion | Failed after 34 moves. [DXGI](../../../src/record/desktop.rs) could not establish separate pointer metadata after 1,994 ms and refused capture. |
| 640 × 360 Software, 4 s | 120 decoded frames, 119 changes, zero drops. Encoder identity unmatched. Peak absolute pulse offset 42.13 ms. |
| 640 × 360 Auto, 12 s | NVIDIA H.264, 360 decoded frames, 358 changes, one duplicate, zero drops. Peak absolute pulse offset 55.40 ms. |

Both completed MP4 trials requested 30 FPS and logged a frozen active clock during pause. The [separate Media Foundation reader](../../../tests/video7.rs) checked H.264 motion indices, increasing timestamps and stereo 48 kHz AAC decoded to PCM with 1 kHz pulses in both channels. The desktop rows label the first decoded video timestamp at or after each active second as a flash. These offsets cannot establish synchronization to physical flashes, sustained frame rates or resolution of the owner's audio incident.

[Missing packets](windows/veto.txt) blocked publication. [Interruption and collision](windows/interruption.jsonl) left the destination unchanged and terminated the child. The collision left a 258,834-byte incomplete stage. Treat incomplete files as sensitive.
