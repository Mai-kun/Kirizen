# Windows 11 x64 capability matrix · revision 4

This inventory extends [revision 3](../phase_7/PARITY.md) from Kirizen `430f6b2` through the local Phase 8 changes. The historical comparison remains Snipping Tool 11.2609.15.0 on Windows build 26300 and selected offline ShareX tasks. Overall parity remains open.

The route column describes implemented behavior from source. Evidence codes identify historical observations for the named cases only. **U** means automated logic or component test, **N** native workflow, **D** independent decode or readback and **O** owner observation. Numbers identify the [4–5](../PHASE_4_5_REPORT.md), [6](../PHASE_6_REPORT.md) or [7](../PHASE_7_REPORT.md) build. See the [Phase 7 test transcript](../phase_7/gate.txt) for ignored tests and the [evidence review](../phase_7/REVIEW.md) for limits.

**Phase 8 checks are pending unless the [candidate report](../PHASE_8_REPORT.md) records a result for the case.** Use the IDs below to reconcile reruns. Keep blocked, failed, skipped and unsupported cases distinct. Native evidence generally covers two 1920 × 1080 SDR displays at 96 DPI, with the left screen at −1920. Use only disposable profiles and synthetic fixtures. A successful save message alone leaves output verification open.

## Activation, persistence and UI

| ID | Route and recovery | Historical evidence | Phase 8 checks and gaps |
| --- | --- | --- | --- |
| A1 | Launch `kirizen.exe` once. Duplicate capture exits 2. Escape cancels. Close independent windows separately. | N4–5 [lifecycle](../phase_4_5/lifecycle.jsonl) and [worker recovery](../phase_4_5/recovery.jsonl) | Check missing siblings, concurrent requests, cancellation and last process exit after errors. |
| A2 | Listener capture Ctrl+Alt+F8 by default, quit Ctrl+Alt+F9. Remap capture in Settings. Busy requests can be discarded. | N6 [conflict rollback and persistence](../phase_6/menu.jsonl), N4–5 [edit during listening](../phase_4_5/workflow.jsonl) | Hold a conflicting chord, verify old and new bindings, repeats, quit and release. Check a second request during OCR, editing and output. |
| A3 | Optional tray offers capture, Settings, History, recorder and exit. Settings can start or stop listening without the tray. | N6 icon lookup, simulated Explorer callback and removal | Exercise every menu command, dismissal and repeated enable/disable. Actual Explorer restart remains separate. |
| A4 | Settings uses Ctrl+Tab or Ctrl+Shift+Tab, Tab, Space and Apply. Close discards unapplied preferences. Portable marker selects settings beside the binaries. | N6 migration and reload, U7 corruption and concurrent saves, N7 [navigation and cancellation](../phase_7/ui-final/visual.jsonl) | Reopen after Apply. Check recovery in the UI, read-only profiles, relocation and language fallback. |
| A5 | Sign-in startup needs separate confirmation. Preserve an unrelated Run entry. | U7 exact startup command and unsafe path rejection | Inspect consent and cancellation. Persistent registration and actual logon remain outside automated checks. |
| A6 | English, Russian or system language. Light, dark or system colors, accent, motion, hints, notices and output sound. | U7 synthetic edges at 100–200%, N7 client renders and focus at 100% | Check keyboard reachability, contrast, long Cyrillic labels, scaling, Narrator and independent effects. Physical mixed DPI remains separate. |
| A7 | Minimal resident wait, optional tray, fresh worker per capture. | N7 [direct](../phase_7/paired/summary.jsonl) and [resident](../phase_7/extra/summary.jsonl) missed both activation objectives. Earlier tray menu exceeded 1 MiB private WS. | Repeat matched trials, including reversed order. Separate loaded regression, cold readiness and post-use idle under the [performance contract](../../PERFORMANCE.md). |

## Visible SDR capture

[Overlay](../../../src/overlay.rs), [session dispatch](../../../src/session.rs) and [selection fixture](../../../tests/modes45.py) define these routes. The freeze spans all eligible displays. Only confirmed output uses the crop.

