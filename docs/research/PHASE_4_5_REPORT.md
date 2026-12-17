# Combined Phases 4–5 · Windows editor and still-image capture

**2026-12-17 · Windows x64 · submitted for review.** From clean `bc0780a` on main. The application now opens a selected crop or explicit local PNG in a native editor. [Still-image coverage](phase_4_5/PARITY.md) is partial. Both activation objectives remain missed. Native checks ran on the final release. The final Rust test rerun was denied admission after an earlier passing run. No Phase 6 work.

## Run and inspect

Keep these executables together in the trusted release folder.

| Local executable | Use |
| --- | --- |
| `.\target\release\kirizen.exe` | Select on the frozen desktop. Ctrl+E edits, Ctrl+C copies, Ctrl+S saves, Enter uses the configured action, Escape cancels. Append `--open` to choose a local PNG. |
| `.\target\release\kirizen-settings.exe` | Capture offers Edit, Ask, direct outputs, delay and Open PNG. Existing preferences load without a new schema. |
| `.\target\release\kirizen-listener.exe` | Optional resident activation. Defaults are Ctrl+Alt+F8 to capture and Ctrl+Alt+F9 to quit. Close editors separately. |

See the [user guide](../../README.md#capture-on-windows-11) for the controls. M selects the pointed-at display, A selects all, W suggests visible window bounds, R recalls a rectangle in a running listener, Z magnifies and F traces a freeform selection. White fills the exterior. W includes any occluders. All modes require the same eligible visible SDR desktop.

## Decisions and ownership

[ADR 0006](../adr/0006-windows-editor.md) proposes the implemented native editor. Edit moves only the owned crop after releasing the frozen desktop and capture guard. Another activation can run while a document remains open. Skip editor creation on ordinary capture. No pixel transport, new dependencies or separate editor host. The original, bounded command log and flattened image live in the worker. Commands include pen, highlighter, original-pixel eraser, line, arrow, filled or outlined shapes, Unicode text, crop, nearest-center resize and clockwise rotation. Zoom and pan affect only display. Unsaved closure defaults to keeping the document. Copy never marks it saved.

Engineering choices pending review include session-only rectangle recall via bounded window messages, opaque white freeform and PNG alpha treatment, single-line GDI text, [document budgets](../ARCHITECTURE.md#selection-and-editing), synchronous replay, and keyboard-first capture shortcuts. Reusable image coordinates and command data avoid native handles. Linux still needs portal grants, compositor-aware selection, font metrics and clipboard lifetime work. No assumption of desktop-global coordinates outside Windows.

### Delegation and centralized execution

Four runtime slots allowed the lead and up to three concurrent specialists. Fourteen distinct assignments ran in overlapping waves. Portable model and geometry preceded dependent painting and shell integration. Fixture authors used the agreed controls. Reviewers then inspected source and existing evidence.

| Exclusive specialist assignments | Scope |
| --- | --- |
| document45, raster45, text45 | Document replay and transforms, stroke and shape coverage, native glyph masks respectively |
| toolbar45, canvas45 | Toolbar and canvas paint. Raster handoff preceded dependent preview changes. |
| modes45, lasso45 | Monitor and window helpers, then freeform. Sequential overlay ownership before lead integration. |
| input45 | Bounded local PNG import |
| captureqa45, editorqa45, workflowqa45, perf45 | Separate mode, editor, lifecycle and measurement drivers |
| listener45, review45 | [Listener investigation](phase_4_5/LISTENER.md) and [independent source and evidence review](phase_4_5/REVIEW.md) |

The lead owned shared contracts, settings, localization, session handoff, delay, recall, editor event routing, viewport, listener integration, corrections and documentation. No concurrent writers or extra worktrees. Specialist handoffs were execution-unverified. No observed centralized execution violation. The lead alone ran formatting, BuildMgr, all native checks, replay, repository verification and archive creation.

## Integrated verification

[Reproduction commands](../TESTING.md#production-application) use frozen dependencies, Balanced admission and one managed job at a time. Preserve the hash-matched 3.2 release before building. Use separate disposable preferences for every suite. The legacy product harness calls the current build “32” in its host records. Use the actual hashes. The performance driver explicitly labels 32 and 45.

- **Passed before final corrections** — 56 release Rust tests, eight ignored fixture-dependent checks. Covered checked geometry and resource limits, command replay and branching, eraser transforms, raster coverage, Unicode, viewport, malformed PNG and limits, config migration, output and clipboard ownership. Reused the existing PNG and Windows bindings. Frozen Cargo metadata still reports MIT-compatible alternatives, Zlib and the additional Unicode-3.0 notice for unicode-ident. Manifest, lockfile, clipboard publisher and experiments unchanged.
- **Corrections** — compiler diagnostics caught a missing raster bound binding, chunk conversion and a collapsible condition. Review also led to PID-matched countdown shutdown, installation peer checks before disclosing rectangle geometry, matching mouse releases, pending keyboard stroke commit before output and restoration of the hint area before matte composition.
- **Final source** — formatting, strict release Clippy with timing and all targets, diagnostic and ordinary frozen release builds passed. Four Clippy invocations including two diagnostic failures, one admitted Rust test run and two builds. An eighth BuildMgr request for the final full Rust rerun timed out before execution. Queue 0.007 s, admission 300.303 s, 1,291 MiB RAM free for 1,536 MiB required, no managed runtime. No retry or bypass. The conditional subsequent rebuild did not run. Hash checks confirmed the three existing release files still matched the native fixtures. Full post-correction Rust rerun remains open.

### Native checks on the measured binaries

- [Selection](phase_4_5/modes.jsonl) passed 17/17 requests across both modes, with 14 independently decoded PNGs. Included each display, all screens, a negative-coordinate window with a visible occluder, freeform, reverse seam adjustment, magnifier restoration, previous rectangle and absence, injected display change, cancellation and a changed scene during a three-second delay. The [extra panel test](phase_4_5/panel.jsonl) checked every pixel under the old dimensions strip and a decoded 30×30 matte crop.
- [Editor](phase_4_5/editor.jsonl) passed 5/5 explicit opens, dirty-discard refusals and exports. All five decoded through GDI+. Two full sequences checked English/light and Russian/dark, annotation samples including Cyrillic, zoom, pan, reverse crop, rotation and resize against transformed actual-size pixels. Three simpler runs used a separately computed brush oracle. The fifth saved a pending keyboard mark. No original file changes. Font samples establish placement and visibility on this host only.
- [Workflow](phase_4_5/workflow.jsonl) passed 3/3 including Ctrl+E, configured Enter, a second capture during editing, shutdown preserving unsaved work, two original seam PNGs and F9 during countdown. [Smoke](phase_4_5/smoke-retry.jsonl) passed 11/11 including single pixel, file collision, canceled save, repaint, focus and pointer loss, held input and empty selection. [Lifecycle](phase_4_5/lifecycle.jsonl) passed four requests plus duplicate registration and missing worker. [Recovery](phase_4_5/recovery.jsonl) deliberately ended a controlled worker with code 43 and confirmed a subsequent clean exit. [Repeat](phase_4_5/repeat.jsonl) exercised the tray and successive requests. No remaining Kirizen process at inspection.
- [Settings](phase_4_5/settings-retry.jsonl) exercised English/Russian, keyboard navigation, Edit and delay persistence, appearance, migration, conflict rollback, rebind, injected Explorer message, tray and stop. [Hints](phase_4_5/hints.jsonl) checked 24 changes. [Routing](phase_4_5/routing.jsonl) used contention without reading or replacing personal data. Prior Enter → Paint after exit remains accepted. No new clipboard success, independent RGB readback or sync claim. No startup or display changes.
- **Preserved failures** — [active-input guard](phase_4_5/workflow-preflight.jsonl) stopped before launch. The [initial editor series](phase_4_5/editor-initial.jsonl) had two successes then an oracle mismatch after modal dismissal. Immediate screen samples still differed in 88,266–156,473 channels on subsequent runs before converging. Wait for correct brush pixels before comparison. [Initial settings](phase_4_5/settings.jsonl) timed out on foreground. The retry used a synthetic backing window. [Initial smoke](phase_4_5/smoke.jsonl) stopped after one pass when the next fixture was uncovered before launch. No compromised scene was saved. These incomplete runs are excluded from the named complete series above.

## Performance under load

six-core x64 CPU, 16 GiB class, discrete NVIDIA GPU. Windows build 26300. Two 1920×1080 SDR displays at 96 DPI, x = −1920 and 0, 74.973 and 144.001 Hz. Release x64, temporary portable copies, fresh worker each time. Cache state unknown. No project compilation during measurements. Spot checks for other compilers were clear. CPU was very busy. GPU endpoint samples were 18–21% with disk queues 0–1 during the comparison. No continuous attribution.

[Direct](phase_4_5/direct.jsonl) alternated versions by synthetic scene. [Resident](phase_4_5/resident.jsonl) reversed order after three requests per build. Each row has six successes, zero failures or timeouts. All distributions use nearest rank, sorted observation number ceil(p × n). At this size p95 and descriptive p99 equal maximum. [Replay](phase_4_5/summary.json) retains all observations. Times in ms.

| Mode and worker | Host busy, batch | First observed dim markers p50 / p95 | Selection response min / p50 / p95 | Escape to exit p50 / p95 |
| --- | ---: | ---: | ---: | ---: |
| Direct 3.2 | 97.33% | 171.96 / 238.71 | 154.05 / 192.59 / 251.57 | 24.53 / 33.04 |
| Direct 4–5 | 97.33% | 199.42 / 298.91 | 154.25 / 212.87 / 318.87 | 31.60 / 36.54 |
| Resident 3.2 | 92.82% | 140.61 / 244.57 | 140.86 / 152.92 / 256.53 | 27.38 / 40.21 |
| Resident 4–5 | 92.82% | 175.74 / 235.22 | 161.67 / 189.82 / 254.72 | 32.63 / 44.11 |

**Missed** both 50 and 16.7 ms, 0/6 observed passes at either target per mode for each build. QPC brackets process launch or injected hotkey through visible selection feedback. The cross-seam drag follows foreground and two known dimmed pixels. Sampling a white border demonstrates a response by that time. Physical keypress, earliest readiness and scanout remain unknown. Median marker reads alone took roughly 7–8 ms. No correction subtracted.

**Regression risk** Both response medians increased. Within-pair median differences were +5.35 ms direct and −1.02 ms resident, with the new worker earlier in 2/6 and 3/6 pairs respectively. Direct down-to-response rose from 12.71 to 18.99 ms median. Resident changed from 12.59 to 12.46. Worker median lifetime CPU stayed at 93.75 ms in all four groups. Direct launch medians were 7.39 and 7.41 ms, first calls 122.48 and 151.26 ms. The worker grew by 203,776 bytes, while median active private WS increased 52 KiB direct and 44 KiB resident. Editor construction is gated by explicit action. Neither the binary growth nor host scheduling can be assigned a specific delay from this evidence. Historical [3.2](PHASE_3_2_REPORT.md) medians of 109.47 and 111.83 ms under different loads are context only. A lower-load paired run would help separate the launch and first paint risks. More saturated repetitions would not settle causality.

**First use** [Three diagnostic requests](phase_4_5/timing.jsonl) completed without failure. The first launch call lasted 674.60 ms. Main was reached at 692.95, pixels at 745.73, window marker at 758.86, submit at 782.59 and response at 805.42. Later launches took 8.00 and 7.25 ms approximately. Settings read p50/p95 was 0.31/0.40, acquisition 52.36/53.66 and pixels to submission 45.75/51.63. These intervals overlap the external timeline. The first stall largely preceded application code. The earlier roughly nine-second delays did not recur here. No tracing evidence isolates loader, disk, security software or scheduling.

**Editor** [Five completed trials](phase_4_5/editor-summary.json), zero failures in this run, 96.47% median CPU load. Launch through a matching central sample p50/p95 347.11/378.28 ms. Pen down through a visible preview pixel 28.58/30.26. Ctrl+S through file observation 6.11/8.93. Two outputs were 130×230 and three were 480×272. File publication includes automation and scheduling. No disk durability or drag frame-rate claim. Separately Ctrl+E and configured Enter through dirty window and control detection took 166.83 and 143.04 ms including observer work. This boundary does not prove display readiness.

### Resources

[Listener screen](phase_4_5/resources.jsonl) used five-second settles and five one-second-spaced snapshots per state. Two real capture cancellations per operating state, six successes. Private WS p50/p95 were identical within each state. Zero CPU ticks, cycles and context-switch increments recorded between first and last samples. No long-term wakeup or leak guarantee.

| State | Private WS KiB | Handles / threads | Samples ≤1 MiB |
| --- | ---: | ---: | ---: |
| Fresh minimal | 808 | 88 / 4 | 5/5 |
| Minimal after work | 856 | 93 / 4 | 5/5 |
| Fresh tray | 1,036 | 130 / 4 | 0/5 |
| Tray after work | 1,060 | 132 / 4 | 0/5 |
| Same PID after disabling tray and two captures | 848 | 89 / 4 | 5/5 |

The 3.1 to 3.2 increase was already visible at registration. [Static review](phase_4_5/LISTENER.md) identifies hidden window and input-service costs as candidates. The bounded settings parse buffers are temporary. Minimal module lists excluded Shell32. Tray activation loaded Shell32, Shcore, Shlwapi and Windows.Storage. Those were absent after removal in this run. A separate immediate settings sample still reached 1,376 KiB after disabling. Keeping the same registration avoided a shortcut race and the measured settled process recovered. No forced restart or trimming. The tray option exceeds the target. For a fresh minimal process, disable tray, stop and start the listener from Settings. The configured shortcut persists but reservation lapses during a stop.

Worker peak total WS p50/p95 was 58,232,832/58,437,632 bytes direct and 57,663,488/58,368,000 resident. Sampled resident listener plus worker private WS 35,377,152/35,479,552 bytes. Editor private WS at initial/undo/redo p50 was 4,816,896/4,841,472/4,841,472 bytes, peak total WS through save 17,932,288/18,661,376. These snapshots include the process and cannot isolate exact history allocation. The [command cap test](../../src/editor/document.rs) checks admission and replay. No aligned aggregate peak for multiple simultaneous editors, GPU allocation trace or large-document latency distribution.

## Acceptance and remaining limits

Reference inventory identified Microsoft.ScreenSketch 11.2609.15.0. The [matrix](phase_4_5/PARITY.md) separates vendor documentation from observed Kirizen behavior. The reference can publish or save automatically, so no reference capture on this personal desktop. No full parity claim. WGC isolation remains conditional. OCR, recording, history, Linux backends and secure redaction are outside this work.

Mixed DPI, rotated or HDR hardware, additional adapters, high contrast, Narrator, touch, conflicting simultaneous mouse releases, 5/10-second waits, actual Explorer restart, explicit picker import and edited clipboard handoff still need coverage. Freeform vertices use grid corners, so choose a rectangular mode when the very last desktop row or column matters. The 900×550 logical layout needs small-screen review. Large replay, encoding and decoding are synchronous. Windows setup and personal clipboard data were left alone.

### Optional owner checks

1. Open a disposable PNG in both languages. Draw, place Cyrillic text, rotate, resize, zoom, undo and redo. Refuse discard once, save under a fresh name and reopen.
2. Select across the seam with Ctrl+E, leave the editor open, capture again and quit the listener. Confirm unsaved work survives.
3. Try W with overlapping windows, F over the hint and Z near an edge. Inspect the preview and saved crop. Try Escape during a delay.
4. Only if willing to replace clipboard contents, copy an edited image and paste into Paint after closing the editor. Check focus and controls at your preferred scaling.

## Delivery record

- `99eee48` production implementation and scope
- `5555944` fixtures, evidence, parity matrix and independent reviews
- Final documentation commit and delivered HEAD can be read with `git log -1 --format=%H -- docs/research/PHASE_4_5_REPORT.md` at delivery. The handoff supplies its actual hash to avoid self-reference.

Review archive location is `../kirizen-phase-4-5-review.zip`. Validate its entry set, CRCs and every uncompressed Git blob ID against the delivery commit. Executables are local release outputs and excluded from the archive. No push.
