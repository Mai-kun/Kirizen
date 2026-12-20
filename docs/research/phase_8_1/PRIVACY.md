# Phase 8.1 · Recorder privacy and offline review

**Static review, execution-unverified.** This reviews changes since the [Phase 8 audit](../phase_8/SECURITY_REVIEW.md) against [PRIV-01, NET-01 and EX-01](../../REQUIREMENTS.md). It covers the Windows recorder, its launcher and the automated audio boundary. It supplies no runtime traffic trace, device permission test or package qualification.

## What survives a recording attempt

| Choice | Behavior in the [console](../../../src/record/ui.rs) | Privacy consequence |
| --- | --- | --- |
| System audio | Off on a fresh profile. An exact match to the saved render endpoint restores the selection for MP4. | Review it before each start. The endpoint mix can include unrelated calls, notifications and other applications. A changed preference can survive closing the window even after canceling a destination. |
| Microphone | Only the current selection can enter a plan. The preferred ID labels a menu entry. The live choice returns to Off on launch, format change and after a start attempt, including cancellation or failure. | Selecting a device can leave an identifier even without recording. Off alone does not establish that the saved hint was erased. |
| Missing endpoint | Restore clears an unmatched ID, shows a warning and leaves that input off. [WASAPI](../../../src/record/audio.rs) checks direction and active state before activation. | No fallback by list position, friendly name or Windows default. Duplicate friendly names can still make manual selection ambiguous. Use distinct device names and check the intended route before recording. |

[Recorder preferences](../../../src/record/prefs.rs) use a separate, unencrypted, versioned UTF-8 file beside [settings](../../../src/config.rs), normally `%LOCALAPPDATA%\Kirizen\recorder.ini` or beside the portable binaries. It contains menu choices, gains, shortcut choices and endpoint IDs. There is no field for microphone authorization, destination, selected rectangle, media or transcript. Treat interrupted `recorder.tmp-*` stages like the file itself. Keep both out of evidence, packages and shared or synced folders.

Reads are capped at 16 KiB. Invalid preferences produce defaults with writes disabled. A lock and comparison against the original text protect cooperating writers. The store checks the immediate directory and leaf and relies on trusted profile and installation paths. A valid local edit can preselect playback. **If a save fails, an older selection can return on relaunch**, even if the current form showed Off.

## From launch to publication

- The [tray presenter](../../../src/tray_menu.rs) runs a separate instance of the absolute listener executable. Its command line exposes menu coordinates, language and shortcut numbers to process observers. It receives no media, endpoint ID or recording path. The [listener](../../../src/bin/kirizen-listener.rs) tracks the child by handle in a one-process job, disables handle inheritance and accepts only known full exit codes for actions. Cancellation discards a racing selection. A standalone presenter has no dispatch authority. File type and reparse checks still require trusted installation writers. Same-session input can interfere with the UI.
- The [recorder action](../../../src/integration.rs) opens the console. Enumeration reads device metadata. Acquisition follows explicit start, destination selection, countdown and a successful display-exclusion request. Visible content can change. Exclusion offers no secrecy guarantee. GIF carries no audio. The [engine](../../../src/record/engine.rs) drops clients before acknowledging pause and reopens the same selected IDs on resume.
- Quiet or silent packets can yield a saved MP4 with a warning. A requested source with no accepted packets in a nonempty segment or a two-second packet gap blocks publication. Signal indicators cannot establish which content was encoded. Treat failed and incomplete recordings as sensitive too.
- [Publication](../../../src/record/file.rs) keeps the GIF handle open. MP4 retains an identity handle through encoder close and compares volume and file ID on exclusive reopen. A matching identity cannot detect in-place edits. Use private folders with trusted writers. No secure deletion or recovery guarantee applies.

## Automation and remaining evidence

The [loopback fixture](../../../src/record/loop_fixture.rs) requires a [timing test build](../../../src/bin/kirizen-recorder.rs). It excludes default render endpoints, checks active sessions, pins the chosen ID across resume and supplies no microphone. The engine checks amplitude and waveform before queueing each block. Those checks occur after reading PCM. A brief competing sound can escape session snapshots and quiet unrelated samples can satisfy the tolerance. Use only a controlled, isolated synthetic route. Skip if isolation is uncertain. Never sample a personal microphone or ambient audio. Keep identities, raw media and private traces out of shared results.

The reviewed paths contain no application telemetry, automatic crash submission, upload, update request or network fallback. [Media Foundation](../../../src/record/mp4.rs) starts with `MFSTARTUP_NOSOCKET` and writes a local byte stream. Shell navigation, system components, codecs, drivers and folder synchronization remain separate trust boundaries.

**Blocked-network operation and attempted connections require separate evidence.** In a disposable, network-blocked Windows environment, exercise both package layouts through tray launch, cancellation, local save, independent decode and exit. Observe attempted DNS and outbound connections, including denied attempts, for all Kirizen processes including the short-lived presenter. Distinguish OS or broker activity and unresolved attribution. Retain sanitized counts and observer limitations. Successful local output or a snapshot of open sockets cannot establish zero attempts.