| ID | Route and recovery | Historical evidence | Phase 8 checks and gaps |
| --- | --- | --- | --- |
| C1 | Click one pixel or drag either way. Redraw to replace. Arrows move, Shift+arrows adjust right or bottom. Focus, capture or display loss cancels. | N/D6 [smoke](../phase_6/final/smoke.jsonl) and [modes](../phase_6/final/modes.jsonl). Phase 7 native SDR pixel series inconclusive. | Decode corners and signed seam. Check held input, loss, topology rejection and recovery. |
| C2 | M selects the pointed monitor, A all displays, W visible window bounds. Drag overrides W. Occluders remain. | N/D4–5 [both displays and occluded window](../phase_4_5/modes.jsonl) | Recheck clipping, override and missing targets. No isolated or minimized content. |
| C3 | Z toggles the lens. R previews the prior rectangle with a running listener and matching layout. | N6 sample, restoration, recall and absent state | Check edge pixels, canceled output, stale layout and reset on listener exit. |
| C4 | Delay off, 3, 5 or 10 seconds. Escape cancels before freeze. | N4–5 changed scene at 3 seconds and listener quit during countdown | Exercise all durations and confirm fresh pixels or no capture. |
| C5 | F toggles freeform. Redraw invalid loops. Preview uses white outside the contour, PNG clears exterior RGBA. | U7 shape limits, N/D6 concave contour | Verify edge vertices, self-intersections, hidden color and flatten refusal. |
| C6 | Enter follows Copy, Save, Both, Ask, Edit or OCR. Ctrl+C, Ctrl+S and Ctrl+E override. Escape dismisses Ask. | U7 dispatch, N6 configured editor and override | Exercise all menu branches, canceled Ask and independent partial outcomes using an isolated clipboard. |
| C7 | S takes the first live frame of a rectangle. Confirm and scroll manually. Ctrl+Alt+F6 adds, Ctrl+Alt+F7 finishes, Ctrl+Alt+F5 cancels. | N/D7 [two frames, 80-row shift and cancellation](../phase_7/flow.jsonl). U7 ambiguous seams | Check duplicate end, changed target, conflicts, fixed rows, 32-frame and 120-second bounds. Retry failed joins with smaller shifts. |

## Editor and outputs

The [editor](../../../src/editor/mod.rs) keeps one document per window. [Editor gestures](../../../tests/editor45.py) and [output fixtures](../../../tests/output7.py) cover different controls. A UI sample proves only the observed pixels.

