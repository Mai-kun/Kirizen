# 0005 · Local preferences and optional Windows integration

- Status — Proposed for owner review after implementation
- Date — 2026-12-17

## Context and decision drivers

Preserve [0003](0003-visible-sdr.md) and [0004](0004-image-outputs.md). Daily use needs configurable actions and temporary shortcuts without loading a settings window, encoding stack or audio engine at idle. Changes must survive a restart and must never implicitly opt into persistent Windows integration.

## Alternatives and decision

Keep one Rust package. A third, short-lived native settings executable isolates UI and sign-in dependencies. Embedding the window in the resident process would couple control and rendering resources to hotkey delivery. A database or general IPC framework adds little to a small single-user preference set.

- [Configuration](../../src/config.rs) uses at most 32 KiB of UTF-8, strict versioned key/value lines and typed defaults. Missing means defaults. A version 0 appearance fixture migrates in memory. Apply writes version 1. Reject unknown versions. With explicit permission, preserve a damaged file under a unique sibling name and restart with defaults. Serialize cooperating writers with an exclusive lock handle. Check the original values under lock before replacing via a flushed same-directory staging file. No power-loss guarantee.
- [Settings](../../src/bin/kirizen-settings.rs) edits one snapshot. A per-session guard avoids duplicate windows. [Catalog entries](../../src/locale.rs) contain complete English and Russian messages. System language falls back to English. System theme consults the current Windows app preference with a light fallback. The settings window responds to change messages. High contrast takes precedence and system motion preferences can suppress the short navigation animation. Workers resolve appearance once per capture.
- Applying settings can start or stop one listener immediately. Its current process state takes precedence over a stale saved preference. Starting the worker directly always means a single capture. Only a separate confirmation enables or removes a [per-user sign-in command](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys). Registration does not guarantee Windows will execute it.
- A hidden top-level window receives two bounded, pointer-free commands, reload and quit. On reload, register a replacement under a different ID before releasing the old one. Restore previous preferences on failure where still current. Registration, file replacement and startup changes are separate operations. Report rollback failure. The [tray](../../src/tray.rs) resolves Shell functions only on opt-in and listens for [TaskbarCreated](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar#taskbar-creation-notification).
- Use [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) with repeat suppression. Windows-key shortcuts are reserved. Foreground-specific Print Screen behavior cannot promise global replacement. [0012](0012-early-access.md) amends the baseline to allow a separate experimental Print Screen registration. Win+Shift+S stays reserved. Leave the Snipping Tool and shell settings untouched.

## Evidence, consequences and limits

See [verification](../research/PHASE_3_2_REPORT.md), [trust boundaries](../SECURITY.md#preferences-and-windows-integration) and [controls](../../README.md#settings-and-shortcuts). Native controls give OS keyboard handling with little dependency cost. Some styling belongs to Windows. Measure tray-enabled and minimal idle separately, including retained system modules. Local preferences may contain a private directory. No image data or online configuration in settings. [0007](0007-offline-tools.md) adds explicit consent for separately stored local images and narrows Shell library lifetime. No implication of Linux tray, clipboard or shortcut equivalence.

## Revisit conditions

Revisit if settings growth strains strict parsing, updates need cross-session transactions, desktop accessibility or appearance falls short, optional Shell overhead becomes excessive or a Linux port needs XDG storage and desktop-specific integration. Re-evaluate the undocumented system color preference on new Windows builds. Keep localization and action vocabulary reusable independently of HWNDs.
