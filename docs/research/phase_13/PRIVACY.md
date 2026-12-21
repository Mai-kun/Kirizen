# Phase 13 · Setup, shortcuts and clipboard privacy

**Static review of the 0.1.0 candidate, execution-unverified.** This review covers [RUN-01, FLOW-01, PRIV-01, NET-01 and EX-01](../../REQUIREMENTS.md). It distinguishes application choices from desktop behavior. No personal clipboard, account, recording device or persistent integration was used for this review.

## What setup authorizes

The [Windows wizard](../../../src/wizard.rs) and [Linux setup](../../../linux/settings.c) run in Settings. Opening Capture directly still works. A fresh profile uses on-demand capture, Copy on Enter, no screenshot history and manual update checks. **Copy replaces the current clipboard.** Copy and save copies first. Canceling the save cannot undo the copy. Choose Edit for review or Save to a private, unsynced folder to avoid the clipboard.

- Back edits a draft. Closing before Finish discards it. First-run Skip records that setup was dismissed and retains existing preferences. Older supported profiles bypass the prompt. An existing screenshot history preference grants neither Windows clipboard permission.
- Windows replay starts from saved preferences after offering to discard unsaved changes. Linux replay includes pending Settings edits in Finish. Review the action, storage, shortcut, listener, sign-in and update choices before committing. Starting a listener now and starting at sign-in are separate decisions. Login changes require confirmation. Linux saves preferences before attempting login changes or launching a listener, so these steps can fail independently. AppImage login integration is unavailable.
- Kirizen history can retain the original selection before editing, redaction or a canceled save. Disabling storage leaves previous entries. Manage them separately. A portal file, external clipboard manager, backup or synced folder can retain another copy. Setup does not grant microphone access for a recording.

## Windows image copies

The [publisher](../../../src/clipboard.rs) implements Microsoft's [Clipboard Formats](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats#cloud-clipboard-and-clipboard-history-formats). The two [Privacy controls](../../../src/bin/kirizen-settings.rs) request per-item treatment. They do not change Windows settings. The last two columns are serialized little-endian DWORDs. The exclusion marker works by presence.

| Image preference | `ExcludeClipboardContentFromMonitorProcessing` | `CanIncludeInClipboardHistory` | `CanUploadToCloudClipboard` |
| --- | --- | --- | --- |
| Both off, the default | Present | Absent | Absent |
| Local Windows history only | Absent | 1 | 0 |
| Device sync only | Absent | 0 | 1 |
| Both on | Absent | 1 | 1 |

Turning on Windows history alone still requests no upload. Enabling sync can allow Windows to send content off-device. [OCR](../../../src/ocr.rs) and [color](../../../src/color.rs) copy commands always use the first row with `CF_UNICODETEXT`. This policy covers Kirizen's publishers. Do not assume that native text fields, remote sessions or other clipboard readers honor it.

The [capture and editor path](../../../src/session.rs) offers a 24-bit `CF_DIB` and asks before flattening transparency onto white. Use PNG for transparency. Registration precedes clearing the clipboard. Every required marker must transfer before the payload. A later failure can leave an empty or marker-only clipboard. A cleanup error after transfer leaves availability uncertain. Never retry automatically, restore old data or clear a subsequent owner's copy.