| ID | Route and recovery | Historical evidence | Phase 8 checks and gaps |
| --- | --- | --- | --- |
| E1 | Ctrl+E starts dirty. Settings Open PNG or `--open [absolute-path]` loads a local PNG clean. Cancel picker or refuse discard to retain work. | N/D4–5 [five explicit opens and saves](../phase_4_5/editor.jsonl), U7 malformed inputs | Exercise picker, oversized, truncated and animated files. Verify original unchanged and close prompt after failed output. |
| E2 | Tab selects controls, F6 focuses canvas, arrows move, Shift enlarges steps, Enter or Space starts and ends a mark. Escape abandons a gesture. | N/D4–5 saved pending keyboard mark | Check keyboard-only drawing, field shortcuts, focus return and cancellation. |
| E3 | Pen, highlighter, eraser, line, arrows, rectangle, ellipse, text and numbered Step. Set stroke, fill, opacity, palette or hex where applicable. | N4–5 basic marks and Cyrillic text, N6 [steps and arrows](../phase_6/final/ui/visual.jsonl), U7 raster | Compare decoded marks, alpha, overlapping strokes, transformed erasing and step numbering after undo. |
| E4 | Crop, Ctrl+R clockwise rotation and Resize change pixels. Ctrl+Z undoes, Ctrl+Y or Ctrl+Shift+Z redoes. | N/D4–5 reverse crop, rotate and resize. U7 branching and command limits | Compare replay, rejected edits, saved revision and 512-command boundary. |
| E5 | Wheel or Ctrl+plus/minus zooms. Middle drag or Pan moves view. Ctrl+0 restores Fit, Ctrl+1 actual pixels. | N7 [live resize](../phase_7/resize.jsonl), N4–5 pan | Confirm anchor and unchanged export after manual zoom, DPI changes and repeated sizing. |
| E6 | Blur and Pixelate are reversible effects. Undo filters before Redact. Drag, confirm and export a fresh opaque PNG. Switch tools to resume ordinary outputs. | N/D6 [decline, guard and mask](../phase_6/release.jsonl), D7 [twins and chunks](../phase_7/decode.txt) | Decode edges and transparent twins. Verify ordinary output and OCR guards. Source, undo and earlier history survive. |
| X1 | Ctrl+C requests an image. Confirm white flattening for alpha. A pre-transfer failure can offer PNG. Both tries copy before save. | [O prior Paint paste after exit](../../adr/0004-image-outputs.md), U7 preparation. Phase 7 transfer skipped. | In isolation verify exclusion marker, busy and partial failure, after-exit pixels and no automatic retry after transfer. Never replace a personal clipboard. |
| X2 | Ctrl+S saves PNG. Use a fresh local name or configured folder. UTC templates accept `{date}`, `{time}`, `{mode}`, `{width}`, `{height}` and `{seq}`. Collisions never replace a file. | U7 naming and destination races, D7 [54 PNG reads](../phase_7/png.jsonl) | Verify expansion, sequence exhaustion, Unicode, forbidden paths, canceled picker, disk failure and stage cleanup. |
| X3 | Explicit JPEG quality 1–100 with white matte confirmation or lossless WebP with alpha. These exports leave the PNG saved revision unchanged. | N/D7 [Unicode export](../phase_7/output.jsonl) and gradient decodes | Reopen both, check color error, alpha and hidden RGB. Exercise refusal, collision and codec size limits. |

## Offline tools and history

| ID | Route and recovery | Historical evidence | Phase 8 checks and gaps |
| --- | --- | --- | --- |
| L1 | P in rectangle mode or editor Sample opens a lens with HEX, RGB and HSV. Editor can adopt the sampled color. | N7 [HEX and RGB](../phase_7/flow.jsonl), U7 HSV and edge pixels | Verify editor reuse, alpha rejection, HSV display, cancellation and isolated text transfer. |
| L2 | O on a selection or Ctrl+T in the editor opens installed English or Russian OCR. Select text, Ctrl+A, Ctrl+C or Ctrl+Insert, Copy selected or Copy all. | U7 Unicode offsets, N7 [both engines](../phase_7/profiles.txt) and [dark selection](../phase_7/dark.jsonl). No transfer. | Check both entry points, missing language, empty text, resize, busy dismissal and exact isolated clipboard contents. |
| L3 | History starts off. Apply opt-in to store original Copy, Save, Both or Edit selections before output. Direct OCR, sampler, scrolling and canceled Ask bypass insertion. | N/D7 [off, retention and reopen](../phase_7/flow.jsonl) | Check canceled save and redaction originals, disabled additions, failed insertion and enabled pruning at configured count, 30 days or 512 MiB. |
| L4 | History and files, tray or `--history` opens retained entries even when disabled. Preview, Enter to edit, copy, save PNG, confirm Delete or Clear. | N7 [bilingual previews](../phase_7/history/history.jsonl), N/D7 edit and deletion workflow, U7 stale entry handling | Verify each launcher, browser export, decline, stale preview and failed deletion. Disabling storage leaves existing files. |

## Local recording

See the [console](../../../src/record/ui.rs), [engine](../../../src/record/engine.rs) and [independent media reader](../../../tests/video7.rs). The Phase 7 [production panel](../phase_7/panel/indicator.json) and [decoded media](../phase_7/media.jsonl) used separate files. The reported missing sound is a release blocker. Synthetic muxing bypassed the endpoint path.

