# Cross-platform capability matrix · Phases 9–11

Windows 11 x64 remains primary. The reference is the private unsigned 0.1.1 candidate at `9a7c190`. [Phase 8](../phase_8/MATRIX.md) defines the Windows routes. [Phase 8.1](../phase_8_1/MATRIX.md) records the most recent qualification of those routes and its exceptions. Windows observations below are historical. The [combined report](../PHASE_9_11_REPORT.md) records the current Windows regression gate, Linux binaries, build inputs, tests and packaging.

Linux x86-64 is **experimental**. The owner deferred native desktop qualification and has yet to select a distribution, desktop or compositor. Xvfb exercises a virtual X server. WSL, WSLg and virtual displays do not establish native session performance, permissions, interoperability or hardware behavior.

## Reading the evidence

| Class | Meaning for the specific scope named |
| --- | --- |
| V | Implemented and verified on a named fixture or by a portable test. No broader claim. |
| C | Implemented and compiled. Execution of that route remains unverified unless separately recorded. |
| I | Implementation identified by source review. No execution evidence claimed. |
| P | Partially implemented. A concrete product difference or limitation remains. |
| D | Platform-dependent. Requires a runtime facility, grant or cooperating application. |
| B | Blocked in the development environment by a missing prerequisite. |
| U | Unsupported. No equivalent implementation on this path. |
| N | Native qualification deferred. Applies to every Linux desktop, device and distribution claim. |

Combined classes separate calculation from UI and integration. For example, a tested mask does not establish a correct pointer trace or clipboard paste. An ignored profile contributes no verification until separately executed. A capability query is evidence about the environment at that instant.

## Integrated fixture results

The classifications in the tables describe the whole route. These narrower V results apply alongside C, D or P when the fixture exercises only part of the behavior.

| V scope | Observation and limits |
| --- | --- |
| [Linux gate](linux.txt) | Rust library tests, C compilation, mixer assertions, H.264, stereo AAC and GIF encode/decode fixtures. No endpoint or GPU qualification. |
| [Xvfb](xvfb.txt) | Exact RGB for a reverse rectangle, freeform transparent and opaque pixels, sequential naming, GTK clipboard read by a separate client while the owner lives, history off and single-entry retention. |
| Settings and UI | Apply and reload, unsupported schema refusal, English and Russian windows, live resize and editor commands including rotate, undo and redo. No visual or fractional-DPI acceptance implied. |
| X11 listener and recorder | Duplicate listener refused, two actual activations with matching recall, quit and panel cancellation. Production worker on a solid root with pause/resume, decoded luma, collision refusal and injected topology mismatch. Cursor acquisition succeeded. Cursor pixels unverified. |
| [Native tar](native-package-xvfb.txt) and [package inspection](package-check.txt) | The extracted archive repeated the Xvfb UI smoke. AppImage launched for headless diagnostics in extraction mode. Both executable pairs matched. No FUSE launch or native desktop certification. |

## Desktop requests and selection

See [Linux dispatch](../../../linux/main.c), [XCB](../../../linux/x11.c), [portal](../../../linux/portal.c), [selection](../../../linux/select.c) and [Windows capture](../../../src/windows.rs).

| Task | Windows reference | Linux X11 | Linux Wayland |
| --- | --- | --- | --- |
| Discover session, select source | Physical visible SDR eligibility on each request | D · Local socket, non-XWayland server, 24-bit root with validated pixel layout | D · Interactive Screenshot v2+ over session D-Bus. XWayland does not grant fallback access to desktop pixels. |
| Rectangular capture and cancellation | Direct and resident, reverse drag, single pixel, Escape | C · Frozen XCB root image, drag or click, Escape | D · User authorizes a screenshot. Kirizen fits the resulting image to its own window, then crops in image space. |
| Entire desktop and selected monitor | A spans accepted topology, M selects a display | D · A selects one X root, M uses RandR 1.5 monitor rectangles if available | P · A selects all returned pixels. Desktop or monitor selection is up to the portal. Kirizen cannot infer per-monitor placement. |
| Window bounds | W suggests a visible rectangle including occluders | D · W searches mapped root children in stacking order, clipped to the root. Decorations and reparenting can change suggestions. | U · No cross-client window enumeration or W shortcut over a portal still. |
| Signed geometry, topology changes | Tested secondary at −1920 and a crossing selection | P · Root-relative coordinates even left of the primary. Reject monitor extents outside the root. Compare topology around acquisition. Separate X screens are not joined. | D · No global origin assumed. Changes invalidate a recording if stream geometry changes. |
| Isolated windows, protected sources, HDR | No qualified isolated or HDR backend | U · Visible pixels only, no HDR pipeline or validated SDR state equivalent to Windows | U · No isolated-window backend, color-management guarantee or HDR workflow. Respect compositor restrictions. |
| Delay | Off or 3, 5, 10 seconds | C · Cancellable 0–60 seconds before acquisition | D · Delay precedes the portal request. Consent can add time. |
| Previous region | Listener remembers rectangle while topology matches | C · R reads the listener's anonymous descriptor on a matching root and layout. No persistent location file. | U · No cross-grant coordinate mapping. |
| Magnifier and pixel adjustments | Z, arrows and Shift+arrows | C · Lens on source pixels, integer move and edge adjustment | D · Same controls on returned pixels, no global pointer interception. |
| Freeform and alpha | Transparent outside via hard pixel-center coverage | V · Shared [mask tests](../../../src/lasso.rs). C · F traces up to 8,192 points. | D · Same mask after import. Portal PNG transparency is flattened onto black before this new cutout. |
| Post-capture choices | Copy, save, both, ask, edit, OCR | C · Same six actions and Ctrl+C/S/E overrides | D · Same after screenshot authorization. Portal-provided PNG can persist independently of Kirizen history. |
| Vertical scrolling | Explicit frames, user scrolls, target checks, exact stitching | P · S then explicit additions with matching topology, 32 frames and 120 s. V · [Join tests](../../../src/stitch.rs). Review the document for target changes. | U · No automated scroll, multi-grant join or remote input. |