**Ordinary paste, Win+V history and cross-device delivery require separate evidence.** Microsoft lists text, HTML and bitmap history support, a 4 MB per-item limit and 25 entries with protection for pinned items in [Using the clipboard](https://support.microsoft.com/en-us/windows/apps/using-the-clipboard). A 1920 × 1080 opaque DIB here occupies 6,220,840 bytes including its header. A successful paste can therefore coexist with a missing history entry. Microsoft describes text sync controls. A positive image sync flag alone cannot establish bitmap delivery. Account, policy, OS settings and receiving devices matter.

## Linux clipboard

The [GTK provider](../../../linux/actions.c) keeps a detached image or text payload and shows a dismissible owner window. It explicitly requests persistence for [all offered targets](https://docs.gtk.org/gtk3/method.Clipboard.set_can_store.html) through [GTK storage](https://docs.gtk.org/gtk3/method.Clipboard.store.html). A manager can keep or sync data even with Kirizen history off. Paste while the window is open. Closing it guarantees neither deletion nor continued availability. There is no equivalent Windows marker control or hidden Kirizen keeper. Prefer a local file for sensitive material.

## Shortcuts and recovery

- The [Windows listener](../../../src/bin/kirizen-listener.rs) uses [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) with repeat suppression. Ctrl+Alt+F8 captures and Ctrl+Alt+F9 quits by default. A replacement must register before the old chord is released. On conflict choose another chord or launch `kirizen.exe`. No global keyboard hook is needed.
- [Windows reserves logo-key combinations and F12](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey#remarks). A possible foreground Print Screen override gives no reliable background assignment. The [validator](../../../src/config.rs) excludes these keys from the ordinary chord. The [shortcut amendment](../../WINDOWS_SHORTCUTS.md) allows a separate experimental Print Screen request, off by default. Win+Shift+S remains reserved. No hook or shell changes. **Restore Windows shortcuts** stages Ctrl+Alt+F8 and disables Kirizen's listener on Apply or Finish. It leaves Windows associations and sign-in unchanged. Disable sign-in separately to prevent a later restart.
- The [Linux listener](../../../linux/listener.c) uses X11 grabs or a [Wayland portal session](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html). Ctrl+Shift+F8 and Ctrl+Shift+F9 are requested for capture and quit. The desktop can deny or change bindings. Restart the listener after edits. Direct launch or a desktop-configured launcher avoids a resident Kirizen binding. Use Settings or `kirizen --quit` if quit is unavailable.

## Telemetry and update consent

No analytics, crash upload or telemetry path was identified in the reviewed application code. [Release discovery](../../../src/updates.rs) is the sole application network feature. Manual checks require a user action. Both automatic preferences check on reopening Settings. System curl requests a fixed GitHub Releases list over HTTPS. Package selection happens locally. The request supplies no capture, OCR text, device ID or usage report. GitHub and network intermediaries can observe connection metadata such as IP address and timing. System proxy settings, OS services and external clipboard sync are separate trust boundaries. This candidate cannot authenticate a publisher or install an update.

## Integration findings and evidence limits

Two Windows issues were referred to integration. Recheck both before qualification.

1. An open editor could reuse the original clipboard permissions after revocation. Require both the request-time and current saved permission for each flag. Fall back to exclusion if the current settings cannot be read. Exercise both revocation and newly enabled permissions during editing.
2. The reviewed Windows commit path lacked Linux's separate confirmation on entering unattended update mode. Exercise refusal from Apply and Finish. Verify no consent persists after refusal and no installation can occur.

| Evidence | Scope and remaining work |
| --- | --- |
| [Earlier Paint observation](../../adr/0004-image-outputs.md) and [Phase 12 Windows logs](../phase_12/EVIDENCE.md) | One earlier paste after exit and no observed history entry. Private station checks were blocked. No inference about this build's four policies or device delivery. |
| [Setup fixture](../../../tests/setup13.py) and [publisher tests](../../../src/clipboard.rs) | Inspect persisted values, independent flags, migration, error handling and prepared bytes separately from real transfer. In an isolated synthetic window station only, use [policy readback](../../../tests/outputs.rs) and an independent post-exit reader. Record any unavailable station as blocked. Never substitute a personal clipboard. |
| [Earlier Xvfb evidence](../phase_12/MATRIX.md) and [Linux fixture](../../../linux/smoke.py) | A live GTK reader and X11 shortcut trials cover a virtual display. Native Wayland and X11 qualification remains deferred. Cover granted, denied and revoked shortcuts, live and post-exit paste, and manager presence separately. |
| Network and desktop observations | In disposable profiles observe attempted DNS and outbound connections including child processes under blocked networking. Separate disabled, manual and automatic checks. Distinguish OS traffic. Exercise conflicts, quit and binding release without changing personal integration. Static review cannot establish these outcomes. |

## Integration follow-up

The session now intersects the saved permissions with the original snapshot immediately before publishing an image. Failure to load current preferences requests strict exclusion. The common Windows commit path asks before switching to unattended policy. See [final results](MATRIX.md).
