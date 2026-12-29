# Architecture decisions

- [0019 · Windows Home](0019-home.md) · accepted for 0.1.7, including manual Setup migration.

- [0013 · Per-format release gates and signed portable delivery](0013-signed-delivery.md) · selected for v0.1.0 early access.

- [0001 · Product and runtime boundaries](0001-product-boundaries.md) — **Accepted**. Earlier platform scope **Superseded** by 0002. All other requirements stand.
- [0002 · Platform strategy and distribution](0002-platform-strategy.md) — **Accepted** by owner direction. Windows 11 first, then Linux on Wayland and X11. The minimum Windows 11 build remains open.
- [0003 · Windows visible SDR capture](0003-visible-sdr.md) — **Accepted** by the owner for this path only. Phase 3.1 integrates the selection worker and temporary listener.
- [0004 · Windows image outputs](0004-image-outputs.md) — **Accepted** for the demonstrated local PNG path. The owner also accepted immediate clipboard handoff to Paint after exit.
- [0005 · Settings and Windows integration](0005-settings-integration.md) — **Proposed** for the implemented Windows preferences and lifecycle.

- [0006 · In-process Windows editor](0006-windows-editor.md) — **Proposed**. Implemented for the current still-image scope. Performance, portability and accessibility remain subject to review.

- [0007 · Explicit offline tools](0007-offline-tools.md) — **Proposed**. Implemented Windows workflows and their evidence limits.

- [0008 · Local Windows recorder](0008-recorder.md) — **Proposed**. On-demand visible SDR capture, media timing, consent and publication.

- [0009 · Private Windows candidate](0009-private-windows-candidate.md) — **Proposed** for local packaging and trust limits.

- [0010 - Linux desktop and media boundary](0010-linux-desktop.md) - **Proposed** for the experimental x86-64 port. Native qualification deferred by the owner.

- [0011 · Recorder lifetime and private Linux packaging](0011-recorder-lifetime.md) — **Proposed** for the hardened experimental adapter.

- [0012 · Early access and trust boundaries](0012-early-access.md) — **Accepted** owner decisions with qualification gates.

Copy the [template](TEMPLATE.md) to the next numbered file for a consequential choice. Index it here. Use **Proposed** during investigation, **Accepted** only with an owner requirement or sufficient authorized evidence, **Rejected** for a declined option and **Superseded** with a link to its replacement. Preserve earlier evidence. Update [current boundaries](../ARCHITECTURE.md) after acceptance. Only the owner may weaken an existing target.

## Unresolved decision backlog

All rows have status **Proposed**. Candidates guide experiments. Review Linux constraints now using [platform capabilities](../research/LINUX_PLATFORM.md), [UI evidence](../research/CROSS_PLATFORM_UI.md) and [ownership and measurement](../research/CROSS_PLATFORM_ARCHITECTURE.md). The experimental port is authorized. Defer native qualification and distribution claims. [Prototype IDs](../TESTING.md) identify the earliest useful evidence. They impose no deadline to choose.

| Decision | Candidates or question | Evidence needed |
| --- | --- | --- |
| Other capture sources | [WGC isolation](../research/PHASE_1_2_REPORT.md) remains conditional. Reassess GPU paths for sustained workloads | Protected surfaces, topology changes, HDR, WGC closure and lifetime stability. Later test grants, format and stream placement |
| UI framework | [Native editor](0006-windows-editor.md) vs a shared toolkit if justified | UI Automation, later AT-SPI, keyboard, bilingual layout, dependency and license review |
| Rendering beyond the SDR overlay | Editor, text, scaled controls and Linux overlay | Validate first presentation, sustained drag, DPI, accessibility and recovery. Check Wayland placement |
| Output interoperability | Immediate CF_DIB and local RGB8 PNG under [0004](0004-image-outputs.md) | Verify independent RGB, marker behavior and compatibility in isolated sessions. Revisit compression on representative content and storage. |
| Process lifetime beyond one selection | Clipboard retention, concurrent editing, service ownership and recovery | Check additional consumers and repeated cleanup. Require material benefit and owner review before investigating preload |
| Packaging and crate layout | Protect worker discovery and preserve listener import isolation | Test relocation, signing and portable distribution. Justify additional package boundaries by actual dependencies |
| IPC beyond launch, preference reload, previous rectangle and quit | Revisit only for real peer requests | Require peer security, bounded data, latency and error tests. Diagnostic stdout is test-only |
| Durable image representation | Owned crop for consumers, alternative source formats and edit history | Verify lifetime, scale, color and copy counts. Keep native handles out of durable data and avoid global geometry assumptions |
| Color management | Preserve source precision or convert at a defined boundary | HDR/SDR reference scenes, gamut mapping, export profile round trips, missing stream metadata |
| Configuration format | Versioned UTF-8 file in 0005 | Portable writes, XDG location policy, migration, corruption, atomicity and startup cost |
| Localization implementation | Embedded keyed pairs in 0005 | English/Russian plurals, offline packaging, hotkey labels and layout |
| Minimum Windows 11 build | [25H2 build 26200](../research/WINDOWS_11_REVISION.md) proposal vs managed 24H2 and newer releases | Owner approval, edition lifecycle, API tests and both distributions on actual builds |
| Installer technology | Inno Setup for v0.1.0 under [0012](0012-early-access.md) | Standard-user lifecycle, signing, portable comparison, repair and removal |
| Linux distribution baseline | Required AppImage and native executable, host ABI and bundled dependencies | Phase 9–11 clean sessions across named distros, glibc symbol needs, FUSE, graphics drivers and relocation |
| Linux integration | Portal and compositor capabilities, X11 mechanisms, shortcuts, clipboard ownership and tray fallback | Phase 9–10 denial, revocation, absent services and paste after exit on Wayland and X11 |
| Update mechanism | Verified signed metadata and platform-specific installation options | Threat review, trust rotation, downgrade, cancellation and offline tests |
| OCR backend | [On-demand Windows OCR](0007-offline-tools.md) where available or separately qualified local engine | Package identity, offline languages, accuracy, licensing and memory |
| Recording release scope | [0008](0008-recorder.md) uses Desktop Duplication, OS media transforms and local GIF | Endpoint synchronization, driver matrix, sustained load, recovery, licensing and isolated window safety |
| Audio backend | WASAPI endpoints and loopback, Linux audio sources or local library | Consent, device switching, drift, mixing and failure tests |
