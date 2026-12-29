# Kirizen

**English** · [Русский](README.ru.md)

Kirizen is a free, open-source screenshot app. Select part of the screen, annotate it, copy it or save it to a file. You can also recognize text and pick colors. On Windows, record an MP4 or a short silent GIF. These tools work offline, without an account or telemetry.

## Download · Early access

| Download · Скачать | Platform · Платформа |
|---|---|
| [Setup · Установщик](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.7/kirizen-0.1.7-windows-x64-manual-setup.exe) | Windows 11 x64 · v0.1.7 |
| [Portable ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.7/kirizen-0.1.7-windows-x64-portable.zip) | Windows 11 x64 · v0.1.7 |
| [Native archive · Архив](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-experimental-linux-x86_64-full.tar.xz) | Experimental Linux x86-64 · v0.1.6 |
| [AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-experimental-linux-x86_64.AppImage) | Experimental Linux x86-64 · v0.1.6 |

[Release and verification files](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.7) · [Components and licenses](docs/research/release_0_1_7/COMPONENTS.md)

Open **Kirizen** from Start or double-click `kirizen.exe` in Explorer. Home brings capture, recording, editing, history, settings and updates into one window. See the active shortcut and start or stop the background listener without changing what happens at sign-in. Closing Home leaves an active listener running.

**Installed on Windows? Download Setup manually this time.** Save your work, back up your profile, stop the listener and close Kirizen. Run the linked installer in the same folder and with the same installation scope. Normal Setup updates the uninstaller and replaces the old shortcuts with one Start entry and an optional desktop shortcut. It preserves user-modified links. Older installed copies won’t offer this migration in Settings.

**Portable** users on v0.1.6 can choose **Settings → About → Check for updates**. Stop the listener and close other Kirizen windows before applying the update. For a manual upgrade, extract the ZIP to a fresh folder and copy your own `settings.ini`, `recorder.ini` and optional `Kirizen-History-v1` before launch. Keep the original folder.

**Linux** stays on [v0.1.6](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.6). Use that release’s signed catalog for both experimental downloads. Native desktop qualification remains pending.

**Verification.** Use the [verification guide](docs/DISTRIBUTION.md#trust) to check the Ed25519 signature on `update.json` and compare the file name, size and SHA-256. Windows executables lack Authenticode signatures. Respect Windows security warnings. The verified packages retain the original guide. These notes supersede its private evaluation label, update instructions and installer filename.

## First steps on Windows

1. Open **Kirizen → Settings** to choose English or Russian and select **Take a quick tour**. You can review appearance, launch mode, shortcuts, capture actions and privacy before saving with **Finish**. **Skip setup** keeps your current preferences. To return, choose **General → Run setup again**.
2. Hide sensitive content on **all displays**. Open **Kirizen → Capture region** or run `kirizen.exe --region`. Kirizen freezes the visible desktop across all supported screens. No background process is required.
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

Open **Kirizen → Record screen** or run `kirizen-recorder.exe`. Choose a visible region, monitor or desktop, then MP4 or silent GIF. Keep private windows out of view. For MP4, review system sound and microphone before each start. Both start off on first use. Kirizen can remember playback settings. Select the microphone again for every recording.

## Resources

[Windows](packaging/USAGE.md) · [Linux](linux/USAGE.md) · [Building and testing](docs/TESTING.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
