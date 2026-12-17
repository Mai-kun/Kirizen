# Phase 6 · Advanced offline still images

17 December 2026 · Windows x64 · Ready for owner review with open performance and compatibility findings. Stop before Phase 7.

## Result and owner acceptance

The three Windows executables now include local recognition, optional local history, vertical scroll joins, transparent selections, additional image outputs, native UI changes and new editing tools. The outstanding baseline test passed. The integrated gate passed within the coverage below. **Both activation objectives remain missed.** Registered-only tray memory fell below 1 MiB in a short screen. Opening the context menu took the listener above 1 MiB, even after tray removal. Isolated window capture remains unavailable.

The owner accepted the combined Phase 4–5 behavior qualitatively. Capture activation and editor opening felt fast. The shortcut-hint flicker was fixed. Drawing was perfectly smooth. Tools, Undo, Redo, zoom, panning, edited copy and PNG save, expanded capture modes, settings and tray worked correctly. The owner requested refinement of dated dropdowns and dotted focus marks, more differentiated editor buttons and a fix for the screenshot failing to follow live window resizing. This feedback describes the earlier release and supplies no latency measurements.

## Run and inspect

Keep these files together. No permanent integration is needed.

| Path | Operation |
| --- | --- |
| `.\target\release\kirizen.exe` | Select a region. Enter follows the configured action. Ctrl+C copies, Ctrl+S saves PNG, Ctrl+E edits. Escape cancels. Use --open for local PNG or --history for the local browser. |
| `.\target\release\kirizen-settings.exe` | Choose language, theme, shortcuts and Files preferences. Apply before testing changed preferences. |
| `.\target\release\kirizen-listener.exe` | Optional resident activation by Ctrl+Alt+F8 by default. Ctrl+Alt+F9 exits. Close editors separately. |

Inspect the synthetic [light editor](phase_6/final/ui/editor-light.png), [dark editor](phase_6/final/ui/editor-dark.png), [light settings](phase_6/final/ui/settings-light.png) and [dark settings](phase_6/final/ui/settings-dark.png). The controller rendered a generated landscape in a disposable profile and read only the identified application clients. The four images matched the preliminary run byte for byte.

## Interaction, ownership and implementation

