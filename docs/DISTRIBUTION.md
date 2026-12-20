# Windows distribution

**Private, unsigned 0.1.2 candidates for Windows 11 x64.** Use only artifacts from a trusted local build. Public release, signing and online updates are outside this phase. The [qualification report](research/FINAL_HARDENING_REPORT.md) records actual results. The [compatibility review](research/phase_8/COMPATIBILITY.md) explains why passing the installer's Windows build check cannot establish a supported minimum.

## Choose a package

Open **Kirizen Settings** first to review capture actions, storage and shortcuts. Launching **Kirizen Capture** immediately freezes all supported displays for selection. Escape cancels. See the [included instructions](../packaging/USAGE.md) and [full controls](../README.md#capture-on-windows-11).

### Portable ZIP

1. Extract **kirizen-0.1.2-windows-x64-portable.zip** into a new private, writable local folder. Keep all four executables and the empty `kirizen.portable` marker together. Open `kirizen-settings.exe` from that folder.
2. With the marker present, [settings](../src/config.rs) use `settings.ini` and recorder preferences use `recorder.ini` beside the executables. Read-only storage can prevent changes and history writes. Removing the marker switches to the profile location on next launch. It does not migrate files.
3. To replace a copy, extract the new package into another empty directory. Keep the old folder intact for recovery. Transfer only your own preferences and optional history if wanted. Review absolute save paths and history consent before capturing. To revert, close the new copy and reopen the intact old one.

### Per-user MSI

First installation needs a fresh trusted %LOCALAPPDATA%\Programs\Kirizen path and free shortcut names. Stop on existing files, including portable markers. The MSI cannot infer ownership from a name. Disable any Kirizen sign-in setting before uninstall. An old startup command can reactivate if that path is later reused. Unversioned binaries and non-advertised links limit automatic repair. Verify installed hashes after repair from the trusted matching MSI.

The [installer](../packaging/installer.ps1) defines the following behavior. Use the guarded [disposable VM lifecycle procedure](../packaging/LIFECYCLE.md) with the preserved 0.1.1 baseline and the new 0.1.2 package. Package inspection alone leaves installation and recovery unverified.

| Action | Intended result |
| --- | --- |
| Open **kirizen-0.1.2-windows-x64.msi** | Install under `%LOCALAPPDATA%\Programs\Kirizen`. Add Kirizen Capture, Kirizen Settings and Kirizen Recorder to Start. Preferences use `%LOCALAPPDATA%\Kirizen\settings.ini`. Keep the portable marker out of this installation. |
| Request a desktop shortcut at first install | From the package folder use `msiexec.exe /i kirizen-0.1.2-windows-x64.msi KIRIZEN_DESKTOP=1` to add Kirizen Capture to the desktop. The default omits this shortcut. |
| Upgrade | Use a higher version in the same installer family. The MSI requests feature migration and schedules removal of the older product inside the installation transaction. It guards against downgrades. Keep the original MSI for repair. Never mix in portable files. |
| Remove | Uninstall Kirizen from Windows **Installed apps**. The MSI owns its payload, shortcuts and installer markers under `HKCU\Software\Kirizen\Installer`. It requests removal of the install directory only when empty. Preferences, history, exports and recordings remain outside its ownership. |

**Before moving, replacing or uninstalling either copy**, disable sign-in startup in that copy's Settings if enabled. Only [Settings](../src/startup.rs) manages this separate opt-in. Exit the listener with Ctrl+Alt+F9, finish recording and wait for finalization, save edits and close every window. Back up wanted data privately. [History](SECURITY.md#offline-output-boundaries) defaults off and stores original selections in `Kirizen-History-v1` beside preferences. Disabling it leaves existing entries intact. Inspect portable folders for such data before removing them.

## What travels together

Both formats carry one matched set. The optional listener handles hotkeys and tray actions. It starts the capture worker for a screenshot. That worker also handles editing, history and OCR. Settings runs separately. The recorder owns audio and video and can outlive the listener. [Sibling launch checks](../src/integration.rs) depend on trusted directory permissions. Anyone able to replace files there could substitute a program.

Provide the x64 Visual C++ runtime on the host. OCR depends on installed Windows languages and has an unresolved [package identity constraint](adr/0007-offline-tools.md). The recorder imports Media Foundation DLLs at startup, so even GIF can be unavailable without them. MP4 needs usable H.264 and, for audio, AAC encoders. Neither package supplies these Windows components, OCR models or vendor drivers.

Retain the [MIT license](../LICENSE), [third-party notices](../THIRD_PARTY_NOTICES.txt) and usage guide in both packages. This software is based in part on the work of the Independent JPEG Group. The notices cover the root lockfile, including build and test dependencies. Review the actual shipped code and assets separately from host components. Before distribution, review [Microsoft's notices](https://www.microsoft.com/licensing/terms/en-US/product/Notices/OVSES), applicable AVC/AAC rights, territories and intended uses as described in [ADR 0008](adr/0008-recorder.md#release-and-portability). Codec availability and the project license provide no legal clearance.

## Integrity and future updates

The [packager](../packaging/candidate.py) records SHA-256 digests for the seven shared files and packages in `manifest.json`. `SHA256SUMS.txt` covers the packages and manifest. Run the read-only verifier against an [independently retained trusted copy](research/phase_12/manifest.json) and stop on mismatch. Follow the [reproduction procedure](research/phase_12/REPRODUCE.md). Creation is a separate operation. Verification never emits a replacement reference. Anyone replacing both files and digests can make them agree. The [MSI inspector](../packaging/inspect-msi.ps1) compares the embedded cabinet against local staging and checks selected tables. Neither check authenticates a publisher.

**No updater is implemented.** Keep update traffic disabled pending authorization and a reviewed [trust policy](SECURITY.md#optional-updates). A future design must meet [NET-01](REQUIREMENTS.md).

1. Offer a separately disableable, default-off check outside capture and listener startup. Send no identifiers, usage data or user content. Leave core workflows usable offline.
2. Pin the initial trust root and expected publisher identity independently of downloads. Authenticate signed, expiring metadata binding version, architecture, package type, publisher, length and digest. Require trusted key rotation. Reject revoked, stale, replayed, downgraded or unverifiable offers.
3. Stage privately. Show the exact version and destination and require explicit confirmation for every installation. Recheck publisher, integrity and file identity immediately before use. Cancellation or failed verification must leave the working copy untouched.
4. Preserve a verified last-known-good local copy and user data through replacement. Recover it on failure without accepting a network downgrade. Test interruption, rollback failure and recovery for each format. If recovery fails, report it and preserve the recovery files without launching an uncertain installation.
