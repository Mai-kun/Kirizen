# Kirizen

Kirizen is a free, open-source native desktop project for capturing, annotating and sharing screenshots through local files and the clipboard. The x86-64 targets are Windows 11 and Linux on Wayland and X11. Local recording and OCR are longer-term goals.

**Phase 2.1 · Windows visible SDR capture core.** The root Rust package is a library. An explicit request freezes the authorized visible desktop in memory and can return an exact owned crop. See the [API and limits](docs/ARCHITECTURE.md#visible-sdr-library), [native tests](docs/TESTING.md#capture-core), [accepted scope](docs/adr/0003-visible-sdr.md) and [results](docs/research/PHASE_2_1_REPORT.md). No production executable, clipboard or file output is included.

The [experimental worker and temporary listener](experiments/region/README.md) remain available for manual selection. Their [qualification](docs/research/PHASE_1_4_REPORT.md) missed both activation objectives. The library comparison measures acquisition only.

Earlier work includes the [integrated results](docs/research/PHASE_1_3_REPORT.md), [component comparison](docs/research/PHASE_1_2_REPORT.md), [startup and listener baseline](docs/research/PHASE_1_1_REPORT.md), [platform revision](docs/research/PHASE_0_1_REPORT.md) and [original foundation](docs/research/PHASE_0_REPORT.md).

Windows development and validation come first. We plan a portable executable and installer for Windows 11, and an AppImage and native executable for Linux. Linux support will document differences by desktop and compositor. ARM64 and Flatpak are deferred.

## What should it feel like?

Trigger a capture, select precise pixels across displays, then copy, save or edit. Input should work as soon as the overlay appears. On-demand use should leave no Kirizen processes running. Where supported, users can instead keep a minimal hotkey listener. Core workflows must work with networking blocked. Optional updates are the only application network use.

## Where to start

| Question | Read |
| --- | --- |
| What has the owner approved? | [Requirements](docs/REQUIREMENTS.md) and [decision records](docs/adr/README.md) |
| What do we need to prove first? | [Performance contract](docs/PERFORMANCE.md), [prototype matrix](docs/TESTING.md) and [roadmap](docs/ROADMAP.md) |
| What are the constraints? | [Architecture](docs/ARCHITECTURE.md), [interaction design](docs/DESIGN.md) and [threat model](docs/SECURITY.md) |
| What changed for both platforms? | [Windows 11](docs/research/WINDOWS_11_REVISION.md), [Linux capabilities](docs/research/LINUX_PLATFORM.md), [cross-platform UI](docs/research/CROSS_PLATFORM_UI.md) and [ownership and measurement](docs/research/CROSS_PLATFORM_ARCHITECTURE.md) |
| What did Phase 0 establish? | [Windows](docs/research/WINDOWS_PLATFORM.md), [processes](docs/research/PERFORMANCE_RESEARCH.md), [rendering](docs/research/UI_RENDERING.md) and [product workflows](docs/research/PRODUCT_AND_QUALITY.md) |
| How can I contribute? | [Contributing](docs/CONTRIBUTING.md) and [agent instructions](AGENTS.md) |

[MIT license](LICENSE). Copyright (c) 2026 Mai-kun.
