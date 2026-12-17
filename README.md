# Kirizen

Kirizen is a free, open-source native desktop project for capturing, annotating and sharing screenshots through local files and the clipboard. The x86-64 targets are Windows 11 and Linux on Wayland and X11. Local recording and OCR are longer-term goals.

## Capture on Windows 11

Run `target/release/kirizen.exe` to freeze the visible SDR desktop. Launching it authorizes capture of **all displays**. Only the region you confirm can be copied or saved. The [capture limits](docs/ARCHITECTURE.md#visible-sdr-library) apply.

| Action | Control |
| --- | --- |
| Select | Left-drag in either direction, including across a seam. Click once for a single pixel. Drag again to replace the region. |
| Move | Arrow keys shift the selection one physical pixel |
| Copy | Enter or Ctrl+C replaces the clipboard. Other apps can read the image. [Paste after exit still needs confirmation](docs/research/PHASE_3_1_REPORT.md#owner-checklist). |
| Save | Ctrl+S opens the Windows Save dialog. Choose a **new** PNG in an existing trusted local folder. |
| Cancel | Escape dismisses the selection or the save dialog |

For temporary resident mode keep both binaries together in a trusted directory and run `target/release/kirizen-listener.exe`. Press **Ctrl+Alt+F8** to capture, **Ctrl+Alt+F9** to unregister and quit. Finish or cancel an open Save dialog separately. Direct capture needs no listener or installation.

See [building and verification](docs/TESTING.md#production-application), [Phase 3.1 results](docs/research/PHASE_3_1_REPORT.md), [output library](docs/research/PHASE_2_2_REPORT.md) and [capture core](docs/research/PHASE_2_1_REPORT.md). The [region experiment](experiments/region/README.md) remains a regression control. The original [activation targets](docs/PERFORMANCE.md) remain missed.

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
