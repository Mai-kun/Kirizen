# Architecture decisions

- [0001 · Product and runtime boundaries](0001-product-boundaries.md) — **Accepted**. Earlier platform scope **Superseded** by 0002. All other requirements stand.
- [0002 · Platform strategy and distribution](0002-platform-strategy.md) — **Accepted** by owner direction. Windows 11 first, then Linux on Wayland and X11. The minimum Windows 11 build remains open.

Copy the [template](TEMPLATE.md) to the next numbered file for a consequential choice. Index it here. Use **Proposed** during investigation, **Accepted** only with an owner requirement or sufficient authorized evidence, **Rejected** for a declined option and **Superseded** with a link to its replacement. Preserve earlier evidence. Update [current boundaries](../ARCHITECTURE.md) after acceptance. Only the owner may weaken an existing target.

## Unresolved decision backlog

All rows have status **Proposed**. Candidates guide experiments. Review Linux constraints now using [platform capabilities](../research/LINUX_PLATFORM.md), [UI evidence](../research/CROSS_PLATFORM_UI.md) and [ownership and measurement](../research/CROSS_PLATFORM_ARCHITECTURE.md). Defer Linux backend selection and execution to the port unless explicitly authorized earlier. [Prototype IDs](../TESTING.md) identify the earliest useful evidence. They impose no deadline to choose.

| Decision | Candidates or question | Evidence needed |
| --- | --- | --- |
| Capture backend | [P1-C](../research/PHASE_1_2_REPORT.md) favors GDI for visible SDR. Direct WGC for isolation remains conditional. Defer duplication | P1-E freshness, failed access, WGC closure and lifetime stability. Later test grants, format and stream placement |
| UI framework | Shared editor or platform overlays using native controls, Slint or egui | P1-D/E startup, UI Automation, later AT-SPI, keyboard, bilingual layout, dependency and license review |
| Rendering backend | [P1-D](../research/PHASE_1_2_REPORT.md) favors Win32 DIB for the SDR overlay. Revisit GPU presentation for a demonstrated bottleneck. Editor and text remain open | P1-E first visible interaction, transient content, power, DPI, text and adapter recovery. Check buffer import and Wayland placement constraints |
| Process topology | One process or per-request worker | [P1-A/B no-op baseline](../research/PHASE_1_1_REPORT.md) plus P1-F isolation, real cleanup, aggregate peak, retained state, Linux service ownership and exit |
| Executable topology | Roles in one image or separate listener | Import and residency evidence from P1-A/B/F, Windows portable and Linux packaging impact |
| IPC | None, launch action, bounded local pipe or Unix socket | P1-B/F measured need, peer security, latency and failure behavior |
| Image representation | CPU buffers, GPU textures, explicit transfers | P1-C/E plus Phase 2 edit, clipboard and export copy counts. Avoid assuming global geometry or lasting access to borrowed pixels |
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
