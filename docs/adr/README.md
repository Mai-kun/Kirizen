# Architecture decisions

- [0001 · Product and runtime boundaries](0001-product-boundaries.md) — **Accepted**. Earlier platform scope **Superseded** by 0002. All other requirements stand.
- [0002 · Platform strategy and distribution](0002-platform-strategy.md) — **Accepted** by owner direction. Windows 11 first, then Linux on Wayland and X11. The minimum Windows 11 build remains open.

Copy the [template](TEMPLATE.md) to the next numbered file for a consequential choice. Index it here. Use **Proposed** during investigation, **Accepted** only with an owner requirement or sufficient authorized evidence, **Rejected** for a declined option and **Superseded** with a link to its replacement. Preserve earlier evidence. Update [current boundaries](../ARCHITECTURE.md) after acceptance. Only the owner may weaken an existing target.

## Unresolved decision backlog

All rows have status **Proposed**. Candidates guide experiments. Review Linux constraints now using [platform capabilities](../research/LINUX_PLATFORM.md), [UI evidence](../research/CROSS_PLATFORM_UI.md) and [ownership and measurement](../research/CROSS_PLATFORM_ARCHITECTURE.md). Defer Linux backend selection and execution to the port unless explicitly authorized earlier. [Prototype IDs](../TESTING.md) identify the earliest useful evidence. They impose no deadline to choose.

| Decision | Candidates or question | Evidence needed |
| --- | --- | --- |
| Capture backend | [P1-E](../research/PHASE_1_3_REPORT.md) supports BitBlt for visible SDR on tested geometry only. [WGC isolation](../research/PHASE_1_2_REPORT.md) remains conditional | Protected surfaces, topology changes, HDR and real WGC closure and lifetime stability. Later test grants, format and stream placement |
| UI framework | Shared editor or platform overlays using native controls, Slint or egui | P1-D/E startup, UI Automation, later AT-SPI, keyboard, bilingual layout, dependency and license review |
| Rendering backend | Continue the [integrated DIB overlay](../research/PHASE_1_3_REPORT.md) for SDR. Editor and text stay open | Resolve first-show cost, transient content and hardware-visible input. Test DPI, accessibility and recovery. Later check Wayland placement |
| Process topology | One request process for direct use, same fresh worker under an optional event-driven listener. No Mode C yet | [Real-work lifecycle](../research/PHASE_1_3_REPORT.md) plus future output retention, first-use attribution, recovery and Linux service ownership. Require bounded benefits and owner review before preloading |
| Executable topology | Keep listener and request image separate for further Windows evaluation | P1-F residency and import separation vs signing, trustworthy sibling discovery and portable distribution. Recheck sharing only with a measurable use case |
| IPC | No image IPC. Fixed launch action and OS process completion suffice for this slice | Revisit for real peer requests. Require peer security, bounded data, latency and error tests. Diagnostic stdout is test-only |
| Image representation | Immutable request-owned top-down DIB, checked image-local half-open selection and separate rendering surface. Copy the completed crop to owned bytes | Verify Phase 2 edit and export lifetime, scale, color and copy counts. Keep native handles out of durable data and avoid global geometry assumptions |
| Color management | Preserve source precision or convert at a defined boundary | HDR/SDR reference scenes, gamut mapping, export profile round trips, missing stream metadata |
| Configuration format | Small local text or platform-backed settings | Portable writes, XDG location policy, migration, corruption, atomicity and startup cost |
| Localization implementation | Embedded tables, Windows resources, toolkit catalogs | English/Russian plurals, offline packaging, hotkey labels and layout |
| Minimum Windows 11 build | [25H2 build 26200](../research/WINDOWS_11_REVISION.md) proposal vs managed 24H2 and newer releases | Owner approval, edition lifecycle, API tests and both distributions on actual builds |
| Installer technology | MSI, MSIX, conventional per-user setup | Standard-user lifecycle, signing, portable comparison, repair and removal |
| Linux distribution baseline | Required AppImage and native executable, host ABI and bundled dependencies | Phase 9–11 clean sessions across named distros, glibc symbol needs, FUSE, graphics drivers and relocation |
| Linux integration | Portal and compositor capabilities, X11 mechanisms, shortcuts, clipboard ownership and tray fallback | Phase 9–10 denial, revocation, absent services and paste after exit on Wayland and X11 |
| Update mechanism | Verified signed metadata and platform-specific installation options | Threat review, trust rotation, downgrade, cancellation and offline tests |
| OCR backend | OS recognition where viable or bundled local engine | Package identity, offline languages, accuracy, licensing and memory |
| Recording backend | OS media pipeline or redistributable codec stack | Frame timing, drops, quality, CPU/GPU, recovery and licensing |
| Audio backend | WASAPI endpoints and loopback, Linux audio sources or local library | Consent, device switching, drift, mixing and failure tests |