## Editing, output and local data

The [GTK editor](../../../linux/editor.c) calls the [Rust boundary](../../../linux/core.rs) over the existing [document](../../../src/editor/document.rs), [rasterizer](../../../src/editor/raster.rs) and [image](../../../src/image.rs). These rows apply to both Linux session types after successful acquisition or file import.

| Capability | Windows reference | Linux scope and qualification limit |
| --- | --- | --- |
| Open an existing file | Bounded local PNG | V · [Parser](../../../src/input.rs) tests malformed PNG, geometry and straight alpha. C · GTK picker or `--open` with a path. No JPEG/WebP import. |
| Pen, highlighter, eraser | Draw in image coordinates, erase to transformed original | V · Shared compositing and eraser cases. C · GTK gestures, stroke width and opacity. |
| Lines, arrows, rectangle, ellipse, fill | Outline and fill, single and double arrow | V · Shared shape, endpoint and alpha tests. C · Tool selection and previews. |
| Text annotations and Unicode | Native glyph mask | C · Pango renders a coverage mask at image size. Font availability and Cyrillic shaping need desktop evidence. |
| Blur, pixelation, numbered steps | Cosmetic effects and counters | V · Filter and numbering tests. C · GTK properties. Cosmetic tools do not remove secrets. |
| Crop, resize, 90° rotation | Geometry commands preserved through replay | V · Exact transform tests exercise crop, nearest pixel-center sampling and rotation. C · GTK controls. |
| Undo, redo, limits, unsaved close | Original retained, bounded edit log | V · Shared replay, branching and rejection tests. C · Close prompt and saved-state handling. Limits include 512 commands, 16 MiB history and 64 MiB per editor surface. |
| Zoom, live Fit, actual size and pan | Windows live resizing accepted | C · Linux has its own GTK allocation and scale-factor transforms. Wheel, middle drag and Ctrl+0/1. Native fractional scaling remains N. |
| Color picker | Original image sampling, HEX, RGB, HSV | C · P samples frozen data. Editor samples committed pixels and changes tool color. [Color dialog](../../../linux/actions.c) offers text copy. |
| Alpha rendering and PNG export | Straight BGRA, transparent PNG | V · Shared [PNG conversion](../../../src/export.rs), transparent and padding cases. C · GTK premultiplied preview and chooser. |
| Redaction release | New opaque PNG, protect only covered pixels | V · Shared [redaction](../../../src/redact.rs) tests. C · Explicit GTK action blocks ordinary output while active and rejects prior filters. Original, history and prior copies remain. |
| JPEG and WebP | JPEG on confirmed white matte, lossless WebP | V · Shared [codec](../../../src/codecs.rs) channel, padding and size checks. C · GTK explicit destinations, quality and alpha handling. |
| Unicode, templates, collisions, cancellation | New files only, validated UTC names | V · [Template](../../../src/naming.rs) and [publication](../../../linux/output.rs) tests cover invalid stems, replacement and collision. D · Requires trusted local directories, procfs and same-volume hard links. Cancel cannot undo earlier output. |
| Copy screenshot, edited image, OCR and color text | Immediate CF_DIB, owner pasted image into Paint after exit | D · GTK image and Unicode offers. A visible owner window allows paste. Alpha transport, MIME negotiation and persistence after exit depend on the receiver and clipboard manager. No equivalent Windows privacy-marker guarantee. |
| English and Russian OCR | Installed Windows recognition languages, synthetic fixtures | B · [Local Tesseract](../../../linux/ocr.c) requires `/usr/bin/tesseract` and eng/rus data. Missing engine here. Recognition quality and real result selection remain unverified. |
| History discovery and opt-in | Settings, tray, history window, off by default | C · [XDG history](../../../linux/history.c), settings, tray and `--history`. Disabled by default. Enabling can preserve originals before edits or redaction. |
| Browse, edit, copy, export, delete and clear | Preview and per-entry actions | C · GTK browser, local PNGs, private store marker and checks. Retention on use, 1–100 entries, 30 days or 512 MiB. No forensic deletion. |

