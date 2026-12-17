# Independent privacy review · Phase 3.2

## What the owner confirmed

The [owner's Phase 3.1 acceptance](../PHASE_3_2_REPORT.md) closes the [immediate handoff gate](../../adr/0004-image-outputs.md). Enter copied the selection and Paint could paste it after the capture process exited. The image was absent from Windows clipboard history. This observation is consistent with the exclusion request. It establishes neither cloud-sync exclusion nor protection from another clipboard reader. Manual Ctrl+C, independent exact RGB readback and other consumers remain outside this evidence.

## Source review

- The [overlay](../../../src/overlay.rs) requires an existing selection and a fresh confirmation. Ctrl+C and Ctrl+S override the configured Enter action. Focus loss and ordinary cancellation discard the selection. Global hotkeys must leave these two chords available.
- The [worker](../../../src/session.rs) checks topology before cropping the original, releases the full frozen source before output and drops the crop before success feedback. The listener receives no image. A notification needs only the output status.
- The [publisher](../../../src/clipboard.rs) prepares the padded, bottom-up 24-bit DIB before clearing the clipboard. It excludes reserved X and source padding. It offers the exclusion marker first. Each successful transfer independently relinquishes a movable block. Failure after clearing can leave the clipboard empty or marker-only. An error after image transfer warns without retrying. No delayed rendering or persistent clipboard helper is required.
- Copy and save requests run in order. Canceling Save does not undo a copy. A failed transfer does not cancel an independently requested save. A copy-only failure before transfer needs explicit consent for the PNG alternative. The [file publisher](../../../src/export.rs) retains its no-replace rule. Use a private, unsynchronized folder. Windows and other software may retain data independently of Kirizen.
- The [settings file](../../../src/config.rs), interrupted stages and damaged backups can contain a destination path in plain text. Protect portable directories, including their preferences, like the local profile. Exclude them from evidence packages. [Sign-in registration](../../../src/startup.rs) is a separate choice. No setting or message supplies a command line or transports pixels.

## Evidence boundary

This review covers source and previously supplied evidence. No live clipboard, registry or desktop access was used. The lead owns all execution. The overlay action tests exercise Enter, Ctrl+C, Ctrl+S and repeat handling. The session outcome tests distinguish partial success, cancellation and uncertain cleanup. The unpublished-buffer and simulated handoff tests inspect conversion and ownership without replacing a personal clipboard. See the [milestone report](../PHASE_3_2_REPORT.md) for actual execution status.
