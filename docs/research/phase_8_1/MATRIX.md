# Windows 0.1.1 · Verification changes since 0.1.0

This table extends the [Phase 8 capability inventory](../phase_8/MATRIX.md). Retain its dated results only for unchanged components and test conditions. The [release decision](../PHASE_8_1_REPORT.md) covers this exact private candidate. Automated means checked logic, native means Windows execution, decoded means an independent reader checked output, and reviewed describes a source or evidence inspection. A fixture refusal remains a failed attempt even if withholding output protected the user.

| Capability | Current evidence | Limit |
| --- | --- | --- |
| C1–C6 screenshot and overlay | [Native direct](smoke.jsonl) checked reverse, one pixel, seam, cancellation, collision, repaint, focus, display change message, pointer loss, held input and empty selection. [Portable](portable.jsonl) checked frozen scene outside hints. | No new topology or HDR support. Other modes retain Phase 8 scope. |
| Editor and export | [Five independently decoded edits](editor-functional.jsonl), [live resize](resize.jsonl), actual, manual and Fit. Portable exact PNG pixels. [Synthetic profiles](profiles.txt), [independent readers](decode.txt) and [54 PNG checks](png.jsonl) include checked dimensions, transparent output and redaction. | Synthetic and host-specific. No new claim for fonts or color management. |
| Clipboard | [Native preparation](prepare.txt), [contention](contention.txt) and [ownership logic](gate.txt). Previous owner paste acceptance unchanged. | Three destructive isolated-station tests blocked. No cloud assurance. |
| English and Russian OCR, history and stitching | [Profiles](profiles.txt) include 3 exact recognitions per language and synthetic stitching. Default history and explicit opt-in unchanged. | Prior browser evidence only. No blocked-network or clean-install OCR claim. |
| Settings and registration | [Native settings](settings.jsonl) covered keyboard, theme, migration, persistence, rebinding rollback, shell restart callback and tray disable. [Worker lifecycle](lifecycle.jsonl) covered busy, collision, missing worker and shutdown. | No real Explorer restart or sign-in changes. |
| Tray | [First attempt](tray.jsonl) timed out selecting Exit via End. [Targeted mnemonic](tray2.jsonl) passed with verified child status. Escape, capture, stop and parent loss released the right resources. | Injected callback and targeted keys. Physical Explorer interaction untested. |
| Recording preferences and consent | [Nine native scenarios](preferences.jsonl) and [bilingual controls](controls/controls.jsonl) cover defaults, restoration, unknown IDs, conflicts, shortcuts, format changes and cancellation. [Privacy review](PRIVACY.md). | No enabled physical microphone. Endpoint IDs are private. |
| System playback and pause | [Real controlled loopback](media-audio.jsonl) through WASAPI, native H.264 and AAC, independently decoded. [Audio review](AUDIO.md) covers the controls and restart. | One endpoint and driver, generated video input. Owner incident unresolved. |
| Quiet and missing audio | [Quiet fixture](media.jsonl) saved with warning, decoded zero PCM. [No packets](veto.txt) withheld the name. [Unit cases](gate.txt) cover stale times, gain, cancellation, gaps and pause resets. | Injected data and clocks. No physical hot unplug test or promise of continuous audibility. |
| Microphone and simultaneous streams | Source selection, format and gain reviewed. Automated mixing and clipping checks. | **Blocked** pending authorized, controlled capture source. No microphone activation. |
| Recording controls | [Native console](panel/indicator.json) exercised region, countdown, pause, resume, stop and exit with audio disabled. | The ordinary console's file was not independently decoded. Media tests below use the test entry point to production code. |
| H.264, GIF and DXGI | [Short trials](media.jsonl), [25-second trials](media-duration.jsonl) and [summary](recording-summary.jsonl). Identifiable 1080p motion. NVIDIA MFT identified in Auto. Software preference decoded. [GIF exact pixels](gif.json), dimensions and total timing checked. | No sustained unique frame-rate guarantee. Software transform name unresolved. Dual-display exclusion failed to establish separate pointer metadata. No isolated windows. |
| Publication | [Native controller faults](interruption.jsonl), [same-length replacement and handle tests](gate.txt), [symlink to original](symlink.txt). | Trusted local directory required. No crash recovery or hostile-writer guarantee. |
| Packaging | [Four portable programs](portable.jsonl), [artifact probes](tamper.jsonl), [reviewed inputs](inputs.json), [cabinet and tables](msi.txt), [PowerShell syntax](package.txt). | [Guest lifecycle](../../../packaging/LIFECYCLE.md), standard-user operation and offline machine unavailable. No publisher signature or trusted update. |
| Distribution | [Independent review](RELEASE.md), [prior dependency inventory](../phase_8/advisories.json), [current qualification](REVIEW.md). | Separate approval of licensing, compatibility and update trust required before publication. |

## Opt-in Rust tests

Cargo skipped 16. All 15 earlier cases remain applicable. One new symlink case requires file symlink capability. The three clipboard cases needing private-station ownership are clipboard::tests::isolated_failures, clipboard_once and clipboard_series. Windows denied that isolation previously. None was run on the interactive clipboard.

- Five application cases cover codec, editor history, OCR, redaction and stitch profiles.
- Three output cases cover clipboard contention, DIB preparation and PNG series.
- Two media entries are synthetic_recording and decode_recording. Record individual outcomes by scenario. A passing harness on one scenario does not override the recorded cursor refusals.
- The additional native symlink case ran without policy or privilege changes.
- The [two covered desktop cases](layered.jsonl) checked three fault rounds and all 48 source and crop RGB comparisons, using the synthetic layered window. No capture latency score.