| ID | Route and recovery | Historical evidence | Phase 8 checks and gaps |
| --- | --- | --- | --- |
| R1 | Start the standalone recorder, Settings or tray. One console retains choices until closed. Cancel destination to return. | N7 [four UI combinations](../phase_7/controls/controls.jsonl) | Exercise all launchers, duplicate launch, listener independence, missing sibling, repeat session and reset on relaunch. |
| R2 | Drag and release a region or use arrows, Shift to resize, Ctrl for ten-pixel steps and Enter. Escape or right click cancels. | U7 signed seam and minimum size, N7 region cancellation and negative-origin recording | Verify keyboard and reverse-drag bounds by decoding the exact region. Test focus loss and too-small results. |
| R3 | Select a monitor or entire eligible desktop. Include pointer or request exclusion. Reopen after layout change. | U7 shape and seam logic. Two 3840 × 1080 cursor-exclusion attempts refused. | Verify each source and cursor mode, seam motion, pointer shapes, panel exclusion and source loss. Preserve refusals. |
| R4 | Countdown 0, 3 or 5 seconds. Stop cancels countdown. Panel or Ctrl+Alt+F10 pauses/resumes, Ctrl+Alt+F11 stops. Choose F6/F7/F10/F11 with Ctrl+Alt or Off. | N7 countdown, hotkey pause, button resume and hotkey stop | Check conflicts with listener and scroll, rebind, cancellation, close while active, pause exclusion and released keys. |
| R5 | MP4 H.264 Auto or Software, 30/60 requested FPS, 4–32 Mbps, scaled even dimensions through 4096 × 2160. | D7 samples, timestamps and skipped slots under load. No sustained rate guarantee. | Decode [indexed motion](../../../tests/moving8.py), compare repeats, drops, pause, active duration, overload and encoder failure. |
| R6a | MP4 playback audio starts off. Select a render endpoint and 25–100% gain. Check the device on silence. | O7 missing sound. D7 generated flash and AAC tone only. | Verify [isolated synthetic playback](../../../src/record/loop_fixture.rs), decoded tone, timing, missing packets, silence and device loss. |
| R6b | MP4 microphone starts off. Choose an input endpoint and 25–100% gain independently. | N7 default off. O7 microphone problem. No physical input qualification. | Verify synthetic input alone, denial and loss. Never sample a personal microphone or ambient audio. |
| R6c | Both selected sources mix into stereo AAC. A signal indicator records a detected peak. Missing signal can block publication. | U7 gain, saturation and timing. Physical combined capture unverified. | Decode distinct synthetic sources together. Check cancellation, clipping, gaps, post-resume energy and drift. A peak cannot establish sustained audio. |
| R7 | Silent GIF, fast or fine palette, 5/10/15 FPS, through 1280 × 720, limit 5/10/20/30 seconds. | N7 audio disabled, D7 30 generated frames at 10 FPS | Decode actual motion, colors, delays, duration and absence of audio. Check cap and MP4 switch-back. |
| R8 | Wait for finalization and no-replace publication. Failures may leave sensitive `Kirizen-*.incomplete.*` files. Retry to a new private destination. | U7 destination race and queue drain, N7 saved status | Test interruption, exhausted space, timeout, competing name, final decode, leftovers and process exit. |

## Release boundaries

Use the [security model](../../SECURITY.md) for offline operation, blocked egress, storage, notices and trust checks. Verify portable and installed layouts, standard-user lifecycle, upgrade, repair, rollback and removal against the candidate report. This inventory establishes no signing, updater or public release qualification. Linux implementation, isolated window capture, HDR capture, cloud workflows and arbitrary scripting are outside this Windows candidate.

## Phase 8 evidence reconciliation

Rows above enumerate implemented routes and audit questions. This section identifies actual checks. Source inspection covers the inventory. No evidence transfers to unlisted hardware by analogy. [Qualification](../PHASE_8_REPORT.md) governs release claims.