## Desktop integration

| Capability | Windows reference | Linux scope and limit |
| --- | --- | --- |
| Direct and optional resident | Separate worker and listener | C · Same executable with `--listen` or direct invocation. Single selection lock, independent editor lifetime, `--quit`. No continuously captured frames at idle. |
| Configurable shortcuts and conflicts | RegisterHotKey and verified failed-change rollback | D · [XCB passive grabs](../../../linux/listener.c) or [GlobalShortcuts](../../../linux/portal.c) grant. Restart listener for changes. Desktop can change or deny binding. No interception fallback. |
| Tray | Optional Windows shell icon | D · Optional Ayatana AppIndicator and compatible watcher. Capture, Settings, History, recorder and exit. Missing tray is independent of shortcut availability. |
| Login | Explicit Windows user setting | D · [XDG autostart](../../../linux/settings.c) by separate confirmation from a stable native location. Disabled for AppImage. No automated sign-in changes. |
| Persistence, corruption and migration | Windows versioned settings and portable marker | P · Linux XDG version 1 file, bounded parsing, stale snapshot detection, cooperative lock, staged replace. No import of Windows settings or portable-marker profile. |
| English, Russian, theme, accent, motion and sound | Bilingual controls with configurable effects | D · GTK and [application styling](../../../linux/common.c) use bilingual labels and theme preferences. Toolkit and system dialog languages, fonts, sound and contrast vary. No Windows-equivalent guarantee for hints or notifications. |
| Keyboard, focus and accessibility | Win32 controls, some native focus and DPI checks | C · GTK focus, F6 canvas, arrows, keyboard marks, shortcuts and control labels. Assistive technology, high contrast, clipping and multi-scale sessions remain N. |
| Offline behavior, lifetime and performance | No telemetry or remote OCR. Both latency targets missed. | P · Local runtime services. No Linux activation claim, no comparison of RSS with Windows Private Working Set. Count optional owners, tray and recording processes. Network isolation and native idle behavior remain N. |

## Recording, audio and distribution

See [controls](../../../linux/record_ui.c), [worker](../../../linux/engine.c), [PipeWire](../../../linux/pipe.c), [audio](../../../linux/audio.c), [encoder](../../../linux/encode.c) and [packaging](../../../linux/package.sh).

| Capability | Windows reference | Linux scope and limit |
| --- | --- | --- |
| Recording region, monitor and desktop | DXGI desktop outputs | D · X11 root, RandR monitor or selected rectangle. Wayland ScreenCast grants one monitor, optionally cropped in the preview. No Wayland multi-stream desktop assembly. |
| Frame transport and cursor | Separate DXGI pointer metadata required for exclusion | D · X11 root readback with optional XFixes overlay. Wayland requests hidden or embedded cursor and CPU-readable PipeWire frames. No DMA-BUF path. |
| Pacing and frame accounting | 30/60 requested, sustained distinct frame rates unqualified | C · Monotonic active slots, skip accounting and latest-frame reuse. Skip count does not measure unique desktop updates. No sustained FPS or A/V drift qualification. |
| H.264 MP4 and hardware | Auto selected NVIDIA in one controlled run, software preference available | P · Host libav and libx264 software encoding, up to 4096 × 2160 and two hours. No Linux hardware path, vendor claim or Windows bitrate selector. |
| GIF | Silent limited-palette GIF | C · 5, 10 or 15 FPS, up to 1280 × 720, 30 s. No audio. |
| Pause, resume, stop, source status | Panel, configurable hotkeys and countdown | P · Visible panel with elapsed time, audio states and drops. Focused Ctrl+Shift+F10/F11. Controls can appear in the video. No global recording shortcuts or recorder countdown. |
| Playback and microphone | Controlled WASAPI loopback only. Physical and simultaneous inputs open. | D · Exact local PulseAudio or PipeWire-Pulse source IDs, monitor versus input, independent gain. Microphone starts off and requires confirmation. No Windows-style recording preference restoration. |
| Mixing, silence, device loss and sync | Synthetic mixer, missing packet veto and decoded controlled stereo | D · 48 kHz stereo, bounded source queues and AAC. Acquired quiet samples are distinct from absent data. Real devices, removal, pause restart and long-duration sync remain N. |
| File finalization | Identity-preserving stage, no replacement | D · Borrowed staging descriptor, trailer and sync before publication. Nonempty incomplete stages can remain. No guarantee of recovery or hostile-directory safety. |
| Native package and AppImage | Unsigned private portable ZIP and MSI | C · Native archive and AppImage workflow. Host libraries required in both. No Flatpak or ARM64. See current report for actual packaging and execution evidence. |

The Windows blockers remain open for microphone and simultaneous capture, the original silent recording incident, dual-monitor cursor exclusion, installer transactions, representative performance, multimedia distribution approval and publisher trust. No public release or cross-platform parity claim follows from this inventory.