The [design](../DESIGN.md#phase-6-components) retains native keyboard and popup behavior. Custom-painted faces, list items, switch states, navigation and solid focus outlines replace dated defaults in settings. The editor uses grouped original line icons, localized tooltips, a visible active tool, distinct Save and Copy, context fields, steppers, swatches, hex and the Windows color picker. Shell menus, file and color choosers, some auxiliary dialogs and scrolling remain system controls. There is no new logo or web runtime.

**Resize defect reproduced and corrected.** The previous editor posted layout work that could remain pending in the Windows sizing loop. The earlier [failure note](phase_6/resize-before.jsonl) summarizes a controller timeout recorded retrospectively. The instrumented [control](phase_6/baseline.jsonl) did not show the expected indexed pixel during or after the drag. The window now updates viewport state synchronously on WM_SIZE and invalidates the displayed surface. Manual centers use differences of integer centers to retain one-pixel steps. Zoom never enters document history. Three final corner drags showed the expected pixel while held, p50/p95 40.18/40.65 ms, and passed post-release Fit, manual 125% and actual-size checks. See [two trials](phase_6/final/resize.jsonl) and the [resumed third](phase_6/final/third.jsonl). This probes one coordinate with tolerance and includes polling.

- New blur, pixelation, numbered steps, double arrows and source sampling share the existing command and raster pipeline. Filled and outlined shapes, Unicode text, geometry and erasing remain. Text stays single-line. A checkerboard represents transparency. Freeform masks preserve straight alpha in PNG and lossless WebP. The ordinary GDI path remains BGRX. JPEG and 24-bit clipboard output require consent to a white matte.
- Redact publishes a separate black-mask PNG only. Blur and pixelation are cosmetic. Undo them first. Canceling redaction leaves the document intact. Ordinary output is blocked while Redact remains active. Earlier copies and history are outside this guarantee. See the [security boundary](../SECURITY.md#offline-output-boundaries).
- Press P over a frozen pixel for a 9 × 9 lens and HEX, RGB and HSV values. Only the small sample survives into the picker. In the editor, sampling uses committed pixels. Escape leaves ink unchanged.
- O on a selection or Ctrl+T in the editor opens local Windows OCR. The installed engine runs only on request. English and Russian are offered with explicit errors for unavailable resources. The text can be copied explicitly. [Microsoft documents package identity as a desktop support requirement](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr?view=winrt-26100). Success in this unpackaged build does not guarantee portability.
- S on a rectangle starts manual scroll capture. After confirmation scroll a little and use Ctrl+Alt+F6 for another settled frame, F7 with those modifiers to finish, F5 to cancel. Enforce one visible target, topology, CPU byte limits, conservative seam checks, 32 frames and a 120-second interaction limit. A duplicate can stop acquisition early. No universal end detection or hidden window contents.
- Files offers JPEG quality, a bounded UTC name template and opt-in history. History defaults off. When enabled it can save the original selection before editing, redaction or later save cancellation. Disabling storage leaves existing items. Open history for preview, timestamp, dimensions, Edit, Copy, Save PNG, Delete and Clear. Collection is bounded and prunes on enabled use. Keep the directory private.

[ADR 0007](../adr/0007-offline-tools.md) records dependency choices, rejected alternatives and Linux implications. The lead chose settings keys compatible with version 1, 20 default entries, 30 days and 512 MiB, seven swatches, binary contour coverage, black on white for masked releases, JPEG 90 with 4:4:4, lossless WebP, stepwise scrolling and the initial budgets without separate owner direction. PNG remains the default. No model downloads, application networking, global settings changes, recording or Linux implementation. [Notices](../../THIRD_PARTY_NOTICES.txt) accompany the MIT project.

## Execution and independent review

The lead inspected the checkout, agreed contracts and coordinated 18 specialist assignments in waves with up to three concurrent specialists plus the lead. One writer per assigned file. After handoff the lead owned corrections, shared settings, naming, localization, routing, window events, viewport, release guard, tray and integration.

| Dependencies | Actual assignments |
| --- | --- |
| Pixel format and editor contracts | alpha6 on image, input, lasso and export. drawing6 on document, raster and paint. visual6 on editor toolbar. settings6 on the settings executable. |
| Bounded image, consent and action contracts | ocr6 on WinRT recognition and dialogs, color6 on sampling, codec6 on encoders, history6 on storage and historyui6 on browsing. |
| Signed rectangle and visible frame contracts | stitch6 on matching, scroll6 on target checks, capture and cancellation. |
| Integrated controls and release evidence | uiqa6 on synthetic client images, flowqa6 on scroll, picker and history, large6 on longer drawing and canceled release, outputqa6 on dialogs and OCR. |
| Source and evidence review | perf6 on Shell lifetime and timing, privacy6 on output and history risks, review6 on resize drift, picker cancellation, security and [independent evidence review](phase_6/REVIEW.md). |

All submissions were execution-unverified until the lead ran the checks. No subagent execution-policy violation was observed or reported. The lead serialized compilation through Balanced BuildMgr, used existing outputs for native tests and ran replay and packaging centrally. No build-manager limit change or push.

## Integrated gate

[Build excerpts](phase_6/builds.txt) and [reproduction procedure](phase_6/REPRODUCE.md) accompany the [analysis](phase_6/summary.jsonl).

- Unchanged 1925d04 passed 56 tests with 8 ignored after a 246.372 s queue and 1.525 s admission. This closes the missing Phase 4–5 rerun. Earlier integration diagnostics included a missing DPI import, unused import and strict fixed-size chunk lints. Corrected before delivery. The final strict lint waited 201.045 s in resource admission. Formatting, frozen all-target Clippy with warnings denied, frozen release tests and ordinary release binaries passed. **77 passed, 0 failed, 13 ignored** in the final suite.
- Five ignored worker profiles ran separately on the integrated test binary before the final picker ownership correction. The remaining eight require separate native or output fixtures. No blanket ignored-test run. Clipboard ownership, conversion, contention routing and injected failure logic were checked without replacing personal data. Earlier owner acceptance of paste after exit stands. Text copy, transparent paste, independent consumer readback and cloud behavior remain unverified.
- Final native [smoke](phase_6/final/smoke.jsonl) 11/11, [modes](phase_6/final/modes.jsonl) 17/17 and [workflow](phase_6/final/workflow.jsonl) 3/3 cover both monitors, signed seams, reverse drag, freeform RGBA decoding, output, failure and cancellation, editor ownership and listener exit. [UI](phase_6/final/ui/visual.jsonl) passed both languages and both themes, pointer and keyboard dropdown handling, filter undo, steps and arrows. [Settings](phase_6/menu.jsonl) passed migration, persistence, rebinding rollback, simulated Explorer callback, actual icon lookup and removal. Earlier release screens cover held inputs, repeated activation, failure recovery, stable hints and guarded Ctrl+C routing. No unintended Kirizen process remained.
- [Final workflows](phase_6/final/flow.jsonl) verified four cases including scroll cancellation, exact 320 × 320 joining after an 80-row shift, sampling, disabled history and one-record retention, reopen, delete and clear. No real third-party application was scrolled. [File and OCR controls](phase_6/final/output.jsonl) verified Unicode destinations, exact WebP, JPEG mean error under 0.21 per channel and a correct English result. Clean synthetic OCR matched 3/3 per language in [profiles](phase_6/profiles.txt).
- [Independent decoding](phase_6/decode.jsonl) found zero error on PNG and both WebP gradients. JPEG max error 5 at 60 and 4 at 90. Two inputs differing under the mask produced byte-identical releases with only IHDR, IDAT and IEND. The [large native release](phase_6/release.jsonl) blocked ordinary save after decline, then confirmed a new file, decoded exactly 36,381 black pixels in the requested rectangle and retained the original edit state.
- Preserve failed attempts. A stale browser-title check, internal visibility-group lookup, single-button ID assumption, wrong SetWindowPos argument count and obsolete assertion that Shell must remain loaded interrupted early controllers. Updated the checks and reran them. Temporary forced job cleanup on failed fixtures is recorded. An initial redirected test-harness pipe closed before execution. Python subprocess capture succeeded. Covered and active desktops stopped separate checks before input. Only the resumed, successful attempts enter the respective timing tables. No untested display arrangement is implied.

## Performance findings

Windows 11 build 26300, six-core x64 CPU, 16 GiB class, discrete NVIDIA GPU, dual 1920 × 1080 SDR at 96 DPI, x=−1920 and 0, approximately 75 and 144 Hz. Power and security settings unchanged. Prebuilt x64 release copies in disposable portable directories. No Kirizen build during measurement. Other system work was substantial. Idle counters, compiler checks, GPU and disk snapshots have limited attribution. Cache state unknown. Nearest rank, ceiling of p times n. p95 equals the maximum for small series. The numbers are milliseconds, including observation overhead. No physical scanout measurement.

| Matched workload | n per build | Phase 4–5 p50 / p95 | Phase 6 p50 / p95 | Failures |
| --- | ---: | ---: | ---: | ---: |
| [Direct activation to observed drag](phase_6/final/vs45-direct.jsonl) | 6 | 206.35 / 281.71 | 205.52 / 311.78 | 0 |
| [Resident activation to observed drag](phase_6/final/vs45-resident.jsonl) | 6 | 173.21 / 238.46 | 166.00 / 289.53 | 0 |
| [Indexed PNG opening](phase_6/pairs6.jsonl) vs [control](phase_6/pairs45.jsonl) | 5 | 439.08 / 732.62 | 524.79 / 661.93 | 0 |
| First editor stroke preview | 5 | 29.12 / 30.57 | 29.90 / 33.62 | 0 |
| Editor PNG publication | 5 | 6.58 / 6.89 | 5.13 / 9.84 | 0 |

**Activation missed** in 12/12 final candidate trials for both 50 ms and 16.7 ms. Median external first overlay markers took 191.74 ms direct and 153.88 ms resident. Whole-batch host utilization was 96.83% and 90.84%. Direct trial order alternated. Resident comparisons used three-request blocks. Median within-pair differences were +30.07 and −2.21 ms. Independent medians obscure this direct regression signal. The earlier preliminary worker had −3.46 and +2.03 ms paired differences. Phase 3.2 versus 4–5 [direct](phase_6/vs32to45-direct.jsonl) and [resident](phase_6/vs32to45-resident.jsonl) repeats under high load yielded −5.38 and +7.79 ms respectively. None establishes a consistent causal change.

The five editor pairs ran at median busy fractions above 99% for both variants. Launch alone shifted from 127.52 to 188.95 ms median. Replacing the binary in the disposable location for each pair can affect cache behavior. Separate earlier grouped trials showed 286.38 versus 349.70 ms opening at unequal 66.67% and 89.86% busy. The [worker](phase_6/imports.jsonl) grew from 594,432 to 1,070,080 bytes with codec and WinRT code. It imports WinRT support, but engine construction occurs on explicit use. The data cannot isolate a loader, toolbar or codec effect. Retain the risk for lower-load comparisons.

The [diagnostic worker](phase_6/final/vs45-timing.jsonl) took 9,993.09 ms to the first observed response. The launch bracket consumed 9,798.31 ms, main arrived at 9,834.23 ms and settings read took 0.28 ms. Subsequent launch brackets were 6.99 and 6.22 ms. Across the three diagnostic attempts capture took 62.19–113.23 ms and frame preparation 9.64–12.13 ms. The separate first ordinary editor launches were 8,832.60 ms preliminary and 880.59 ms final inside the outer bracket. Cause unassigned. No cache purge or security changes. Keep this instrumented series separate from release results.

| Additional workload | n | p50 / p95 ms | Interpretation |
| --- | ---: | ---: | --- |
| 3840 × 1080 pen down to preview | 45 | 12.66 / 21.78 | 96.37 max. Release to visible midpoint 6.79 / 13.49. One session under 80.99% load. |
| 200 strokes on that geometry | 200 | 0.0403 / 0.0812 | Internal commit only. Cached Undo 0.0004 / 0.0006. Command storage ended at 1,296,928 bytes. |
| Undo rotation with 200 marks | 3 | 18.05 / 19.28 | Synchronous replay remains costly relative to patches. Keep committed raster and bounded patch cache. |
| Synthetic row joins | 6 | 6.89 / 7.49 | 27,648,000 overlapping logical image bytes. |
| 1080p PNG, JPEG 60 and JPEG 90 | 3 each | 18.35 / 33.00, 66.13 / 71.17, 63.47 / 66.80 | Gradient. Output 139,789, 61,289 and 121,191 bytes. |
| 1080p WebP opaque and alpha | 3 each | 31.57 / 34.89, 39.56 / 44.55 | Lossless, 274,974 and 458,298 bytes. |
| English then Russian OCR | 3 each | 6.07 / 485.66, 7.62 / 14.05 | First English engine initialization alone 464.27 ms. Same process, one clean phrase per language. |

No failed profile iterations in the completed series. [Raw profile times](phase_6/profiles.txt) exclude the interactive file chooser. The final OCR UI took 78.46 ms from selecting English to observing the synthetic line, one trial. Process private WS grew from 11,206,656 to 11,710,464 bytes across recognition. Service memory unavailable.

### Memory and lifecycle

- [Short screen](phase_6/vs45-resources.jsonl), identical delivery listener hash. Five samples per state after five seconds, one-second intervals. Minimal 800 KiB before and 852 KiB after two captures. Tray 800 then 836 KiB. Tray disabled 836 KiB. Within each state p50 and p95 were equal and recorded CPU deltas were zero. All 25 observations met 1 MiB. Prior Phase 4–5 values were 856 and 1,060 KiB. The new listener releases its Shell module reference after synchronous registration. No long stable-idle or scheduler-trace claim.
- **Above target after menu use.** A separate transition saw 1,416 KiB after removal. The focused run measured 788 KiB minimal, 828 KiB registered and 1,340 KiB after each of three popup openings. Disabled readings were 1,344 KiB immediately and six seconds later. Handles went from 94 to 159 and stayed there. Text shaping, input and UI modules remained. This suggests bounded initialization in this sample. No proof of leak freedom or precise attribution. Restart the listener with tray disabled to obtain fresh minimal operation. No hidden helper or trimming.
- Final worker peak total WS p50/p95 in bytes was 57,991,168 / 58,630,144 direct and 57,901,056 / 58,626,048 resident. Sampled resident combined private WS 35,377,152 / 35,450,880. Peak total WS for the paired editor was 18,460,672 / 18,505,728. The 45-stroke session reached 49,728 KiB after redo and 107,512 KiB through masked export. Handles rose from 159 to 634 after the save dialog, then the worker exited. Repeated dialog use within one process needs further study.
- The synthetic scrolling session reached 64,196,608 bytes peak total WS through editor opening. Three history browsers sampled 1,662,976–1,671,168 bytes private WS. Peak total WS was 13,787,136 bytes at most. These observations include the whole process. They do not isolate component allocations.

## Remaining gaps and manual review

[Parity remains partial](phase_6/PARITY.md). Prior WGC access violations and unreliable closure make isolated capture unsafe to enable. W always means visible pixels. HDR, mixed DPI, rotation, multiple adapters, real Explorer restart, high contrast, assistive technology, long OCR jobs and broad third-party scroll targets lack native qualification. No Linux, recording, remote service, installation or update work was performed.

1. Open a disposable PNG, try Fit, 100%, wheel zoom and a corner drag. Test keys and tooltips in both languages.
2. Check drawing, filters, Step, sampling, Undo and exports. Redact a synthetic secret and inspect the new file independently.
3. Try a transparent freeform PNG. Copy on white only if willing to replace the clipboard. Review text recognition on your own offline examples.
4. Use S on stable nonsensitive content with overlap. Inspect each join. Test history only in a private folder if willing to store originals, then clear it.
5. Exercise the optional tray, then quit with Ctrl+Alt+F9. Confirm no capture or editor you intended to keep was discarded.

**Proposed Phase 7, awaiting authorization.** Define explicit local recording permission and sources, privacy indicators, cancellation, bounded queues, codec licensing, file recovery and separate microphone/system audio consent. No implementation here.

## Delivery record

Started at 1925d04. Commits 56c6c6d (scope), f670ec0 (implementation), a99adcb (tests), 163a5a9 (sanitized evidence), 1fe325e (canonical documents), then this report. Resolve the delivery commit with `git log -1 --format=%H -- docs/research/PHASE_6_REPORT.md`. The archive comment and final handoff identify the exact HEAD to avoid embedding a self-referential hash.

Review archive at `../kirizen-phase-6-review.zip`. Verify full paths, CRC and each blob against the committed tree. Release binaries stay outside the source archive. No push.