| Route | Current candidate observation | Boundary |
| --- | --- | --- |
| A1–A3 | [Direct](smoke2.jsonl), [resident](lifecycle.jsonl), [termination](recovery.jsonl) and [settings](settings.jsonl) exercise cancellation, busy rejection, registration collision, replacement after a killed test worker, rebinding rollback and tray menu cleanup. | [Initial smoke](smoke.jsonl) timed out with a hidden dialog. Retested with a 15-second dialog deadline. Injected Explorer callback only. |
| A4–A6 | Migration, persistence, English/Russian, appearance and keyboard checks in Settings. [Native UI captures](clients/visual.jsonl). | Sign-in registration inspected only. No startup or display changes. |
| A7 | [Hotkey and worker QPC](dispatch.jsonl), [direct](vs7-direct.jsonl) and [resident](vs7-resident.jsonl) activation. | High host load. Both latency targets missed. Post-menu memory missed. |
| C1–C5 | [17 native mode scenarios](modes.jsonl) including both displays, negative coordinates, previous-region session semantics, delay, visible window, lasso and export. Smoke includes seam, single pixel, held input and loss handling. | Injected topology and cancellation messages. Different monitors and actual device loss untested. |
| C6, X1 | [Locked clipboard routing](routing2.jsonl) exercises Enter, Ctrl+C and combined action failures without changing clipboard data. | Owner’s earlier Paint observation remains valid within scope. Fresh isolated publication, marker readback and synchronization behavior unverified. |
| C7, L1 | [Scroll, cancel and pixel picker](flow.jsonl) on synthetic fixtures. | Arbitrary sites and animation stability unqualified. |
| X2–X3 | Direct save, Unicode names, cancellation and collision checks. [Native additional formats](output.jsonl) with independent decode. | Ordinary JPEG and WebP limitations apply. |
| L2–L4 | [Light OCR](output.jsonl), [dark OCR](dark.jsonl), [history controls](clients/visual.jsonl), [history workflows](flow.jsonl) and browser captures. | Three exact synthetic OCR results each for en-US and ru. No personal data or actual clipboard publication. |
| E1–E5 | [Portable editor](portable.jsonl) read back a 480 × 272 source. [Visual run](clients/visual.jsonl) exercised filters, undo, step markers and double arrows. [Live sizing](resize2.jsonl) checked fit, manual and actual size. [Rust gate](gate.txt) includes viewport and keyboard focus regression. | Accessible names and Narrator behavior remain open. No blanket assertion that every tool was clicked on this build. |
| E6, X2 | [Image profiles](profiles.txt), [independently decoded synthetic outputs](decode.txt), [54 exact PNG checks](png-functional.jsonl). | Redaction protects flattened export only. Ordinary history deletion cannot ensure erasure. |
| R1–R4 | [Recorder controls](controls) in English and Russian, both themes, region cancel, destination cancel, [production countdown, pause, resume and stop](panel/indicator.json). Dual with pointer movement decoded. | No full single-monitor selector or cursor inclusion pixel verdict. Stationary-pointer dual exclusion also decoded. The active indicator image was unavailable. |
| R5 | [Generated and desktop recordings](recording-summary.jsonl). Independent H.264 reads, actual NVIDIA transform identity for Auto. | Software preference unmatched. Loaded short runs, 60 distinct frames/s missed. |
| R6a–c | [Signal and silence tests](gate.txt), [publication veto](veto.txt), [endpoint attempts](functional.jsonl), [metadata](paired.jsonl). | System playback integration blocked by isolation. No microphone or combined-source native recording. Synthetic PCM alone reaches AAC decode. |
| R7–R8 | GIF 30 images, 300 centiseconds. [Interrupted write and publication race](interruption.jsonl) preserved destination. | No general recovery, disk exhaustion or hot-unplug qualification. |
| Packaging | [Portable archive](portable.jsonl) extracted and launched. [MSI contents](msi.txt) match. | Unsigned. No native install or trusted update. |
