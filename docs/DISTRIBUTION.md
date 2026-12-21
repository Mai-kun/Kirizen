# Distribution and migration

**[v0.1.1 early access](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.1)** offers Windows Setup and Portable plus the experimental Linux still-image archive and AppImage. Windows binaries lack Authenticode. Respect SmartScreen and OS policy.

**0.1.0 users need one manual upgrade.** The immutable 0.1.0 client filters versions 0.1.1 and 0.1.2 as historical private numbers. It will report no newer package for 0.1.1. Follow [migration instructions](research/release_0_1_1/RELEASE.md). The public 0.1.1 build retains the early-access channel and pinned key and still excludes 0.1.2. Setup and AppImage require manual replacement. Portable ZIP and native archive users can choose manual, check and confirm, or explicitly opt into automatic installation for future eligible versions.

## Source and build privacy

Use only the existing [sanitized history](research/PHASE_13_1_HISTORY.md). Historical archives, even those labeled for review, can expose old Git IDs or machine paths. Never publish them. Keep each candidate and its original pin set together. Use a fresh output directory for each build.

The Windows candidate driver and Linux build script remap Rust project, profile and dependency roots. Python 3 is required for the [pre-package check](../packaging/binary_privacy.py) on both systems. It rejects recognized profile and Cargo source paths in uncompressed images. Also inspect the actual payloads. Scanning the outer installer or compressed image alone cannot verify embedded files. No claim of reproducible bytes or publisher identity follows.

## Windows 11 x64

Choose an [installer or ZIP](../README.md). Keep the x64 Visual C++ runtime, desktop graphics and compatible drivers available. Media Foundation is needed to start the recorder, even for GIF. Audio MP4 uses an available AAC encoder. Windows OCR depends on local language packs and has an unresolved [package identity constraint](adr/0007-offline-tools.md).

### Portable

Extract to a fresh trusted local writable directory. Keep the four executable files and empty `kirizen.portable` marker together. Open `kirizen-settings.exe` to configure the copy. Never extract an update over running programs. Keep the original folder for rollback. Copy only trusted user preferences and data into a fresh verified directory when intentionally migrating. A changed path can invalidate sign-in registration.

### Installed · Inno Setup

1. Close captures, Settings, editor windows and recordings. Finish saving first. Stop the listener with Ctrl+Alt+F9. The setup and uninstaller check for active Kirizen executables through WMI and refuse to proceed on conflicts or inspection failure. They never kill a session.
2. Run `kirizen-0.1.1-windows-x64-setup.exe`. The English and Russian installer defaults to per-user installation under `%LOCALAPPDATA%\Programs\Kirizen`. An empty private local directory can also be chosen. All-users installation requires elevation and uses the fixed Program Files directory. Avoid shared, redirected or untrusted folders. Path checks cannot protect against a hostile writer in an installation directory.
3. Start Menu capture, Settings and recorder shortcuts are included. Desktop and first per-user sign-in tasks are optional. Use Settings for individual sign-in after machine-wide installation. Launch Settings optionally at the end of interactive setup. No shortcut takeover or background capture is automatic.
4. For repair or upgrade use the same scope, AppId and path and a trusted installer of the same or newer eligible version. No migration from private 0.1.1 or 0.1.2 by version ordering. Do not mix the historical MSI family with this installation or automatically uninstall an existing private copy. Choose an independent portable directory for evaluation. Private Windows MSI [evidence](research/FINAL_HARDENING_REPORT.md) and [recipes](../packaging/LIFECYCLE.md) remain historical.
5. Remove through Windows Installed apps. Per-user uninstall checks for an exact matching sign-in command. Disable sign-in in Settings for each account before machine removal. A changed shortcut or registry value can remain deliberately. Keep screenshots, recordings, history and preferences by default. Per-user interactive removal can also request deletion of recognized v1 settings.ini and recorder.ini in the local profile. Keep them if another build uses the same profile. No history or user-folder recursive deletion. Kirizen never changed the OS shortcuts.

A temporary unelevated [lifecycle test](../packaging/runner_setup.ps1) covered per-user installation, repair, silent upgrade and removal on Windows 11. All-users installation, fault rollback and automatic in-app installer dispatch remain unqualified. See [guest automation](../packaging/test_setup.ps1). An installer compile is insufficient to qualify lifecycle, rollback or unattended upgrades.

## Experimental Linux

[Usage](../linux/USAGE.md) and [dependencies](../linux/DEPENDENCIES.md) apply to the native tar.xz and AppImage. Test only in a trusted directory. Never run either with elevated privileges. Both require host libraries and runtime services. WSL and Xvfb results do not qualify native desktops.

## Trust

Verify the exact [release manifest](../packaging/manifest132.py) with a separately trusted checkout. Place only the four application files, update.json and update.json.sig in a new directory. Run `python -B packaging/manifest132.py verify DIRECTORY --version 0.1.1 --approve portable inno stills appimage` with OpenSSL 3. For an individual download, authenticate update.json before comparing its listed file size and SHA-256. Use `openssl pkeyutl -verify -pubin -inkey src/release-1.der -keyform DER -rawin -in update.json -sigfile update.json.sig`. Check the [key fingerprint](adr/0013-signed-delivery.md) out of band. Expiry limits automatic use. Historical references are for their original builds only.

Leave Manual selected and avoid checks for entirely offline use. Settings checks on opening only when enabled. Use Check again in progress to inspect bytes and cancel. Finish active work, stop the listener and close Settings for an authorized installation. Keep your original verified package for recovery. See [release gates](research/release_0_1_1/VERIFICATION.md) and [component inventory](research/release_0_1_1/COMPONENTS.md).
