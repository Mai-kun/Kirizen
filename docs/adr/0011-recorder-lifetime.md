# 0011 · Recorder lifetime and private Linux packaging

**Proposed** for the experimental x86-64 port. Extends [0010](0010-linux-desktop.md).

## Decision

Keep the two Linux executables. Use GTK 3 and GLib in C for native event dispatch, D-Bus grants and the existing key-file format. Keep Pulse, PipeWire and libav alongside their C callbacks. The screenshot process does not load recorder libraries directly. The GTK listener has a different cost from the Windows listener. Replacing these bindings with a second UI stack would add a migration without removing platform lifetimes.

Use Rust for pixel ownership, editor operations, validation and descriptor-based storage shared by the capture and recording routes. A document has a single owner. A view expires at the next mutation or destruction. Copy values needed after a GTK call. C supplies live aligned allocations of the declared length. Null sentinels, dimension checks and bounded slices cannot establish the validity of arbitrary foreign pointers. Unexpected Rust panics terminate at this private C ABI. No exception recovery is implied.

## Recording

Use a separate version 1 recorder.ini with validated device hints, per-format choices and conflict-checked writes. Each microphone attempt requires fresh consent. Register shortcuts for the control panel lifetime, drop grabs or grants at exit and expose focus-only operation on denial. No global interception. The panel can appear in the output.

The worker borrows state until join. Stop checks include Pulse setup. Request a fresh PipeWire frame after five quiet seconds. An unchanged fresh image is valid. A lost grant, a failed stream or no refresh within one more second prevents success. This policy can reject valid damage-only streams. Separate pending-frame replacement, skipped timeline slots and repeated imagery. Use an open directory and stage descriptor through cleanup. A failed nonempty stage can remain for recovery.

## Packaging and limits

Keep host-library requirements explicit. Waiting for the last inherited pipe writer lets launched AppImage tools keep using the extracted tree after their parent exits. A blocked shell and the AppImage runtime cost memory and must be counted. Native paths are required for persistent startup. See the [runtime guide](../../linux/DEPENDENCIES.md) and [fixture limits](../research/FINAL_HARDENING_REPORT.md). Reconsider the refresh policy and global shortcut behavior on a chosen real compositor. No new Rust dependency, system installation, trust identity or public baseline accompanies this decision.
