# Architecture decisions

[0001 · Product and runtime boundaries](0001-product-boundaries.md) — **Accepted** by owner direction. This is the only accepted ADR at foundation time.

Copy the [template](TEMPLATE.md) to the next numbered file for a consequential choice. Index it here. Use **Proposed** during investigation, **Accepted** only with an owner requirement or sufficient authorized evidence, **Rejected** for a declined option and **Superseded** with a link to its replacement. Preserve earlier evidence. Update [current boundaries](../ARCHITECTURE.md) after acceptance. Only the owner may weaken an existing target.

## Unresolved decision backlog

All rows are open. Candidates guide experiments. [Prototype IDs](../TESTING.md) identify the earliest useful evidence. They impose no deadline to choose.

| Decision | Candidates or question | Evidence needed |
| --- | --- | --- |
| Capture backend | Desktop Duplication, Windows Graphics Capture, limited GDI | P1-C/E correctness, first valid frame, access failures and copies by source |
| UI framework | Custom Win32, native controls, Slint, egui | P1-D/E startup, UI Automation, keyboard, bilingual layout, dependency and license review |
| Rendering backend | CPU drawing, Direct2D/DirectWrite, D3D presentation and composition | P1-D/E visible frame timing, power, DPI, text and adapter recovery |
| Process topology | One process or per-request worker | P1-B/F isolation, startup, aggregate peak and retained state |
| Executable topology | Roles in one image or separate listener | Import and residency evidence from P1-A/B/F, packaging impact |
| IPC | None, launch action, bounded local channel | P1-B/F measured need, peer security, latency and failure behavior |
| Image representation | CPU buffers, GPU textures, explicit transfers | P1-C/E plus Phase 2 edit, clipboard and export copy counts |
| Color management | Preserve source precision or convert at a defined boundary | HDR/SDR reference scenes, gamut mapping, export profile round trips |
| Configuration format | Small local text or platform-backed settings | Portable writes, migration, corruption, atomicity and startup cost |
| Localization implementation | Embedded tables, Windows resources, toolkit catalogs | English/Russian plurals, offline packaging, hotkey labels and layout |
| Minimum Windows build | Test Windows 10 22H2 build 19045 first, evaluate LTSC coverage | Owner review, servicing implications and real Windows 10/11 API tests |
| Installer technology | MSI, MSIX, conventional per-user setup | Standard-user lifecycle, signing, portable comparison, repair and removal |
| Update mechanism | Verified signed metadata and payload delivery options | Threat review, trust rotation, downgrade, cancellation and offline tests |
| OCR backend | OS recognition where viable or bundled local engine | Package identity, offline languages, accuracy, licensing and memory |
| Recording backend | OS media pipeline or redistributable codec stack | Frame timing, drops, quality, CPU/GPU, recovery and licensing |
| Audio backend | WASAPI endpoints and loopback or local library | Consent, device switching, drift, mixing and failure tests |
