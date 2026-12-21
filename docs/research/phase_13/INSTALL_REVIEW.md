# Phase 13 · Windows installer review

**Static review of v0.1.0, execution-unverified.** Installation, repair, upgrade, removal and recovery need a disposable Windows 11 x64 guest. Keep the candidate private and updater installation disabled under [ADR 0012](../../adr/0012-early-access.md). The [distribution guide](../../DISTRIBUTION.md) covers manual evaluation.

## Packaging and registration

The [packaging driver](../../../packaging/candidate.py) stages four programs, LICENSE, THIRD_PARTY_NOTICES.txt and USAGE.md. Only the ZIP adds an empty `kirizen.portable`. The [Inno recipe](../../../packaging/kirizen.iss) names those seven inputs explicitly. Without the marker, [Settings](../../../src/config.rs) and [Recorder](../../../src/record/prefs.rs) share the current user's local Kirizen profile with other installed copies.

The driver compares staged files and ZIP contents with the source inputs. Distribution verification compares both outer artifacts, manifest and checksums with an independently retained reference and reads the ZIP members. It treats the Setup EXE as one file. Compare installed bytes separately. The [integrity fixtures](../../../packaging/test_integrity.py) exercise substitution and ZIP membership. An independently trusted publisher and the [license review](LICENSE_REVIEW.md) remain separate gates.

| Boundary | Source behavior and limits |
| --- | --- |
| Scope | Setup targets Windows 11 x64 workstations. The default is per-user. The all-users option requires elevation and restricts the destination to the Kirizen folder under 64-bit Program Files. Recheck the effective account when another administrator supplies credentials. Its HKCU cannot describe every user's installations or sign-in choices. |
| Identity | The Inno uninstall key ends in `{CD913B3C-90FD-410E-B9A0-E2AB6366FC7B}_is1`. Setup checks the opposite scope, the current user's historical MSI marker and the [old MSI family](../../../packaging/installer.ps1). Keep private 0.1.1 and 0.1.2 separate. A missing registry entry alone cannot establish that a directory belongs to Kirizen. |
| Destination | A fresh install requires a missing or empty directory. The script checks fixed-drive paths, directory components, reparse points and the portable marker. Repair or upgrade requires the registered path, unins000.exe and unins000.dat, and an installed DisplayVersion no higher than the incoming version. These checks assume trusted directories and registry state. They do not authenticate the existing files. |
| Running programs | Setup and removal query WMI for all four image names. Matches anywhere or query failure block the operation. The script disables automatic closing and restarting. A process could still open after inspection. The Setup mutex cannot exclude application launches. |
| Languages and launch | English and Russian installer resources and paired custom messages cover tasks, conflicts, preferences and cleanup. The Start menu has Capture, Settings and Recorder. The desktop shortcut and interactive Settings launch are unchecked initially. No post-install launch in silent mode. Test actual language selection, keyboard focus, scaling and cancellation in each language. |

## Sign-in and removal

Only a fresh per-user installation offers the optional sign-in task. The recipe requests a quoted absolute path to the sibling listener in the current user's Run value named Kirizen. It asks Inno to create the value only if absent. Repair must respect later changes made through [Settings](../../../src/integration.rs). Registration and actual listener startup at sign-in require separate observations.

Per-user removal compares the registry type, byte count and quoted UTF-16 command including the terminator, following [startup.rs](../../../src/startup.rs). A concurrent writer can change the value between comparison and deletion. Machine removal cannot clean each account's Run value. Disable sign-in in each affected account first. Reinstalling at the same path can make an old registration effective again.

The recipe records shortcut digests under the uninstall key and checks them before replacement or removal. Changed links can remain. The menu directory receives an empty-directory removal attempt. Silent and machine removal retain preferences. Interactive per-user removal defaults to keeping them. No recursive cleanup of user folders, history or recordings appears in the script.

## Findings referred to integration

These observations describe the initial source review. Recheck the integrated installer in a disposable guest.

* **Stale startup command.** The initial check with startup unchecked compared the listener path after removing quotes. A stale command with arguments could escape that comparison. Exercise existing values with arguments, expandable paths, alternate types and a different installation. Require no silent reactivation or replacement.
* **Desktop shortcut ownership.** On task deselection the script initially discarded the stored digest even if deletion failed. Hold a synthetic owned link open against deletion. Require an observable failure and enough ownership information for a safe retry. Preserve a replacement link belonging to someone else.
* **Preference recognition.** The initial removal helper checked size and the first three line prefixes. Even a truncated file could match. These checks are weaker than the application parsers. Test malformed, oversized, future-version and redirected files, plus both answers to the deletion prompt. Keep data by default and report exactly which files explicit consent can remove.

## Guest evidence required

The [guest driver](../../../packaging/test_setup.ps1) requires a fresh standard account in an isolated offline snapshot, a trusted manifest digest obtained separately and synthetic inputs. Never run it on the development host. VM identity checks cannot establish isolation. Keep private logs out of released artifacts. Require exit zero, the final completion event and review of all skipped cases.

| Planned case | Independent observations |
| --- | --- |
| English silent install | Check occupied-folder refusal, registration and uninstall command, all seven installed hashes, shortcut targets and arguments, default tasks, machine scope untouched and Settings responsive through a busy refusal. |
| Repair and removal | Restore a missing recorder and shortcut, select and deselect the desktop link, then check removal and preservation of synthetic preferences, history, export and recording sentinel. The sentinel tests retention only. |
| Custom Unicode path | Verify the separate path with spaces. Startup registration requires the explicit guest-only option. A separately pinned 0.0.9 Inno fixture with changed payload is needed to exercise upgrade and downgrade refusal. Record omitted branches as skipped. |
| Additional guest cases | Cover Russian UI, interactive consent, elevation and cancellation, other-account state, MSI and scope conflicts, WMI failure, busy removal, shortcut edits, sign-in changes before repair, and real sign-in under controlled conditions. Check surviving registrations and file contents after each operation. |

**Rollback remains unqualified.** A refusal before writes cannot demonstrate recovery after replacement. The reviewed script performs custom cleanup during uninstall and provides no independent recovery journal for it. In separate snapshots exercise cancellation, write failure and interruption after changes begin. Compare the full payload, working launch, uninstall registration, shortcut targets, Run value and synthetic user data with the pre-operation record. Report partial state and any required manual recovery. Restoring the VM protects the test environment. It supplies no evidence of product rollback. The [offline update rehearsal](TRUST.md) never runs this installer.

## Integration follow-up

A fresh per-user installation now refuses an existing Kirizen Run value. Failed removal of a recognized desktop link warns and retains its ownership digest. Cleanup checks size and v1 prefixes only. No deletion of a history tree is offered. [Lifecycle qualification](MATRIX.md) remains separate.
