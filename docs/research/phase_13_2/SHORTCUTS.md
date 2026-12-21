# Shortcut, onboarding and clipboard release review

Execution-unverified specialist review. Observations below cite earlier fixtures. No new desktop input, registry edits or clipboard access were performed for this review.

## What can ship

Keep the [listener](../../../src/bin/kirizen-listener.rs) on event-driven `RegisterHotKey` with repeat suppression. Default capture is Ctrl+Alt+F8. Ctrl+Alt+F9 quits. Plain Print Screen is a separate experimental opt-in. Leave Win+Shift+S with Windows. The absence of that optional replacement does not block publication.

On Windows build 26300 the [temporary registrations](../phase_13/registrations.json) succeeded for the default and Print Screen. Win+Shift+S, Win+S, Win+Shift+R and Win+E returned 1409. The [listener fixture](../phase_13/hotkey.jsonl) checked conflict refusal, rebinding, overlay responses, cancellation and release using posted hotkey messages. A competing Print Screen registration failed with last error zero. These observations establish neither physical key delivery nor exclusion of simultaneous Windows capture.

The [wizard](../../../src/wizard.rs) and [Settings](../../../src/bin/kirizen-settings.rs) share the shortcut controls and confirmation path. The summary describes saved preferences. A running listener is required. Restore stages the default chord, disables Print Screen and stops the listener on successful Apply or Finish. Sign-in remains independent. Users must reverse any change they made under Windows Accessibility → Keyboard themselves. Windows can still copy a full screen outside Kirizen's privacy controls.

## Why advanced replacement stays unavailable

The [mechanism review](../../WINDOWS_SHORTCUTS.md) links Windows documentation and implementation comparisons. Shell shortcuts can launch capture on demand with other combinations. Neither shortcut flags nor the snipping URI provide a documented Windows-key reassignment.

- **Explorer.** The observed profile had no `DisabledHotkeys` value. Reports of editing that shared string disagree across environments. The reported S entry specifies no Shift modifier. Search and other S combinations may also change. No evidence shows that suppressing the Windows action frees the registration. Do not write the value or restart Explorer.
- **Low-level hook.** A hook receives unrelated input even if it immediately forwards it. [Windows can silently remove a slow callback](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc). There is no demonstrated recovery or reliable suppression across hook ordering, desktop and privilege boundaries. No hook runs and no overhead comparison is available.

Before reconsidering either route, use a disposable profile with synthetic input and a private desktop and clipboard. Check left and right modifiers, repeats, release order, injected input, Win+S and other S chords, duplicate overlays, exit and subsequent Windows behavior. For Explorer compare registration before and after shell restart and sign-in across builds. Test restoring absence, type and unrelated entries with intervening edits. A hook also needs explicit informed consent, loss and cleanup tests, and controlled typing and idle measurements without recording keystrokes.

## Clipboard claims

The wizard separates Kirizen history, Windows clipboard history and device sync. All default off. The [session](../../../src/session.rs) intersects original and current image permissions and excludes both on settings read failure. The [publisher](../../../src/clipboard.rs) uses a blanket exclusion marker only when both are off. Otherwise it sends two independent DWORDs. Local-only requests history 1 and upload 0. Describe copied-text exclusion as a request for Kirizen's own copy commands. Other readers can retain data.

Windows offers opaque DIB. Flattening to white requires consent. Save PNG to preserve alpha. [Earlier Paint paste after exit](../../adr/0004-image-outputs.md), the [4 MB history limit](../phase_13/PRIVACY.md), and device synchronization are separate issues. Large images may paste without appearing in history. The [previous gate](../phase_13/MATRIX.md) left four private-station tests blocked. Independent post-exit readback and actual retention need an isolated clipboard. [Xvfb live transfer](../phase_13_1/xvfb.txt) establishes no persistence after GTK ownership ends. Native compositor, CopyQ and Ditto behavior remain unqualified.
