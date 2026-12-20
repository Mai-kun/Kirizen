# Combined phases 9–11 · Linux implementation and cross-platform review

## Decision and scope

**Private experimental Linux builds available. Native qualification deferred. Windows release still blocked.** Both x86-64 programs built and ran under WSL2. A private Xvfb desktop exercised the screenshot, editor, clipboard, history, resident and recorder paths. The Wayland portal, PipeWire and Pulse-compatible capture paths compiled. A virtual display and generated PCM cannot establish native desktop or hardware behavior.

The owner authorized maximum practical Linux implementation alongside Windows 11 x64, which remains primary. The target distribution, compositor and desktop are undecided. Comprehensive qualification, desktop matrices, Linux tuning and subjective acceptance are deferred. No public release, installation, signing, update activation or push. No new OS, desktop, graphics or audio driver, system package or global development setting.

Use the [capability matrix](phase_9_11/MATRIX.md) to distinguish implementation, compiled paths, specific verified observations, partial behavior, runtime dependencies and unsupported features. The [independent review](phase_9_11/REVIEW.md) covers the trust boundaries and test limits.

## Deliverables and use

| Location | Contents |
| --- | --- |
| `../kirizen-phase-9-11-experimental\` | `native\kirizen`, sibling `kirizen-recorder`, accompanying notices, `kirizen-0.1.1-experimental-linux-x86_64.tar.xz`, `kirizen-0.1.1-experimental-linux-x86_64.AppImage`, SHA256SUMS |
| `.\target\release\` | Current Windows `kirizen.exe`, `kirizen-listener.exe`, `kirizen-settings.exe`, `kirizen-recorder.exe` |
| `../kirizen-phase-8-1-candidate-0.1.1\` | Previous unsigned Windows candidate preserved separately |
| `../kirizen-phase-9-11-review.zip` | Cumulative source, documentation and sanitized evidence. Git commit identifier in ZIP comment. Packages stay outside the source archive. |

On Linux extract the tar into a trusted local directory. Run `./kirizen --diagnose`, `./kirizen --settings` or `./kirizen`. Use `--listen`, `--quit`, `--history`, `--open` and `--record` for the other workflows. The AppImage accepts the same flags after granting execute permission. Read the [guide](../../linux/USAGE.md) and [host dependencies](../../linux/DEPENDENCIES.md) first. On Windows run the capture executable directly or the existing optional listener. No resident process is required for direct capture.

## Architecture and reuse

[ADR 0010](../adr/0010-linux-desktop.md) records the delegated choice of a private native interface over the existing Rust library. Durable pixel data stays in Rust. GTK 3, Cairo, Pango and the operating-system service bindings use C. This uses the installed headers and both display backends at the cost of more manual lifetime and layout review. No new crate, Rust lockfile change, network service or generalized platform trait. The Windows build keeps its original entry points, visible SDR validation, DIB overlay, input, clipboard, isolated recorder and settings dependencies.

The core shares image dimensions and byte checks, transparent masks, crop, the document and its command history, rasterization, transformation, redaction, PNG read and write, JPEG and WebP export, filename validation and stitching. The editor takes the crop after the full frame is released. Direct output avoids editor promotion. C views expire at mutation or drop. The native adapters own dialogs, windows, signals, glyph masks, clipboard lifetime, XDG storage and publication. Linux uses distinct desktop configuration, OCR, presentation, input, media timing, mixing and muxing code where the Windows paths were tied to Win32 or Media Foundation.

### X11 and Wayland

* Local XCB reads a 24-bit TrueColor root with a validated 32-bit layout. RandR 1.5 monitor rectangles and visible root-child suggestions are conditional. Server geometry is compared across readback. A display left of the primary still uses root-relative pixel coordinates. Separate screens are not joined. Occluders remain visible. XFixes supplies optional cursor pixels for recording. No shared-memory extension dependency or idle readback.
* Wayland uses session D-Bus Screenshot v2 interactive authorization. The importer bounds the returned local RGB(A) PNG and flattens portal alpha on black. Selection is local to the grant. There is no assumption of global pointer coordinates. A portal-created file may outlive the session and the UI warns before proceeding. No XWayland root retry. A [simulated Wayland environment](phase_9_11/mixed-session.txt) over Xvfb with no portal reported a working GTK display and unavailable X11 root. This checks routing only.
* Delay is cancellable before capture. The selector supports rectangular and freeform selection, transparent cutout, magnification, pixel adjustment, sampling, action overrides and on X11 a previous rectangle with matching topology. Manual scrolling uses a matching unobscured X11 target, explicit additions, joined image budgets and overlap checks, with up to 32 views and a 120-second addition window. If a join fails the user decides whether to keep earlier views.

### UI, output and lifecycle

English and Russian GTK settings provide capture defaults, delay, appearance, shortcuts, local folder and naming, sound, motion, history and optional login. Settings are versioned, bounded and replaced under a cooperative lock with stale-write checks. An unsupported version is preserved. Tool labels, selection actions, native focus and color choices use the [design rules](../DESIGN.md). Theme and language choices apply on subsequent launches.

The editor covers pen, highlighter, eraser, lines, arrows, filled and outlined shapes, Unicode text, blur, pixelation, steps, crop, resize, rotation, color sampling, undo, redo, saved-state handling and opaque masked PNG export. Fit, actual size, manual zoom and pan use a cached Cairo preview. Import is PNG only. JPEG requires an opaque result. Lossless WebP and PNG can retain alpha. Redaction protects only covered exported pixels. Annotations, original files, undo memory and historical originals remain sensitive.

GTK offers images and Unicode text while a visible owner is alive. Persistence after dismissal depends on external managers. X11 listener mode uses passive grabs, a session-only anonymous rectangle descriptor and a credential-checked quit route. Wayland uses GlobalShortcuts when granted. Optional Ayatana tray and confirmed XDG login are separate capabilities. Restart the listener for settings changes. No startup integration was enabled. A single UID can encounter cross-session lock contention. Use stable native paths for resident use.

Tesseract runs only on demand with fixed arguments, anonymous input and bounded outputs. No `/usr/bin/tesseract` or English/Russian recognition resources were available to qualify Linux OCR. History is off by default. When enabled it can preserve pre-edit originals. The private store has browsing, copy, editing, export, delete and clear actions, count, age and size retention. Disabling storage leaves existing items intact.

### Recording and audio

An on-demand recorder owns X11 root, monitor or rectangle acquisition, or a single portal ScreenCast monitor with optional image-coordinate crop. PipeWire requests mappable frames from the granted remote and bounds pending video to the latest frame. Cursor preferences require a supported hidden or embedded stream mode on Wayland. The worker paces by monotonic active time, skips late slots, reports losses and can reuse a previous frame. It checks interruption around acquisition and waits for resume without an idle worker timer. Blocking native calls can delay response. Controls remain visible and may enter the frame.

Host libav uses software libx264 MP4 at requested 30 or 60 FPS with optional AAC, capped at 4096 × 2160, two hours and 32 GiB. GIF uses 5, 10 or 15 FPS with no audio, capped at 1280 × 720, 30 seconds and 512 MiB. File limits are upper bounds. The recorder scales oversize output and rounds H.264 dimensions down to even sizes. It writes through an exclusive descriptor, finalizes, syncs and links from that inode without replacing a destination. Failed nonempty incomplete stages can survive.

The local Pulse-compatible server handles input conversion to 48 kHz stereo. Explicit monitor and microphone selections allow independent 0–200 percent gain. Microphone starts off and requires confirmation. Role, name and current server index are checked on open. Two-second rings, latency estimates, per-packet skew correction and saturation bound the mix. Zero-valued data is legitimate. A hole, source loss, timeout or excessive skew fails the recording. Resume reopens the requested sources. No physical endpoint was opened by the fixtures. Native acquisition, latency, channel routing and long-run synchronization remain unverified.

## Integrated gate and reproduction

[Testing](../TESTING.md#experimental-linux-gate) gives the procedure. The existing Ubuntu 24.04 WSL2 environment had GCC 13.3, the GTK and media development stack, Xvfb, xdotool and local AppImage tools. Linux Rust was missing. The lead staged Rust 1.100.1, Cargo, std, Clippy and rustfmt locally under `~/kirizen-9` using component hashes from the official stable distribution manifest. The build used isolated Cargo state with two workers at most. Windows and WSL build stages shared the single Balanced BuildMgr slot. No new Rust dependency. No admission denial. One earlier link spent 432.080 s queued and 0.796 s in admission, then 95.47 s managed runtime. The final Windows and Linux gate runtimes were 147.51 and 63.45 s. These are build measurements only.

| Gate | Actual observations |
| --- | --- |
| [Windows](phase_9_11/windows.txt) | Format check, strict frozen release Clippy for default and timing features, frozen release timing tests on all targets and frozen release binaries succeeded. 123 ordinary passes, 16 ignored by default. |
| Windows fixture follow-up | Ran the [five application profiles](phase_9_11/windows-profiles.txt) for codecs, document history, English/Russian OCR, redaction and stitching. [Clipboard payload preparation](phase_9_11/windows-prepare.txt) passed. The PNG series supplied [54 independent GDI+ decodes](phase_9_11/windows-png.txt) with exact RGB and metadata checks. [Additional decodes](phase_9_11/windows-decode.txt) verified identical black-mask twins, lossless gradients and bounded JPEG error on the fixture. |
| Windows scope | Nine default ignores unexecuted here cover clipboard contention, isolated failure and publication tests, full synthetic desktop and native failure profiles, symlink, recording and decoding. No new native Windows interaction, endpoint, installer or performance qualification. No production Windows backend change. Checked the previous distributed candidate against its original committed reference before and after the port. |
| [Linux](phase_9_11/linux.txt) | Format check, strict locked library Clippy, locked release library tests, Rust static library, both PIE links with warnings as errors, mixer and media tests passed. 40 ordinary passes, four ignored and then four passed explicitly. Coverage includes geometry, document replay, limits, broken input, alpha, masks, codecs, naming, stitching, ABI ownership and replacement of a staging path. |
| Synthetic media | Separate libav decoding of deliberately gapped one-second sequences produced 29 and 59 H.264 frames at 30 and 60 requested, nine GIF frames at 10 requested, and stereo AAC at 48 kHz with the expected 1 and 2 kHz components. Same library family for encode and decode. The mixer tested silence, gain, clipping, cancellation, wrap, bounds and roles. No capture-device evidence. |
| [Virtual X11](phase_9_11/xvfb.txt) | Real XTEST events on an isolated 1280 × 800 display, private XDG profile, bus and clipboard. Reverse selection decoded to exact #2468AC across 261 × 161 pixels. Lasso yielded transparent and opaque pixels. A separate GTK reader obtained the live image. Disabled history, opt-in retention, settings apply and reload, schema refusal, editor controls, listener conflict, two requests with recall, quit and recorder cancellation passed. |
| Recording worker | One silent 160 × 120 Xvfb recording exercised pause/resume and stop. Decoded 24 H.264 frames over 0.800 s before and after refusal to replace the same file. Luma, shape and a simulated topology mismatch were checked. Cursor request succeeded without exact pointer pixel verification. The clip was deleted with the private fixture. |
| [Distribution](phase_9_11/package-check.txt) | [Packaging](phase_9_11/package.txt) produced a 1,690,420-byte native tar.xz and 4,311,544-byte AppImage. Verified [SHA-256](phase_9_11/SHA256SUMS), extracted executables, notices, instructions and launcher assets. Headless diagnostics ran from the archive and AppImage extraction runtime. Headless capture refused. The [extracted native archive](phase_9_11/native-package-xvfb.txt) also repeated the UI smoke. No FUSE launch or installation claim. |

Initial integration caught Rust visibility and lint issues, a transient shell driver's line endings and an unresponsive Ctrl+Alt+function-key combination on the virtual X server. Linux defaults now use Ctrl+Shift+F8/F9. The initial package comparison flagged the tool-added desktop version field. The checker now requires its exact value. No reference checksum regeneration to pass verification.

## Resource, dependency and security assessment

After two activations the Xvfb listener showed 11,536 KiB RSS, 3,842 KiB PSS and 1,492 KiB private clean plus dirty. The extracted build showed 11,472, 3,801 and 1,448 KiB respectively. Both two-second observations showed unchanged user and system CPU ticks. There was one listener and a separate settings fixture window. No recorder stack in the listener maps. No surviving Kirizen process observed after verification. Wakeups, graphics memory, long-term retention and native interaction latency remain unmeasured. Linux RSS is not Windows Private Working Set. The 1 MiB minimal Windows target stands. Both 50 ms and 16.7 ms activation goals remain missed.

The ELF files reference GLIBC_2.39. Both formats use host GTK 3.24, GLib 2.80, Cairo, Pango and XCB. The recorder also requires the FFmpeg 6 ABI, PipeWire 0.3 ABI and libpulse. See [actual sonames](phase_9_11/linux.txt). This is a demonstrated host, with no established minimum distribution. The AppImage is a thin package. Its mount lifetime and child execution require desktop checks. WSL sometimes warned about starting a systemd user session. All successful GUI checks used a private bus and virtual display.

No network feature, remote recognition, account or telemetry was added. No personal desktop, clipboard, audio or profile was used in the fixtures. Treat the account, desktop services, executable directory and local storage as trusted. Directory substitution races, OS-managed clipboard retention, recording stage cleanup and portal files remain relevant. No forensic deletion guarantee. No external multimedia executable or library bundle. Kirizen retains MIT and the existing copyright. Host libav configuration including libx264, H.264/AAC obligations, third-party notices and AppImage runtime provenance require approval before distribution. Checksums provide integrity relative to a trusted manifest. The builds are unsigned.

## Engineering execution

The lead fixed the shared ABI, budgets, source and ownership contracts first. The dependency graph was shared pixels and documents → capture providers and selection → GTK consumers and lifecycle. In parallel, source grants, audio, encoders and timing converged on one recording worker. Linked binaries preceded virtual checks, package verification and evidence reconciliation.

Sixteen actual specialist assignments ran in waves with up to three concurrent delegates plus the lead. Each writer owned a separate file or handed it over before integration.

| Assignments | Handoff |
| --- | --- |
| X11, portal, PipeWire | XCB frames and topology, D-Bus requests, stream buffers |
| Encoder, audio, recording UI | libav mux and encoding, local Pulse-compatible discovery and mixing, settings and controls |
| Selection, editor, settings | Pointer and keyboard selection, GTK annotation surfaces, preferences and login |
| Resident, history, OCR | Listener and shortcut registration, retention and browsing, bounded local engine interface |
| Packaging, media QA | AppDir and archive workflow, synthetic media assertions and decoding |
| Matrix, independent review | Cross-platform inventory and source review followed by review of lead-generated evidence |

The lead owned shared Rust extraction, dispatch, integration, worker pacing, output and clipboard glue, builds, fixtures, corrections and documentation. No delegate execution-policy violations observed. The lead alone ran every verification command and packaging operation. Prebuilt smoke checks ran separately. The existing SKILL.md workflow remains applicable.

## Remaining gaps and recommendation

**Implementation gaps** include isolated windows and HDR, independent X screens, Wayland multi-stream composition, Wayland scroll and previous-region recall, DMA-BUF, hardware video encoding, global recording shortcuts, countdown and Windows-equivalent recording preferences. Portal and tray support vary. Clipboard lifetime requires cooperation. Recording controls can appear in the video. A stalled stream can resemble a static source. No claim of complete parity.

**Deferred evidence** includes native Wayland portal approval and denial, PipeWire frame flow and revocation, actual audio devices and drift, sustained FPS, multi-monitor and fractional scaling, accessibility, login and tray integration, OCR models, FUSE, native performance and broader package compatibility.

**Windows release blockers** remain physical microphone and simultaneous sources, original silence attribution, dual-monitor cursor exclusion, installer lifecycle, representative latency and memory qualification, redistribution approval, signing and trust. Preserve the [Phase 8.1 evidence](PHASE_8_1_REPORT.md).

**Delegated choices** include GTK 3 and a private C interface, constrained X11 formats, one authorized monitor stream, host software encoding, Pulse-compatible audio, visible clipboard lifetime, Linux-specific default bindings, project-local compiler staging, and thin unsigned packages. The proposed next step is a separate hardening decision. Select one representative native Linux environment, qualify real grants and controlled audio, review memory and ABI boundaries, then decide the runtime baseline, distribution rights and remaining Windows gates. No additional milestone started.

## Revision identity

Started from `9a7c19081185d7a4a404cdbf7d842206558377ac`. Commits include `adf1836` scope, `efa7a5d` shared core, `418464d` desktop, `037196a` recorder, `588e714` build and fixtures, and `9f1db82` documentation and evidence. Only documentation and evidence follow the tested implementation. The report commit is the delivery HEAD. Its exact ID is in the Git ZIP comment and the delivery message, avoiding a self-referential hash.
