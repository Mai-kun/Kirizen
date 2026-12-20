# Phase 8.1 · Private Windows package review

**Static review, execution-unverified.** This review covers the 0.1.1 sources and the proposed upgrade from [0.1.0](../phase_8/manifest.json). It provides no evidence of a successful build, installation or recovery. The [distribution decision](../../adr/0009-private-windows-candidate.md) remains proposed. Keep the candidate private and unsigned.

## What goes into the package

The [driver](../../../packaging/candidate.py) reads the version from [Cargo.toml](../../../Cargo.toml). Its full gate saves diagnostic capture and listener builds separately and rebuilds the ordinary release binaries before staging. The standalone packaging path assumes that the existing four executables are the intended build. A digest alone cannot identify enabled features, source revision or build environment.

The ZIP and MSI share Capture, Settings, Listener, Recorder, [LICENSE](../../../LICENSE), [third-party notices](../../../THIRD_PARTY_NOTICES.txt) and [USAGE.md](../../../packaging/USAGE.md). Only the ZIP adds an empty `kirizen.portable`. Keep that marker out of an installed copy. Neither package should carry preferences, device identities, history, recordings or logs. The [release notes](../../../packaging/RELEASE_NOTES.md) are separate from the seven shared files. Changes to the shipped guide require fresh packages and fresh evidence.

The guide needs to distinguish saved playback selection from per-request microphone consent, and quiet packets with a warning from missing packet failures. See the [privacy review](PRIVACY.md). Portable rollback means preserving the earlier private directory, including its own preferences. Changing the marker switches storage locations without migrating data.

## Integrity and trust

| Step | What the source checks | What remains to establish |
| --- | --- | --- |
| Creation | A fresh stage, explicit ZIP members, MSI construction and [inspection](../../../packaging/inspect-msi.ps1) precede exclusive creation of the manifest and checksums. The inspector compares expanded cabinet files to the stage, checks AMD64 headers, repair hashes and selected database tables. | Use only trusted local builds. The inspector expands the cabinet before checking its members. Retain the reviewed manifest independently with exact line endings. |
| Build verification | `verify --reference` requires a separate regular file outside the candidate. It checks identity, unique manifest keys, exact names, local metadata bytes, package hashes, ZIP members and contents, stage and corresponding source bytes. | Rebuilding the executables or editing the guide can invalidate this comparison even when an archived package is intact. |
| Distribution verification | `--distributed` accepts exactly the ZIP, MSI, manifest and checksums. It retains the ZIP content checks and verifies the whole MSI digest. | This mode omits stage and source comparisons. Neither verification mode runs the installer or reopens its database. Both rely on the trusted reference and matching verifier version. |

The [regression cases](../../../packaging/test_integrity.py) use disposable copies, compare file hashes and modification times before and after each probe, and include replacement of an MSI together with both adjacent metadata files. Separate synthetic references let malformed ZIPs reach member checks. A second copy of an untrusted manifest can satisfy path separation. Keep provenance independent, protect the verification tools and recheck the selected bytes before use. The [portable smoke test](../../../tests/portable8.py) exercises extracted programs separately. Its socket snapshots cannot establish blocked-network behavior.

## Installation and recovery

The [MSI source](../../../packaging/installer.ps1) keeps the family and component identifiers stable, derives the product code from the version and generates a new package code. Rebuilt 0.1.1 packages share a product code. Preserve the matching original MSI for repair. The installer targets the current user, creates three Start links and makes the desktop link optional. The two HKCU values belong to the installer. Sign-in remains a separate Settings action. The build-number check cannot establish [Windows compatibility](../phase_8/COMPATIBILITY.md).

**An occupied destination is a risk.** The launch conditions cover user scope, platform and newer products. They do not establish ownership of an existing directory, portable marker or conflicting shortcut. The [guest harness](../../../packaging/lifecycle.ps1) refuses existing state before installation. That guard cannot qualify the installer's behavior on a collision.

In the [disposable standard-user VM procedure](../../../packaging/LIFECYCLE.md), require independently pinned inputs and private logs. A modified guest-only copy injects failure after `InstallExecute` and before `InstallFinalize`. Look for copy, injected failure and rollback evidence. Check absence after interrupted first install and restoration of the prior registration, file hashes, links, desktop choice and working Settings after interrupted upgrade. Keep the modified MSI out of the candidate. Require the complete event sequence and exit zero.

Review successful upgrade, downgrade rejection, missing-file repair, busy repair and removal separately. A generic 1603 or a mention of an installer action cannot establish that Settings blocked repair. Require a specific in-use diagnostic and intact state. Preserve timeout and reboot outcomes as unresolved. Compare synthetic user files after removal. Their survival establishes retention only. Power loss, failed rollback, real cancellation, sign-in integration, read-only portable media and clean-machine prerequisites still require separate evidence.

## License scope

The [lockfile](../../../Cargo.lock) version change concerns Kirizen. The inventory compares external package names and versions, including build and test dependencies, with the notices and checks a copyright string. This does not validate license text, identify every linked component or refresh advisories. Preserve the IJG acknowledgment and the additional Unicode notice. Review the final artifacts, toolchain runtime and source provenance separately. Windows codecs, OCR models, drivers and the Visual C++ runtime remain host dependencies. [ADR 0008](../../adr/0008-recorder.md#release-and-portability) leaves AVC/AAC rights review open. No publisher authentication, update authorization or redistribution clearance follows from these checks.
