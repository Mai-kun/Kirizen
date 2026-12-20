# Private Windows installer lifecycle

[lifecycle.ps1](lifecycle.ps1) is a destructive guest-only test for the unsigned 0.1.1 → 0.1.2 upgrade. The lead runs it on prebuilt inputs. **No native result is implied by this procedure.** Keep [package inspection](inspect-msi.ps1), lifecycle evidence and publisher trust separate in the qualification matrix.

## Prepare a disposable snapshot

1. Use a fresh, isolated English Windows 11 x64 client VM on each build under qualification. Name it `KZ-MSI-QA`. The hardware model must report `Virtual Machine`, `VMware Virtual Platform` or `VirtualBox` with a hypervisor present. Keep the system on C with default local folders. Include the [host runtime prerequisites](../docs/DISTRIBUTION.md). Finish updates and pending reboots first. Leave Windows Installer rollback enabled.
2. Disconnect networking and remove IP-enabled adapters. Disable shared folders, clipboard, host-drive mapping and profile sync. Use an interactive desktop with no personal data, other users or competing installers. Do not mount writable host volumes. VM detection alone cannot prove isolation, snapshot status or clean provenance.
3. Use a local standard account named **KZ QA Я** (last character U+042F). Its profile must be `C:\Users\KZ QA Я`. This exercises spaces and Unicode in both the MSI source and install destination. A filtered administrator token is rejected. Leave the Start menu and desktop unredirected. Require a clean profile with no Kirizen data, registrations, links or processes. Never rename an existing machine or reuse a personal account for this test.
4. On the trusted build side retain the original [0.1.1 evidence](../docs/research/phase_8/manifest.json) and matching package. Preserve the exact manifest bytes for each build. Obtain each SHA-256 manifest digest independently from that retained evidence, before transporting the packages. Record any rebuilt baseline separately. Follow the [distribution checks](../docs/DISTRIBUTION.md) for both builds, including comparison of expanded MSI payloads with the corresponding trusted stage. Do not derive either pin from the guest package directory or adjacent checksum file. The harness authenticates inputs only to these pins and cannot establish publisher identity.
5. Transfer the reviewed script and the following inputs through trusted offline media to the guest profile. Remove the media and take the snapshot before launching. Each manifest must be the one produced for its MSI.

```text
%USERPROFILE%\lifecycle.ps1
%USERPROFILE%\Packages\0.1.1\manifest.json
%USERPROFILE%\Packages\0.1.1\kirizen-0.1.1-windows-x64.msi
%USERPROFILE%\Packages\0.1.2\manifest.json
%USERPROFILE%\Packages\0.1.2\kirizen-0.1.2-windows-x64.msi
```

## Run in the guest

In the interactive account use 64-bit Windows PowerShell 5.1. Replace both placeholders with the independently retained 64-digit hexadecimal digests. Never run this on a development workstation. There is no host mode.

```powershell
powershell.exe -NoProfile -NonInteractive -File "$env:USERPROFILE\lifecycle.ps1" `
    -DisposableVm -BaselineManifestSha256 '<trusted 0.1.1 manifest SHA-256>' `
    -CandidateManifestSha256 '<trusted 0.1.2 manifest SHA-256>'
```

The script stops on unexpected state. It writes private MSI logs and an event stream under `%USERPROFILE%\Lifecycle results`. Require both exit zero and a final `complete` event. A recorded installer exit alone cannot establish the result. Inspect the event sequence, the corresponding log for each expected rejection and the first missing assertion on failure. Keep raw logs private. They may contain paths, environment values and identifiers. Retain sanitized evidence with build revision, VM details, prerequisites, pins, outcomes and skips. Never distribute the modified test MSI. Discard or restore the guest after preserving evidence. If a timeout occurs, the transaction may still be running. Do not start another installer, terminate services or retry in that guest.

## What the checks establish

| Exercise | Required observations |
| --- | --- |
| Input and profile guards | Each pinned manifest identifies its private x64 build. Verify the MSI digest before each transaction. Reject pre-existing Kirizen startup commands, including references to absent listeners. |
| Interrupted first install and upgrade | A private copy gets a new package code, an `InstallExecute` action at 6500 and a type 19 error at 6550, before `InstallFinalize`. Require 1603 with file-copy, injected-error and rollback log evidence. First install leaves no product. Failed upgrade restores the original version, all bytes, desktop selection and launchable Settings. |
| Clean install, upgrade and removal | Check MSI family and product registration, version, HKCU markers, exactly seven SHA-256 payload matches and all three Start links including targets, arguments and working directories. Require desktop off by default, explicit opt-in on both versions and migration through upgrade. Uninstall must remove the product, payload directory, installer markers and links. |
| Settings and relocation | Open Settings from the menu link. Require the expected executable, responsive English window and clean exit. Copy the verified payload to a fresh portable directory with a marker and Russian preferences, move it and require the Russian window and unchanged settings across relocation. No capture, recording, clipboard publication or startup toggle is invoked. |
| User data | Compare synthetic settings, history lock token and one-pixel PNG hashes through subsequent transactions including uninstall. History stays disabled. This checks file retention only. |
| Downgrade and repair | Require the authored newer-version rejection and intact candidate. Move the verified Recorder executable and shortcut aside, force repair from the trusted candidate with `/faums` and recheck all files and links. |
| Busy repair | Keep Settings open through a forced repair. Require success or an in-use rejection with log evidence, a surviving responsive window, clean close and the full installed state. A requested reboot, including 3010, stops qualification for separate diagnosis. |

This covers controlled transaction failure. Abrupt power loss, interrupted recovery itself, a real user cancellation, pending reboot recovery, other running applications and interactive Installed apps removal remain separate tests. The startup checks inspect the current user's Run key without modifying it. The stale-path probe feeds a synthetic command to the harness guard only. It cannot qualify Windows sign-in, application handling of an existing conflicting entry or actual startup consent. The portable copy exercises relocation independently of ZIP extraction. This procedure assumes a trusted, quiescent guest and does not defend against a hostile concurrent local writer.
