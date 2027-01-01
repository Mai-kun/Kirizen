# Kirizen

**English** · [Русский](README.ru.md)

Kirizen is a free, open-source screenshot app. Select part of the screen, annotate it, copy it or save it to a file. You can also recognize text and pick colors. On Windows, record an MP4 or a short silent GIF. These tools work offline, without an account or telemetry.

Resize or maximize Settings as needed. Each copy remembers its window on this PC. **Apply** and **Close** stay in view when you scroll. Under **Hotkeys**, Apply refreshes the running listener’s status. The separate 12-second test shows whether this listener received Win+Shift+S.

New Windows profiles check for updates automatically. Choose Stable or Early access in **Settings → About**. Earlier profiles retain early access and manual-only choices.

## Download · Stable

| Download · Скачать | Platform · Платформа |
|---|---|
| [Setup · Установщик](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.2/kirizen-0.2.2-windows-x64-manual-setup.exe) | Windows 11 x64 · v0.2.2 |
| [Portable ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.2/kirizen-0.2.2-windows-x64-portable.zip) | Windows 11 x64 · v0.2.2 |
| [Native archive · Архив](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.2/kirizen-0.2.2-experimental-linux-x86_64-full.tar.xz) | Experimental Linux x86-64 · v0.2.2 |
| [AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.2/kirizen-0.2.2-experimental-linux-x86_64.AppImage) | Experimental Linux x86-64 · v0.2.2 |

[Release and verification files](https://github.com/Mai-kun/Kirizen/releases/tag/v0.2.2) · [Components and licenses](docs/research/release_0_2_2/COMPONENTS.md)

Open **Kirizen** to select a screenshot or recording. Hide sensitive content before launch. Press **Ctrl+,** for Settings or **Esc** to cancel. Use **Ctrl+Alt+F8** with the listener running. Click a quick-copy notification to edit that screenshot. Paste a completed recording into Explorer with **Ctrl+V**. Under **Recording → T**, configure copying and permanent saving separately.

**Upgrading to v0.2.2** · Back up settings, history and media. Quit the listener with **Ctrl+Alt+F9** and close all windows. Run manual Setup in the same folder and with the same rights. If interrupted, preserve the folder and rerun that installer. Portable v0.1.7 and v0.2.0 discover the v0.2.1 prerelease bridge first. From v0.2.1, both Stable and Early access can discover v0.2.2. You can also extract to a fresh folder and copy your profile. Linux remains experimental.

[Signature verification](docs/DISTRIBUTION.md#trust) · Windows binaries lack Authenticode signatures. Review [the release notes and limitations](docs/research/release_0_2_2/RELEASE.md) before upgrading.

## Edit an image

Press **Ctrl+E** on a selection or choose **Capture → Open PNG** in Settings. Add arrows, numbers or text, crop or resize. Use the wheel to zoom, **Ctrl+0** to fit, **Ctrl+1** for actual size and **Ctrl+Z** or **Ctrl+Y** to undo or redo. For keyboard drawing, press **F6**, move with arrows and press Enter to begin and end a mark. Save a new PNG, JPEG or lossless WebP. Copying leaves the document unsaved.

To hide private information, use **Redact to PNG**. Drag a rectangle with a margin, confirm, then inspect the new PNG before sharing. Blur and pixelation are visual effects. The original document and any history entries still contain the original pixels.

## Resources

[Windows](packaging/USAGE.md) · [Linux](linux/USAGE.md) · [Building and testing](docs/TESTING.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
