# Product requirements

## Current release boundary

[ADR 0012](adr/0012-early-access.md) governs the authorized v0.1.0 early-access effort. Earlier restrictions refer to historical private builds. Publish only after privacy, integrity, licensing and release gates clear. Inno Setup replaces MSI. Support skippable setup, separate Windows history and cloud permissions, and a distinct opt-in for local history. Require a signed package, a qualified format and an idle application before update installation. See [ADR 0013](adr/0013-signed-delivery.md). The owner continues to defer broad Linux qualification.

This is the product baseline. IDs remain stable when wording changes. Proposed and future scope in the [roadmap](ROADMAP.md) requires separate implementation authorization. Research cannot change this baseline.

## Approved

| ID | Owner requirement | Observable check |
| --- | --- | --- |
| ID-01 | Kirizen is a free, open-source native desktop application under [MIT](../LICENSE). Use `kirizen` for the repository, `kirizen.exe` for the main Windows executable and `kirizen-` for Rust package names when multiple packages are justified. | Inspect release names, source and notices. |
| PL-01 | Windows 11 is the only supported Windows OS. Start with x86-64. Offer a portable executable and installer. | Run both distributions under a standard account on the proposed minimum and current builds. |
| PL-02 | Linux is an approved x86-64 target. Support both Wayland and X11, with broad compatibility across mainstream distributions and popular desktops. Ship an AppImage and a native executable. | Test both formats offline in representative sessions. Publish the tested versions, dependencies and limits by desktop, compositor and protocol. |
| PL-03 | Develop and validate Windows first, then undertake full Linux implementation. Account for Linux in design decisions now. Ordinary operation requires no elevation on either platform. | Review platform dependencies and Windows validation before porting. Test as a regular user. |
| PL-04 | Aim for maximum practical Linux parity with Windows. Preserve both modes where supported, optional local history, English and Russian, independent animation and sound controls, and offline behavior. Document OS and compositor limits. | Compare tasks against the Windows baseline. Record authorization, missing capabilities and safe alternatives. Broad coverage carries no universal compatibility guarantee. |
| PERF-01 | Performance has highest engineering priority. Respect the [targets and measurement boundaries](PERFORMANCE.md). | Supply release measurements, uncertainty and regressions for affected paths. |
| RUN-01 | Mode A provides a minimal resident event-driven listener and configurable global shortcuts. No continuous idle capture. Investigate Snipping Tool shortcuts and explain conflicts. | Exercise registration, conflict, remap, capture, cancel, cleanup and quit. |
| RUN-02 | Mode B runs on demand. After requested work ends and windows close, all Kirizen processes exit. | Verify externally, including workers and error cases. |
| CAP-01 | Capture a region, window, monitor or full desktop. Handle multiple monitors and mixed DPI. | Compare selected pixels to known targets across monitor edges. |
| CAP-02 | Expand visible SDR selection to monitor, all screens, visible window bounds, delayed freeze, precision adjustments, magnifier, in-session recall and freeform. | Inspect occlusion, signed seams, cancellation, topology validation and [mask semantics](ARCHITECTURE.md#selection-and-editing). Isolated content remains separate. |
| IMG-02 | Edit a capture or explicit local PNG. Provide drawing, shapes, text, reversible geometry, navigation, explicit flattened copy/save and unsaved-work protection. | Compare edited output with synthetic fixtures, including both languages. Bound memory and keep the ordinary capture path independent. |
| IMG-01 | Annotate and edit images, export files and interoperate with the clipboard. | Reopen and paste results in independent applications. |
| FLOW-01 | Offer configurable post-capture actions including copy, save and open editor. Local screenshot history must be optional. | Verify independent actions, combinations, failures and disabled history. |
| UX-01 | Custom minimalist Japanese-inspired visual identity, light/dark/system themes, configurable accent, independent animation and sound settings, keyboard navigation, accessibility and reduced motion. | Run [interaction checks](DESIGN.md) in both languages and all three theme modes. |
| UX-02 | Responsive input without artificial waits. Animations never delay readiness or capture completion. | Compare the first usable frame and completion with effects on and off. |
| LANG-01 | English and Russian user interfaces. English source, engineering documentation and commit messages. | Check resource completeness, layout and repository changes. |
| PRIV-01 | All core functions work offline. Process images, OCR and recordings locally. Honor protected content, session isolation and OS security boundaries. | Block networking, inspect attempted connections and test denied sources. |
| NET-01 | Optional updates are the only application networking exception. Checks can be independently disabled. Verify authenticity and integrity before installing. Require confirmation for installation except under explicit unattended opt-in. | Exercise disabled, offline, canceled, tampered, stale and authorized cases under the [threat model](SECURITY.md). |
| GOAL-01 | Reach Windows Snipping Tool parity as an intermediate milestone and pursue ShareX breadth within the offline policy. | Maintain an agreed, versioned comparison with exclusions and gaps. |

## Approved direction, deferred delivery

| Additional scope | Phase 6 requirement | Acceptance evidence |
| --- | --- | --- |
| EDIT-06 | Live Fit on resize, manual and actual-size zoom, compact accessible controls, filters, steps, shapes and exact sample colors. | Verify image-space alignment, keyboard navigation, undo and languages. |
| OUT-06 | Transparent freeform images, optional JPEG and WebP, safe filename templates and an explicit opaque-mask PNG action. | Decode independently. Reject unsafe paths. Require confirmation to lose alpha. |
| LOCAL-06 | Installed English and Russian OCR, opt-in limited history and bounded vertical scroll joins. | Exercise synthetic text, retention and deletion, disabled storage, seam detection and cancellation. Treat unavailable language or target as a visible limitation. |

FUT-01 covers local OCR, advanced desktop productivity and screen recording. Phase 6 implements the [offline still-image subset](research/phase_6/PARITY.md). FUT-02 defers ARM64 on both platforms. FUT-03 defers Flatpak. These directions do not approve specific backends, formats, combinations or schedules.

## Superseded scope

[ADR 0002](adr/0002-platform-strategy.md) replaces the earlier PL-01 Windows 10 and 11 scope. Windows 10 is out of scope. The previous FUT-02 treatment of Linux as a possible future port is superseded by PL-02 through PL-04. The [Linux matrix](research/LINUX_PLATFORM.md) records research confidence. It cannot certify shipping support.

## Proposed capabilities

The [feature sequence](ROADMAP.md) breaks goals into candidates such as destructive redaction of output pixels, scrolling capture, pins, automation and audio sources. Approval of a workflow does not imply approval of every tool in it. Mode C is a research question only, conditional on measured benefit and owner review.

## Excluded

EX-01 excludes cloud processing, accounts, telemetry, analytics, automatic crash uploads, remote configuration, upload services, network-dependent productivity features, required connectivity and runtime downloads of UI assets. No substitute online path when a local component is unavailable. Neither updates nor integrations may transmit captures, OCR text, recordings or usage data.

## Open requirements

- Minimum Windows 11 build, supported editions, servicing policy, and behavior on remote, mixed HDR and unsupported displays.
- Linux distribution and desktop test set, library baseline, capability-specific limits and fallback behavior when persistence or shortcuts are unavailable.
- Versioned Snipping Tool comparison, including hardware-specific functionality and deferred multimedia. Document unavailable shortcut replacements as platform limitations.
- Review the initial [history limits](ARCHITECTURE.md#advanced-offline-actions) and post-capture order, future overwrite confirmation UX, update scheduling and language fallback.
- Final logo, slogan, typeface, accent palette and screen layouts require owner review. Technical choices remain in the [decision backlog](adr/README.md).

## Local recording and UI quality

REC-01 requires explicit initiation, visible ongoing status, cancellation before acquisition, pause, resume, stop and local no-overwrite publication. Support a visible SDR rectangle, monitor and eligible desktop. Preserve OS restrictions. Select system and microphone separately, initially off. Request H.264 MP4 at 30/60 FPS and optional AAC, plus bounded silent GIF. Report overload and actual timing limits. Do not advertise isolated content, vendor-specific acceleration or sustained rates without evidence.

UI-07 requires antialiased artwork at the final scale, visible keyboard focus, both languages, consistent OCR presentation, discoverable optional history and an accessible path to the recorder. Check actual controls and close-ups under both themes. Track physical DPI separately from synthetic fixtures.

## Windows candidate gates

A request with an enabled audio source must expose its state and surface endpoint, acquisition and signal state independently. Delivering silent packets is valid. Warn for quiet audio, block publication on missing requested streams and require fresh microphone consent for each start. Silent GIF and explicitly video-only MP4 are allowed. A failed requested track must never silently become a successful video-only save. Engineering owns independent verification of encoded content, source selection, installation boundaries and cleanup. Record native, synthetic, review-only and unavailable coverage individually in the [capability matrix](research/phase_8_1/MATRIX.md). Do not advertise a rate, Windows build or device from discovery alone. Public release and online updates require separate authorization.

## Owner-approved Linux qualification scope

Windows 11 x64 remains primary. Implement maximum practical Linux parity now. Defer native qualification across distributions, compositors and desktops until the owner selects an environment. This changes the evidence required for the combined implementation milestone only. PL-02 to PL-04 remain product goals. Label builds experimental and report compilation, automated fixtures, runtime prerequisites and actual native coverage separately in the [matrix](research/phase_9_11/MATRIX.md). Do not assign routine QA to the owner. Flatpak and ARM64 remain deferred.

## Phase 12 private acceptance boundary

Windows 11 x64 stays primary. Linux x86-64 remains experimental. Preserve distinct MP4 and GIF settings, explicit microphone consent per attempt, no fallback to another endpoint, visible controls, conflict feedback, clean shortcut release and refusal to publish a recording after known acquisition failure. A disabled microphone or missing permission must never trigger microphone acquisition. Keep optional history off by default. [Acceptance criteria](research/phase_12/MATRIX.md) separate implementation from deferred desktop testing. No public release or production update channel is authorized.
