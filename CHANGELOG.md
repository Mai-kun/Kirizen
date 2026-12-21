# Changelog

## v0.1.0 · Early access (unreleased draft)

Kirizen captures and annotates screenshots, recognizes text with local language
resources and records MP4 or silent GIF files. These workflows work offline.
Windows 11 x64 is the primary target. Linux x86-64 is experimental.

### Setup and privacy

- Open Settings to review first setup in English or Russian. You can skip it
  and return later. Choose on-demand capture or a hotkey listener.
- Windows offers separate controls for including image copies in clipboard
  history and cloud sync. Both default to requesting exclusion. Other apps can
  still retain copies. On Linux, paste while the clipboard window is open.
- Kirizen's own history starts off. If enabled, it can retain original selections
  even after redaction or a canceled save. Turning it off leaves prior entries
  in place.
- Settings can check GitHub for early-access releases. Checks default to manual.
  Both automatic options check when Settings opens. **Update installation is
  disabled** for every package.

### Planned packages

| Platform | Filename | Format |
| --- | --- | --- |
| Windows 11 x64 | `kirizen-0.1.0-windows-x64-portable.zip` | Portable folder with local preferences |
| Windows 11 x64 | `kirizen-0.1.0-windows-x64-setup.exe` | Inno Setup, per user by default |
| Linux x86-64 | `kirizen-0.1.0-experimental-linux-x86_64.tar.xz` | Native archive |
| Linux x86-64 | `kirizen-0.1.0-experimental-linux-x86_64.AppImage` | AppImage |

Inno Setup replaces the private MSI. Keep earlier private builds separate.
There is no in-place MSI upgrade. Both Linux formats need host libraries.
Native desktop qualification is pending. Wayland permissions and available
shortcuts vary by desktop and compositor.

**No public release has been published.** The candidates are unsigned.
Publication awaits privacy, licensing, publisher authenticity and integrity
review. See the [security policy](SECURITY.md) before handling a candidate.

### Known limits

- Optional Print Screen registration is experimental and needs the listener. Windows controls delivery. Win+Shift+S remains reserved.
- An Auto encoder stall has occurred. Preserve any incomplete file and try Software H.264 in a new session. Some dual-display recordings require cursor inclusion. Microphone and simultaneous-source qualification remain open.
- Windows OCR needs installed language support and can require package identity. Clipboard managers and cloud behavior are controlled outside Kirizen.
- The 50 ms activation objective and 16.7 ms stretch objective remain open. Linux testing uses an isolated virtual display.
