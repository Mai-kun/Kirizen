# Kirizen

Kirizen is a free, open-source native desktop project for capturing, annotating and sharing screenshots through local files and the clipboard. The x86-64 targets are Windows 11 and Linux on Wayland and X11. Local recording and OCR are longer-term goals.

## Capture on Windows 11

Run `target/release/kirizen.exe` to freeze the visible SDR desktop. Launching it authorizes capture of **all displays**. Only the region you confirm can be copied or saved. The [capture limits](docs/ARCHITECTURE.md#visible-sdr-library) apply.

| Action | Control |
| --- | --- |
| Select | Left-drag in either direction, including across screens. Click for one pixel. Drag again to replace the region. |
| Move | Arrow keys shift the selection one physical pixel |
| Confirm | Enter uses your chosen action, initially Copy. Ask opens a menu. |
| Copy | Ctrl+C replaces the clipboard. The owner confirmed Enter and paste into Paint after exit. |
| Save | Ctrl+S asks for a new PNG name unless you configured a local folder |
| Cancel | Escape dismisses the selection, action menu or save dialog |

## Settings and shortcuts

Keep the three release files together in a trusted directory. No installation is required.

1. Open **`kirizen-settings.exe`**. Use **Ctrl+Tab** and **Ctrl+Shift+Tab** to change sections, Tab to move through controls and Space to activate a focused button. Click **Apply** to commit. Close discards unsaved edits.
2. **General** selects English, Russian or Windows language. Start or stop the background listener here or run **`kirizen-listener.exe`** directly. The tray icon and Windows sign-in registration are separate opt-ins. Changing sign-in behavior asks for confirmation.
3. **Hotkeys** changes the capture shortcut. The default is **Ctrl+Alt+F8**. Use two modifiers with letters or digits. Avoid shortcuts already in use. **Ctrl+Alt+F9** quits the listener. If enabled, the tray icon starts a capture and its context menu opens settings or exits. Finish any open save dialog separately.
4. **Capture** sets Enter to Copy, Save PNG, Copy and save, or Ask. Copy runs first, so canceling a save cannot undo it. Leave the folder blank to choose a file each time or enter an existing, trusted local folder for UTC-dated names. Files are never silently replaced. Hints and success notices can be switched independently.
5. **Appearance** provides light, dark and system themes, an accent (`#RRGGBB`), motion for settings navigation and optional system sound on output. Changes affect subsequent captures.

Kirizen keeps preferences in `%LOCALAPPDATA%\Kirizen\settings.ini`. For portable settings put an empty `kirizen.portable` file beside the executables in a writable, private directory before launching. The file can include a destination path. Avoid synced folders. Windows receives a request to exclude clipboard images from history and device sync. Other applications can still read them.

See [building and verification](docs/TESTING.md#production-application), [Phase 3.2 results](docs/research/PHASE_3_2_REPORT.md), [Phase 3.1 baseline](docs/research/PHASE_3_1_REPORT.md), [outputs](docs/research/PHASE_2_2_REPORT.md) and [capture core](docs/research/PHASE_2_1_REPORT.md). Activation [objectives](docs/PERFORMANCE.md) remain missed.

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
