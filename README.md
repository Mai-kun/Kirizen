# Kirizen

Kirizen is a free, open-source native desktop project for capturing, annotating and sharing screenshots through local files and the clipboard. The x86-64 targets are Windows 11 and Linux on Wayland and X11. Windows OCR works offline with installed recognition languages. A separate Windows recorder saves MP4 and GIF locally.

**0.1.2 · Private evaluation.** See the [Windows package guide](docs/DISTRIBUTION.md), [capability matrix](docs/research/phase_12/MATRIX.md) and [hardening report](docs/research/FINAL_HARDENING_REPORT.md) for verification and remaining release requirements. Packages are private and unsigned. Update checks are disabled.

## Experimental Linux x86-64

Run `bash linux/build.sh gate` from the repository root with the [native prerequisites](linux/DEPENDENCIES.md) and a Rust 2024 toolchain. This builds `target/release/kirizen` and `target/release/kirizen-recorder` unless CARGO_TARGET_DIR is set. Use `./kirizen --diagnose`, `./kirizen --settings` or `./kirizen` from that directory. The private native archive and AppImage both use host libraries.

For recording use `./kirizen --record`. Apply saves preferences. Confirm microphone use separately for each attempt. Keep the control panel outside the capture area. For startup failures use `./check-runtime.sh` beside the native binaries or pass `--check-runtime` to the AppImage.

Read the [Linux guide](linux/USAGE.md), [capability matrix](docs/research/phase_9_11/MATRIX.md) and [implementation report](docs/research/PHASE_9_11_REPORT.md). Linux is native-unqualified. X11 captures visible root pixels. Wayland requests authorization and a portal-created file may persist independently of history. Use Ctrl+Shift+F8 and Ctrl+Shift+F9 with the Linux listener where granted. Paste while the visible clipboard owner remains open.

## Capture on Windows 11

