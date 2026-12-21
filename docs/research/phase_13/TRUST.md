# Phase 13 · Update trust review

**All four installation routes are blocked in v0.1.0.** Settings can discover an early-access release. It cannot authenticate the publisher, fetch an asset, run Setup or replace local files. The offline signing and replacement exercises are separate engineering tools. They confer no authority to publish. The [license review](LICENSE_REVIEW.md) covers separate redistribution gates.

This is a static review, execution-unverified by the reviewer. Treat the cases below as verification targets. A passing fixture cannot certify a live repository, a publisher or a native upgrade.

## What each policy permits

| Saved value | Settings in this build | Synthetic upgrade model |
| --- | --- | --- |
| 0 · Manual, the default | Only **Check for updates** starts discovery. Leave it unused to stay offline. | Reject an automatic attempt. Require confirmation of the exact offered version. |
| 1 · Automatic checks | Check on reopening Settings. Manual checks remain available. | Report availability until the exact version is confirmed. |
| 2 · Unattended preference | Same discovery as 1. Saving this choice enables no installer. | Require a separate opt-in flag. Refuse unattended machine-wide installation. |

[Windows Settings](../../../src/bin/kirizen-settings.rs) and [Linux Settings](../../../linux/settings.c) read the saved policy when opening an existing profile. Completing first setup does not itself start an automatic check. Older profiles without this field default to manual. Keep the profile and portable folder private. A local writer could enable future checks. The stored number alone cannot establish consent for a privileged action.

Phase 13 permits future unattended installation after explicit opt-in on a qualified route. That exception supersedes the earlier requirement to confirm every version for policy 2 only. It grants no permission to bypass authentication, change installation scope or silently elevate privileges. Policies 0 and 1 retain confirmation for each version.

## Discovery and privacy

The [shared client](../../../src/updates.rs) starts the system directory's `curl.exe` on Windows or `/usr/bin/curl` on Linux. It requests one fixed HTTPS resource, `api.github.com/repos/Mai-kun/Kirizen/releases?per_page=100`. The command disables curl's default configuration file and supplies no request body, user token, device ID, locale, installed version, private path or capture data. No returned URL is opened. GitHub and network intermediaries can observe connection information such as IP address and timing. The host client, environment, proxy and certificate configuration remain trust dependencies.

The client requests a four-second connection timeout and ten-second transfer timeout. It caps the response at 2 MiB and rejects a full page of 100 entries because later pages could change the result. Unavailable curl, transport failure or invalid JSON can prevent discovery. No failure activates another network service or installation path. The Windows worker and [GTK task](../../../linux/common.c) keep network work off the UI thread.

The candidate selects the greatest newer SemVer from non-draft GitHub prereleases with a `v` tag, no build metadata and exactly one matching uploaded asset. Historical private versions 0.1.1 and 0.1.2 are excluded. The portable marker and Linux `APPIMAGE` environment variable help select a filename. Neither proves package ownership, installation scope or architecture. A result without a match only describes this filtered response. An attacker controlling release metadata could omit a version or invent one.

Notes are untrusted plain text. The client limits the excerpt to 140 characters and removes controls and selected directional formatting characters. Ignore instructions, links and publisher claims in the excerpt. The publisher warning comes from Kirizen.

## Offline rehearsal

[rehearse_update.py](../../../packaging/rehearse_update.py) uses a disposable Ed25519 key in temporary storage and verifies the exact catalog bytes before decoding the signed JSON. It binds the test schema, `TEST ONLY` identity, numeric version, issue time, expiry within 24 hours and four exact platform, architecture, format and filename combinations. Each artifact must match its signed length and SHA-256. Generation verifies the baseline against the key just created. The exported `test-public.pem` beside the catalog can be replaced along with it. Never use that file as a release trust root.

[test_update.py](../../../packaging/test_update.py) models an upgrade from 0.1.0 to 0.2.0 with synthetic files in private temporary directories. It supplies the current version to reject a replay or downgrade. It checks refusal, busy state, malformed or expired metadata, wrong key, changed payload, staged substitution and an exception after replacement. No fixture starts a package.

| Route | Scope of source review | Still needed before enabling installation |
| --- | --- | --- |
| Windows portable ZIP | Allowlisted flat files, x64 PE header checks and an empty marker. The model preserves the existing marker, preferences, history and unrelated files. | Confirm directory identity and write access, exclude running workers and prove recovery across all managed files. |
| Windows Inno Setup | Whole-file digest and x64 PE header. The model records an intent for the matching scope. | Verify the expected publisher and installed identity, exercise consent, elevation, interruption, repair and rollback in an isolated guest. |
| Experimental Linux native archive | Bounded XZ decoding, fixed tar members and modes, ELF header checks. | Verify ownership, dependencies and final modes. Exclude system-managed files and test replacement on the intended filesystem. |
| Experimental Linux AppImage | Whole-file digest, x86-64 ELF and type 2 markers. | Authenticate the runtime and contents before execution. Verify the original image path, active mounts and safe replacement and recovery. |

The model assumes exclusive directory ownership, a supplied clock and a simulated busy flag. It compares staged and installed bytes and restores backups on caught replacement exceptions. It cannot establish resistance to concurrent path changes, abrupt termination, power loss or failed restoration.

## Findings sent to integration

Corrections and verification were pending at the initial review. Reconcile these observations with the integrated tree before qualification.

* **Consent.** Windows saved policy 2 without the additional confirmation shown on Linux. Confirm explicit opt-in in Settings and setup, with refusal leaving the saved policy unchanged.
* **Worker lifetime.** A nested Windows modal loop could consume the completion message before the main loop handled it, leaving the check marked busy. Linux Settings could exit while the GTK task still owned a curl process. Ensure completion survives modal interaction and reap the child before process exit.
* **Response bounds.** curl's failure option alone could permit a redirect body or partial HTTP response to reach the parser. Require status 200. Bound the version tag before formatting the notice so a long prerelease cannot crowd out the warning or exceed the GTK output buffer.
* **Historical builds.** The offline verifier could treat the old private version numbers as upgrades. Apply the same exclusions as discovery and exercise them with signed fixtures.

## Remaining verification

* With a disposable profile and isolated network observation, verify zero update requests in manual mode without a click and during capture, recording and listener use. Exercise opt-in, reopening, reverting to manual, offline failure, repeated clicks, modal dialogs and closing Settings during a check. Observe child exit and retry behavior on both platforms.
* Use controlled responses for redirects, partial transfers, oversized tags and notes, wrong channel or package, duplicate assets, page saturation and stale metadata. Require a clear result or failure and no package fetch or launch.
* Before enabling any route, follow the [update threat model](../../SECURITY.md#optional-updates). Establish publisher identity and an independent trust root, key custody, rotation and revocation, authenticated channel selection, clock and persistent replay defenses. Recheck the staged object at execution, enforce the approved consent and scope, and recover the last verified version without accepting a network downgrade.

## Integration follow-up

The integrated code moved Windows completion to the window procedure, added a GTK task drain, asks on switching to policy 2, requires HTTP 200, caps tags at 96 bytes, removes SSLKEYLOGFILE for curl and rejects historical private numbers in the rehearsal. See [results](MATRIX.md) for the subset exercised.
