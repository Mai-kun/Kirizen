# Kirizen

**v0.1.0 downloads** · [Windows portable](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.0/kirizen-0.1.0-windows-x64-portable.zip) · [Experimental Linux screenshots and editor, no recorder](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.0/kirizen-0.1.0-experimental-linux-x86_64.tar.xz) · [Verify authenticity](docs/DISTRIBUTION.md#trust). Setup and AppImage are withheld.

**English** · [Русский](README.ru.md)

Kirizen is a free, open-source desktop app for screenshots and screen recording. Select part of the screen, mark it up, copy it or save it to a file. You can also recognize text, pick a color or record an MP4 or a short silent GIF. These tools work offline, without an account or telemetry.

**v0.1.0 · Early access.** [Browse GitHub Releases](https://github.com/Mai-kun/Kirizen/releases) for downloads, release notes and verification files. Check the **Assets** list for each prerelease. A source archive contains code to build yourself. Only the application packages listed for that release are available to run.

## Get started

**Windows 11 x64** is the primary platform. For the portable edition, look for `kirizen-0.1.0-windows-x64-portable.zip`. Verify the download using the release instructions. Extract into a fresh, writable local folder under your control. Keep the four programs and `kirizen.portable` together. Run `kirizen-settings.exe` for setup or `kirizen.exe` for an immediate capture.

The Windows programs have **no Authenticode signature**. Follow Windows security warnings. Use a trusted source for the first download. A SHA-256 checksum alone cannot establish who published it.

Windows needs the x64 Visual C++ runtime. Windows OCR requires local languages and can be unavailable without packaged app identity. The recorder also needs Media Foundation, even for GIF. Keep private 0.1.1 and 0.1.2 installations separate. See the [Windows installation and removal guide](docs/DISTRIBUTION.md) before switching packages.

Installer and experimental Linux downloads may be absent from a prerelease. Linux x86-64 builds depend on [host libraries](linux/DEPENDENCIES.md). From a native build or extracted Linux archive, run `./kirizen --settings`. For an AppImage, make the verified file executable and pass `--settings`.

## First steps on Windows

1. Open **Kirizen Settings** to choose English or Russian and select **Take a quick tour**. You can review appearance, launch mode, shortcuts, capture actions and privacy before saving with **Finish**. **Skip setup** keeps your current preferences. To return, choose **General → Run setup again**.
2. Hide sensitive content on **all displays**. Open **Kirizen Capture** or run `kirizen.exe`. Kirizen freezes the visible desktop across all supported screens. No background process is required.
3. Drag over the area you want. Press **Ctrl+S** to save a PNG, **Ctrl+E** to edit or **Esc** to cancel. **Enter** initially copies the selection, replacing your clipboard. Paste with **Ctrl+V** in the receiving app.

![Kirizen setup in English on Windows](docs/screenshots/setup.png)

## Settings and shortcuts

For repeated captures, enable **General → Keep hotkeys active in the background** and select **Apply**, or run `kirizen-listener.exe`. **Ctrl+Alt+F8** starts a capture. **Ctrl+Alt+F9** stops the listener. Finish open edits, saves or recordings separately. The tray icon and startup at sign-in are separate choices.

Kirizen registers shortcuts with Windows without keyboard hooks. [Windows integration](docs/WINDOWS_SHORTCUTS.md) offers a separate experimental Print Screen request. Turn off Windows’ Print Screen snipping preference first. Win+Shift+S stays reserved. If the capture shortcut is busy, choose another in **Hotkeys** or launch Capture directly. **Restore Windows shortcuts** resets Kirizen to Ctrl+Alt+F8 and stops the listener when saved. Disable startup separately if you want it to stay off after sign-in.

Under **Capture**, choose what Enter does, add a delay or specify an existing local folder for automatic PNG names. Leave it blank to choose a file each time. **Copy and save** copies first, even if you cancel the save. Choose **Edit** to review before copying. Use **Ctrl+Tab** to change sections and **Tab** to move between controls.

## Capture on Windows 11

| Goal | Controls |
| --- | --- |
| Refine a rectangle | Drag again to replace it. Arrows move it one pixel. Shift+arrows adjust the right or bottom edge. **Z** toggles the magnifier. |
| Select a larger area | **M** selects the monitor under the pointer, **A** all screens and **W** the visible window bounds. Anything covering that window stays in the image. |
| Reuse a region | **R** recalls a rectangle during the same listener session if the display layout matches. |
| Trace a shape | Press **F** and drag around the subject. PNG keeps the outside transparent. Press **F** again for rectangles. |
| Read text or sample color | Select an area and press **O** for offline OCR with installed English or Russian recognition languages. In rectangle mode, point and press **P** for HEX, RGB or HSV. |
| Capture a scrolling page | Select a rectangle inside one window. Press **S**, scroll down with some overlap, wait for the page to settle and press **Ctrl+Alt+F6**. Repeat as needed. **Ctrl+Alt+F7** opens the result in the editor. Check the joins. **Ctrl+Alt+F5** cancels. |

## Edit an image

Press **Ctrl+E** on a selection or choose **Capture → Open PNG** in Settings. Add arrows, numbers or text, crop or resize. Use the wheel to zoom, **Ctrl+0** to fit, **Ctrl+1** for actual size and **Ctrl+Z** or **Ctrl+Y** to undo or redo. For keyboard drawing, press **F6**, move with arrows and press Enter to begin and end a mark. Save a new PNG, JPEG or lossless WebP. Copying leaves the document unsaved.

To hide private information, use **Redact to PNG**. Drag a rectangle with a margin, confirm, then inspect the new PNG before sharing. Blur and pixelation are visual effects. The original document and any history entries still contain the original pixels.

## Record locally on Windows 11

Open **Kirizen Recorder** or run `kirizen-recorder.exe`. Choose a visible region, monitor or desktop, then MP4 or silent GIF. Keep private windows out of view. For MP4, review system sound and microphone before each start. Both start off on first use. Kirizen can remember playback settings. Select the microphone again for every recording.

Choose a new local file. **Ctrl+Alt+F10** pauses or resumes and **Ctrl+Alt+F11** stops by default. Wait for the saved status. Silent audio can produce a warning. A missing requested audio stream can prevent saving. A failed recording may leave a sensitive incomplete file beside the destination. See [recording controls and troubleshooting](packaging/USAGE.md).

## Experimental Linux

Native desktop testing is still pending. Use `./kirizen --diagnose` to inspect available features. Run `./kirizen` for one capture, `./kirizen --record` for recording or `./kirizen --listen` for shortcuts. Where granted, **Ctrl+Shift+F8** captures and **Ctrl+Shift+F9** quits the listener. The optional tour is available in Settings.

X11 captures visible desktop pixels. On Wayland the desktop controls permissions, sources and shortcuts. The portal may leave a screenshot outside Kirizen history. Paste while the clipboard window is open. Linux clipboard managers may retain or sync copies. See the [Linux guide](linux/USAGE.md).

## Privacy and updates

- **Screenshot history is off by default.** If enabled, it can keep the unedited selection even after redaction or a canceled save. Turning it off leaves past images. Clear them separately in **History and files** on Windows. The `Kirizen-History-v1` folder sits beside `settings.ini` in `%LOCALAPPDATA%\Kirizen` or in the portable folder. Choose private, unsynced storage.
- **Windows clipboard history and device sync** have separate controls under **Privacy**. Both are off by default. Kirizen asks Windows to exclude copied images unless you allow them. It requests exclusion for copied text regardless. Windows controls retention and sync. Other apps can read the clipboard.

### Choose how to update

In Kirizen Settings, open **About** on Windows or **General** on Linux. Updates use the system `curl` to contact GitHub Releases. Capture and recording work offline.

- **Manual** is the default. Choose **Check for updates** when ready.
- **Automatic checks** look for updates when you reopen Settings. You decide whether to download and install.
- **Unattended updates** require explicit opt-in. When you reopen Settings, Kirizen can download a verified update and install it on close without asking again. Select manual mode and save to turn automation off.

In-app installation is limited to qualified portable packages. The updater checks the release manifest's Ed25519 signature against the built-in public key and verifies the package's SHA-256 before installation. Installer-based Windows copies, AppImages and unsupported layouts require manual installation.

**Before closing Settings to apply an update**, finish work, close all other Kirizen windows and stop the listener. If Kirizen is busy or lacks write access, correct the problem and retry. After an interruption, check the installed version. If the files may be incomplete, keep the old directory and extract a verified package to a new private folder. Transfer only your own settings, history and documents.

## Limits and development

Capture requires a [supported SDR display layout](docs/ARCHITECTURE.md#visible-sdr-library). HDR and isolated window capture are unsupported. Previous Windows measurements missed the [activation targets](docs/PERFORMANCE.md). Recording rates can drop under load. Auto encoding has occasionally stalled. Cursor exclusion can fail on multiple monitors. Microphone and combined-source recording still need device qualification. See the [capability matrix](docs/research/phase_13/MATRIX.md) for what has been tested.

[Build and test](docs/TESTING.md#production-application) · [Contribute](docs/CONTRIBUTING.md) · [Requirements](docs/REQUIREMENTS.md) · [Roadmap](docs/ROADMAP.md) · [Architecture](docs/ARCHITECTURE.md) · [Decisions](docs/adr/README.md) · [Design](docs/DESIGN.md) · [Security](docs/SECURITY.md) · [Project instructions](AGENTS.md)

[MIT license](LICENSE). Copyright (c) 2026 Mai-kun. Keep the [third-party notices](THIRD_PARTY_NOTICES.txt) with the binaries. This software is based in part on the work of the Independent JPEG Group.
