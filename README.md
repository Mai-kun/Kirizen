# Kirizen

**English** · [Русский](README.ru.md)

Kirizen is a free, open-source screenshot app. Select part of the screen, annotate it, copy it or save it to a file. You can also recognize text and pick colors. On Windows, record an MP4 or a short silent GIF. These tools work offline, without an account or telemetry.

## Download v0.1.6 · Early access

| Download | Platform · Платформа |
|---|---|
| [Setup · Установщик](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-windows-x64-setup.exe) | Windows 11 x64 |
| [Portable ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-windows-x64-portable.zip) | Windows 11 x64 |
| [Native archive · Архив](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-experimental-linux-x86_64-full.tar.xz) | Experimental Linux x86-64 |
| [AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-experimental-linux-x86_64.AppImage) | Experimental Linux x86-64 |

[Release and verification files](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.6) · [Components and licenses](docs/research/release_0_1_6/COMPONENTS.md)



Kirizen 0.1.6 adds a capture action panel, clearer editor and export controls, history thumbnails and an accent picker. Windows users can opt in to Win+Shift+S interception after reviewing the warning. Fresh profiles allow local Windows clipboard history and keep cloud sync and Kirizen history off. Existing choices are preserved. Kirizen leaves Windows settings alone. CopyQ may skip cloud-denied images in automatic history.

Both Linux formats now include the experimental recorder. Recording needs compatible host services and an external FFmpeg installation. Read the [Linux requirements](linux/DEPENDENCIES.md) first.

### Upgrade safely

Save your work, stop the listener and close other Kirizen windows. Back up your profile and history. Keep the same installation type.

- **Windows Portable v0.1.1** can use Check for updates in Settings. Close Settings to apply. For manual upgrades, extract into a fresh folder and copy your own `settings.ini`, `recorder.ini` and `Kirizen-History-v1` if present. Keep the original folder.
- **Installed v0.1.1** needs one manual Setup upgrade in the existing per-user location. Leave the user profile in place. **v0.1.0** users should follow the manual portable steps.
- **Linux** users should extract the full archive into a new directory or put the new AppImage in a writable location and mark it executable. Keep your XDG data. The old native client cannot discover the full archive. No bridge archive is published.
- **Private v0.1.6** users should verify the public files manually. The updater skips equal versions.

The approved packages retain their original bytes. This notice supersedes the bundled guides’ evaluation labels, test catalog references and Linux bridge instructions. Use only this release’s production-signed catalog. [Verification and migration](docs/DISTRIBUTION.md). Windows binaries lack Authenticode. Respect OS warnings.

**Limits.** The minimal Windows listener passed the 1 MiB target. Interactive activation missed 50 ms and the 16.7 ms stretch goal. A 30-second 1080p60 test decoded 1,799 distinct images in 1,800 frames. Native Linux desktops, physical audio devices, HDR and mixed DPI remain incompletely qualified. Test noncritical content before relying on recording.

## First steps on Windows

1. Open **Kirizen Settings** to choose English or Russian and select **Take a quick tour**. You can review appearance, launch mode, shortcuts, capture actions and privacy before saving with **Finish**. **Skip setup** keeps your current preferences. To return, choose **General → Run setup again**.
2. Hide sensitive content on **all displays**. Open **Kirizen Capture** or run `kirizen.exe`. Kirizen freezes the visible desktop across all supported screens. No background process is required.
3. Drag over the area you want. Press **Ctrl+S** to save a PNG, **Ctrl+E** to edit or **Esc** to cancel. **Enter** initially copies the selection, replacing your clipboard. Paste with **Ctrl+V** in the receiving app.

![Kirizen setup in English on Windows](docs/screenshots/setup.png)

## Settings and shortcuts

For repeated captures, enable **General → Keep hotkeys active in the background** and select **Apply**, or run `kirizen-listener.exe`. **Ctrl+Alt+F8** starts a capture. **Ctrl+Alt+F9** stops the listener. Finish open edits, saves or recordings separately. The tray icon and startup at sign-in are separate choices.

To replace Win+Shift+S, review the keyboard hook warning in Settings before opting in. If replacement is unavailable, keep a separate shortcut. Windows accessibility settings also affect Print Screen.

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

## Resources

[Windows](packaging/USAGE.md) · [Linux](linux/USAGE.md) · [Building and testing](docs/TESTING.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
