# Distribution and migration

**v0.1.0 early access is held locally.** Keep all candidate artifacts private until [release gates](research/PHASE_13_RELEASE_REPORT.md) pass. Windows binaries have no Authenticode signature. Do not ignore SmartScreen or OS policy. Neither separately retained hashes nor a test key establish the publisher's identity.

## Source and build privacy

Use only the existing [sanitized history](research/PHASE_13_1_HISTORY.md). Historical archives, even those labeled for review, can expose old Git IDs or machine paths. Never publish them. Keep each candidate and its original pin set together. Use a fresh output directory for each build.

The Windows candidate driver and Linux build script remap Rust project, profile and dependency roots. Python 3 is required for the [pre-package check](../packaging/binary_privacy.py) on both systems. It rejects recognized profile and Cargo source paths in uncompressed images. Also inspect the actual payloads. Scanning the outer installer or compressed image alone cannot verify embedded files. No claim of reproducible bytes or publisher identity follows.

## Windows 11 x64

Use the [portable ZIP or the bilingual Inno Setup EXE](../README.md#choose-a-package). Keep the x64 Visual C++ runtime, desktop graphics and compatible drivers available. Media Foundation is needed to start the recorder, even for GIF. Audio MP4 uses an available AAC encoder. Windows OCR depends on local language packs and has an unresolved [package identity constraint](adr/0007-offline-tools.md).

### Portable

Extract to a fresh trusted local writable directory. Keep the four executable files and empty `kirizen.portable` marker together. Open `kirizen-settings.exe` to configure the copy. Never extract an update over running programs. Keep the original folder for rollback. Copy only trusted user preferences and data into a fresh verified directory when intentionally migrating. A changed path can invalidate sign-in registration.

### Installed

1. Close captures, Settings, editor windows and recordings. Finish saving first. Stop the listener with Ctrl+Alt+F9. The setup and uninstaller check for active Kirizen executables through WMI and refuse to proceed on conflicts or inspection failure. They never kill a session.
2. Run `kirizen-0.1.0-windows-x64-setup.exe`. The English and Russian installer defaults to per-user installation under `%LOCALAPPDATA%\Programs\Kirizen`. An empty private local directory can also be chosen. All-users installation requires elevation and uses the fixed Program Files directory. Avoid shared, redirected or untrusted folders. Path checks cannot protect against a hostile writer in an installation directory.
3. Start Menu capture, Settings and recorder shortcuts are included. Desktop and first per-user sign-in tasks are optional. Use Settings for individual sign-in after machine-wide installation. Launch Settings optionally at the end of interactive setup. No shortcut takeover or background capture is automatic.
4. For repair or upgrade use the same scope, AppId and path and a trusted installer of the same or newer eligible version. No migration from private 0.1.1 or 0.1.2 by version ordering. Do not mix the historical MSI family with this installation or automatically uninstall an existing private copy. Choose an independent portable directory for evaluation. Private Windows MSI [evidence](research/FINAL_HARDENING_REPORT.md) and [recipes](../packaging/LIFECYCLE.md) remain historical.
5. Remove through Windows Installed apps. Per-user uninstall checks for an exact matching sign-in command. Disable sign-in in Settings for each account before machine removal. A changed shortcut or registry value can remain deliberately. Keep screenshots, recordings, history and preferences by default. Per-user interactive removal can also request deletion of recognized v1 settings.ini and recorder.ini in the local profile. Keep them if another build uses the same profile. No history or user-folder recursive deletion. Kirizen never changed the OS shortcuts.

Installation, repair, upgrade and removal remain execution-unverified. See [guest automation](../packaging/test_setup.ps1). An installer compile is insufficient to qualify lifecycle, rollback or unattended upgrades.

## Experimental Linux

[Usage](../linux/USAGE.md) and [dependencies](../linux/DEPENDENCIES.md) apply to the native tar.xz and AppImage. Test only in a trusted directory. Never run either with elevated privileges. Both require host libraries and runtime services. WSL and Xvfb results do not qualify native desktops.

## Trust

For the remapped builds use the [new Windows manifest](research/phase_13_1/manifest.json), [Linux hashes](research/phase_13_1/SHA256SUMS) and [combined checksums](research/phase_13_1/SHA256SUMS-all.txt). The [original instructions](research/phase_13/REPRODUCE.md) refer to older binaries. Never interchange their pins. Update checks use the public GitHub release list, filtered to the early-access channel. No production installer or downloader is enabled. Keep the app offline by leaving Manual selected and avoiding Check for updates. No account is needed. See [ADR 0012](adr/0012-early-access.md) and [the license review](research/phase_13/LICENSE_REVIEW.md).