Run `target/release/kirizen.exe` to freeze the visible SDR desktop. Launching it authorizes capture of **all displays**. Only the region you confirm can be copied or saved. The [capture limits](docs/ARCHITECTURE.md#visible-sdr-library) apply.

| Action | Control |
| --- | --- |
| Select | Left-drag in either direction, including across screens. Click for one pixel. Drag again to replace the region. |
| Move | Arrows move one physical pixel. Shift+arrows adjust the right or bottom edge. |
| Select a screen | M selects the monitor under the pointer. A selects all displays. |
| Suggest a window | W previews the visible desktop rectangle under the pointer. Overlapping content stays visible. Drag to override. |
| Precision | Z toggles magnification. R recalls a rectangular selection while the listener is running on the same display layout. |
| Freeform | F, then trace a closed shape by dragging. The saved PNG is transparent outside the contour. F returns to rectangles. |
| Recognize text | Select a region and press O. Choose English or Russian. Copy text only if desired. |
| Sample a color | Point at a pixel and press P in rectangular mode. Inspect the lens and choose HEX, RGB or HSV to copy. |
| Scrolling screenshot | Select a rectangle inside one scrollable window, press S to capture the first frame. Scroll down a little, let the view settle and press Ctrl+Alt+F6. Repeat with overlap. Ctrl+Alt+F7 ends and opens the editor. Ctrl+Alt+F5 cancels. Check the joins before saving. |
| Edit | Ctrl+E opens the selected pixels in the editor |
| Confirm | Enter uses your chosen action, initially Copy. Ask opens a menu. |
| Copy | Ctrl+C replaces the clipboard. The owner confirmed Enter and paste into Paint after exit. |
| Save | Ctrl+S asks for a new PNG name unless you configured a local folder |
| Cancel | Escape dismisses the selection, action menu or save dialog |

## Record locally on Windows 11

1. Open **Screen recording** in Settings or the tray menu, or launch `target/release/kirizen-recorder.exe`. No listener is required. Keep this window open for the session.
2. Select a region, one monitor or the desktop. Choose MP4 at 30 or 60 requested FPS or a short silent GIF. The size setting is a ceiling. For MP4 you can choose Auto or Software, bitrate, playback device and microphone. Both inputs default off. Review playback before each start. The recorder remembers your last selection and gains in a private recorder.ini file. A preferred microphone is labeled for convenience and always needs a fresh selection. A canceled start can still update preferences.
3. Choose pointer behavior and countdown. Click **Choose destination and start**. For a region, drag in either direction and release, or use arrows and Shift to adjust before Enter. Escape cancels. Select a new file in a private local folder. Keep other apps and sensitive information out of view. Everything visible in the rectangle can be recorded.
4. Use the compact panel or **Ctrl+Alt+F10** to pause or resume and **Ctrl+Alt+F11** to stop. Change either key in the recorder before starting. Stop during countdown cancels. Keep the process open through finalization. Check the saved status and dropped count. A failed operation can leave a `Kirizen-*.incomplete.mp4` or `.gif` beside the requested file. Treat it as sensitive and potentially unplayable.
5. S− and M− mean system audio and microphone are off. **Signal** means recent nonzero samples. **Silent** means recent data without a detected signal. **No data** means no recent packets. These indicators cannot certify audibility. Quiet sources or a silent mix can produce a saved file with a warning. A requested input with no packets during a recording segment or a gap of two seconds blocks publication. An idle playback endpoint may stop delivering packets. Check the endpoint, source playback and gain before retrying.
6. Close the recorder separately. See [recording limits and verification](docs/research/PHASE_8_1_REPORT.md). Isolated windows remain out of scope.

## Settings and shortcuts

Keep the four release files together in a trusted directory. No installation is required.

1. Open **`kirizen-settings.exe`**. Use **Ctrl+Tab** and **Ctrl+Shift+Tab** to change sections, Tab to move through controls and Space to activate a focused button. Click **Apply** to commit. Close discards unsaved edits.
2. **General** selects English, Russian or Windows language. Start or stop the background listener here or run **`kirizen-listener.exe`** directly. The tray icon and Windows sign-in registration are separate opt-ins. Changing sign-in behavior asks for confirmation.
3. **Hotkeys** changes the capture shortcut. The default is **Ctrl+Alt+F8**. Use two modifiers with letters or digits. Avoid shortcuts already in use. **Ctrl+Alt+F9** quits the listener. If enabled, the tray icon starts a capture and its context menu opens settings, history or the recorder and can exit the listener. Finish any open save dialog separately.
4. **Capture** sets Enter to Copy, Save PNG, Copy and save, Ask, Edit or OCR. Choose no delay, 3, 5 or 10 seconds before capture. Escape cancels the countdown. Copy runs first, so canceling a save cannot undo it. Leave the folder blank to choose a file each time or enter an existing, trusted local folder for UTC-dated names. Files are never silently replaced. Hints and success notices can be switched independently.
5. **Appearance** provides light, dark and system themes, an accent (`#RRGGBB`), motion for settings navigation and optional system sound on output. Changes affect subsequent captures.

6. **History and files** controls JPEG quality, optional local history and the automatic PNG name. For example, try `{date}-{mode}-{width}x{height}-{seq}`. Use `{time}` for UTC time. Include `{seq}` for numbered collision retries. Select an existing private output folder on Capture.

**History is off by default.** Open it from **History and files**, the tray menu or run `kirizen.exe --history`. Opting in stores the original selection beside settings before editing or saving. Even canceled saves and later redactions can leave originals. Anyone with access to that folder can read them. Switch off to stop adding entries. Clear existing entries separately. Ordinary deletion cannot guarantee erasure.

Kirizen keeps preferences in `%LOCALAPPDATA%\Kirizen\settings.ini`. For portable settings put an empty `kirizen.portable` file beside the executables in a writable, private directory before launching. The file can include a destination path. Avoid synced folders. Windows receives a request to exclude clipboard images from history and device sync. Other applications can still read them.

## Edit an image

Use **Ctrl+E** on a selection or **Open PNG** under Capture in Settings. You can also run `target/release/kirizen.exe --open` for the file picker or supply an absolute local PNG path after `--open`. Transparent pixels appear over checks. Save to a new name. No session is autosaved.

- Choose a tool on the left. Set color, width, opacity, fill or text in the row above the canvas. Click to place text, drag to draw or crop. Erasing restores the underlying original. Covering content is unsafe for redaction.
- Scroll to zoom, middle-drag to pan. **Ctrl+0** fits and **Ctrl+1** shows actual size. **Ctrl+R** rotates clockwise. Use Resize for new pixel dimensions.
- **Tab** visits controls. **F6** focuses the canvas. Move with arrows, hold Shift for larger steps and use Enter or Space to start and finish a mark. **Ctrl+Z/Y** undo and redo.
- Use Copy or Save PNG in the top row. A star means unsaved. Copy keeps this state. Close each editor separately, even after quitting the listener. You can capture again while editing.

- Click a swatch, enter #RRGGBB, open the palette or sample a pixel. Use Blur or Pixelate for visual effects. Step adds numbers. Use the double arrow to mark a span.
- To hide a rectangle in a **new PNG**, select Redact and drag over the sensitive pixels with a margin. Confirm and pick a fresh filename. Inspect the saved result. Original images, history and edits remain unchanged. Switch tools to resume ordinary outputs. See [limits](docs/SECURITY.md#offline-output-boundaries).
- Ctrl+T recognizes text on the current document. JPEG and lossless WebP use explicit destinations. PNG and WebP preserve transparency. Clipboard images and JPEG require confirmation to flatten transparent areas onto white.
- Fit follows window resizing. Wheel zoom switches to manual zoom, which retains scale. Use Ctrl+0 to follow the window again.

See the [Phase 7 review](docs/research/PHASE_7_REPORT.md), [updated comparison](docs/research/phase_7/PARITY.md), [Phase 6 review](docs/research/PHASE_6_REPORT.md), [capability matrix](docs/research/phase_6/PARITY.md) and [combined editor and capture report](docs/research/PHASE_4_5_REPORT.md) and [still-image comparison](docs/research/phase_4_5/PARITY.md).

See [building and verification](docs/TESTING.md#production-application), [Phase 3.2 results](docs/research/PHASE_3_2_REPORT.md), [Phase 3.1 baseline](docs/research/PHASE_3_1_REPORT.md), [outputs](docs/research/PHASE_2_2_REPORT.md) and [capture core](docs/research/PHASE_2_1_REPORT.md). Activation [objectives](docs/PERFORMANCE.md) remain missed.

Earlier work includes the [integrated results](docs/research/PHASE_1_3_REPORT.md), [component comparison](docs/research/PHASE_1_2_REPORT.md), [startup and listener baseline](docs/research/PHASE_1_1_REPORT.md), [platform revision](docs/research/PHASE_0_1_REPORT.md) and [original foundation](docs/research/PHASE_0_REPORT.md).

Windows development and validation come first. Windows and Linux packages remain private and unsigned. Linux support will document differences by desktop and compositor. ARM64 and Flatpak are deferred.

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

[MIT license](LICENSE). Copyright (c) 2026 Mai-kun. Distribute the [third-party notices](THIRD_PARTY_NOTICES.txt) with the binaries. This software is based in part on the work of the Independent JPEG Group.
