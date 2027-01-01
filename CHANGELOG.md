# Changelog

## 0.2.3 · Stable

[Listener recovery](docs/research/release_0_2_3/RELEASE.md). Restore background shortcuts directly from General Settings on Windows. Apply now respects explicit requests to restart background mode.

## 0.2.2 · Stable Release and Maintenance

[First stable release](docs/research/release_0_2_2/RELEASE.md). Retains the 0.2.1 capture architecture and recording workflows. Portable users on 0.1.7 and 0.2.0 can upgrade through the 0.2.1 bridge. Installed Windows editions use manual Setup.

## 0.2.1 · Early access

[Recording, Settings and updates](docs/research/release_0_2_1/RELEASE.md) improves cursor pacing, adds resizable Settings with separate shortcut and activation feedback, and introduces Windows Stable and Early access channels with signed update delivery.

## 0.2.0 · Early access

[Unified capture and recording](docs/research/release_0_2_0/RELEASE.md) adds immediate copying, independent saving, native notifications, file paste for MP4 and GIF, compact controls and recoverable manual upgrades. Both Linux downloads remain experimental.

## 0.1.7 · Windows early access

[Kirizen Home](docs/research/release_0_1_7/RELEASE.md) brings capture, recording, editing, history, settings, updates and listener controls to a single Start entry. Use normal Setup to migrate installed copies. Portable updates remain available in Settings. Experimental Linux stays on v0.1.6.

## 0.1.6 · Early access

See the [bilingual release notes and migration steps](docs/research/release_0_1_6/RELEASE.md). This release adds full experimental Linux recording, revised Windows capture and editing, separate clipboard permissions and recoverable updates.

## v0.1.1 · Distribution and updates

- Windows 11 x64 users can choose the recommended per-user Inno Setup installer or the portable ZIP. Windows programs remain unsigned by Authenticode.
- Experimental Linux x86-64 downloads offer AppImage and tar.xz. Both include screenshot and editing tools. Recording remains a full source build option on Linux.
- [Release notes and downloads](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.1) are together. Additional notices, the public key and dependency inventory are in `release-metadata.zip`. Checksums, the update manifest and its Ed25519 signature remain separate.
- **Upgrade from public v0.1.0 manually.** Its updater skips version 0.1.1 because that number was historically private. See the [migration instructions](README.md#get-started) before switching. Keep private 0.1.1 and 0.1.2 installations separate. Windows Portable and the Linux native archive retain manual checks, automatic checks with confirmation and optional unattended updates. Installer and AppImage users install upgrades manually.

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
