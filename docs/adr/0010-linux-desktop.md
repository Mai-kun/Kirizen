# 0010 · Experimental Linux desktop and media boundary

**Proposed** engineering approach for the combined 9–11 implementation. The owner authorized the port and deferral of native qualification. No compositor, performance or distribution promise is accepted here.

## Context and decision

Windows stays primary. Keep its process layout, Rust lockfile and direct Win32 entry points. Build the actual shared Rust library as a static library on Linux and link two ELF programs using [the Linux driver](../../linux/build.sh). No network runtime or new Rust package. The private [C ABI](../../linux/kz.h) connects the existing Rust image and document operations to native GTK 3, Cairo and Pango. Linux front-end code uses C to bind the available system development interfaces directly. It owns GTK event routing, source grants, native lifetimes and device callbacks. Rust owns durable images, editing algorithms and output file publication.

GTK 3 is available with X11 and Wayland support in the build environment. It provides text shaping, ATK control semantics, clipboard offers, dialogs and event dispatch in one stack. Raw Xlib widgets would leave the compositor and accessibility problem unresolved. A new Rust UI toolkit would add dependencies without replacing the required native capture, audio and desktop protocols. A browser runtime is unnecessary. The cost is a sizeable C review surface, host GTK dependency, separate UI layout and a C ABI whose ownership must be audited whenever either side changes. Revisit a safe binding layer if callback or maintenance costs dominate.

## Source and release boundaries

Use [local XCB](../../linux/x11.c) and [portal requests](../../linux/portal.c) for distinct sessions. X11 root readback uses ordinary GetImage, with checked server replies. Shared memory would add IPC cleanup and still require conversion on some servers. Re-evaluate only with native evidence. Portal still capture requests interactive authorization and imports only the returned local PNG. Selection always works in the resulting image. No global coordinate inference, silent XWayland fallback, compositor-specific privilege or isolated-window claim.

Use the same image-oriented selector on a recording preview. Acquire a single authorized monitor stream through PipeWire on Wayland or use local X11 root frames. Software encoding uses the available FFmpeg APIs, with no executable lookup or network muxer. Use Pulse-compatible local audio for named monitors and inputs, including PipeWire-Pulse. A hardware path, DMA-BUF, multiple independent streams and native PipeWire audio require separate device and timing validation. Keep media libraries in the recorder alone. Prefer a visible clipboard owner to an invisible lifetime extension. Shortcut bindings are capabilities and can be refused. An anonymous listener fd retains only the X11 selection rectangle and topology within the session.

## Evidence and revisit conditions

See the [report](../research/PHASE_9_11_REPORT.md), [capability matrix](../research/phase_9_11/MATRIX.md) and [runtime requirements](../../linux/DEPENDENCIES.md). Revisit benefits, UI cost, access grants, release baseline, distribution rights, failure handling and accessibility after an actual desktop is selected. Keep both packages experimental.

[ADR 0011](0011-recorder-lifetime.md) records the Phase 12 changes to this private ABI, stream policy, controls, staging and AppImage lifetime. See the [current matrix](../research/phase_12/MATRIX.md) for implementation and verification limits.
