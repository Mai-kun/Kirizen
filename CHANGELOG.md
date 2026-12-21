# Changelog

## v0.1.0 · Early access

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
  Choose notification or explicitly opt in to unattended signed portable updates.

### Packages

Windows 11 x64 portable includes recording. Experimental Linux x86-64 tar.xz includes screenshot and editing tools only. The Linux recorder remains in source. Setup and AppImage are withheld. Keep private 0.1.1 and 0.1.2 copies separate. See [release verification](docs/DISTRIBUTION.md#trust).

### Known limits

- Optional Print Screen registration is experimental and needs the listener. Windows controls delivery. Win+Shift+S remains reserved.
- An Auto encoder stall has occurred. Preserve any incomplete file and try Software H.264 in a new session. Some dual-display recordings require cursor inclusion. Microphone and simultaneous-source qualification remain open.
- Windows OCR needs installed language support and can require package identity. Clipboard managers and cloud behavior are controlled outside Kirizen.
- The 50 ms activation objective and 16.7 ms stretch objective remain open. Linux testing uses an isolated virtual display.
