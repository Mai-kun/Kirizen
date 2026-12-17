# 0004 · Windows image outputs

- Status — **Accepted** for the demonstrated local RGB8 PNG and immediate Windows clipboard paths. The owner confirmed Enter and paste into Paint after publisher exit following Phase 3.1.
- Date — 2026-12-16

## Context

Phase 2.2 authorizes independent clipboard and local PNG actions for the existing checked opaque SDR image. A selected crop can outlive its native source. No output belongs in the listener or on the path to the first interactive frame.

## Decision drivers

Exact RGB, low latency, limited live bytes, no unintended file replacement, private defaults and successful consumption after the publisher exits.

## Considered alternatives

- CF_DIBV5 adds color and alpha metadata. Neither is available from the current reserved-X source. Publishing it alongside CF_DIB duplicates image work, and [Windows can synthesize bitmap formats](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats). An additional PNG clipboard format would also require compression. Delayed rendering creates an ongoing lifetime obligation.
- A general image library adds unused codecs and conversions. Compare a streaming [png 0.18.1 encoder](https://docs.rs/png/0.18.1/png/struct.Encoder.html) with adaptive prediction under Fast, Balanced and low-level DEFLATE level 1. No need for maximum compression or a full-size RGB staging buffer.
- Creating the destination exclusively at the outset prevents collisions but exposes incomplete files. A separate existence check before a replacing rename has a race. A name-based temporary cleanup can act on the wrong file.

## Decision

Use one immediate 24-bit CF_DIB and a Windows history and sync exclusion marker. Use streaming RGB8 PNG with adaptive filtering and DEFLATE level 1 at an explicit destination. Publish by file handle with replacement disabled. Keep independent typed errors and borrowed input. These are implemented choices for the initial Windows path. Confirm the interoperability evidence before relying on them for general release.

## Rationale

Dropping X avoids interpreting arbitrary bytes as transparency. Windows clipboard consumers can retrieve an uncompressed DIB without invoking an encoder. Level 1 avoids the observed large Fast expansion on high-entropy pixels and saves time over Balanced on the large indexed fixtures. The Windows file publisher can keep its staging handle exclusive until rename. Both actions work synchronously without a background process or image IPC.

## Evidence

- [SetClipboardData](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setclipboarddata) describes the active owner and movable memory handoff. [OpenClipboard](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-openclipboard) can fail during contention.
- [FILE_RENAME_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info) describes failure on an existing destination when replacement is disabled. [SetFileInformationByHandle](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfileinformationbyhandle) supports rename and disposition on suitable file handles.
- [Phase 2.2 results](../research/PHASE_2_2_REPORT.md) and [independent review](../research/phase_2_2/REVIEW.md) distinguish measured work from untested handoff.

## Consequences

The clipboard temporarily requires another image allocation. Local PNG uses per-row scratch and compression memory. Save and copy can succeed or fail independently. Neither action reconstructs an earlier clipboard or silently overwrites a file. A crash can leave a local staging file.

## Known limitations

Only ordinary trusted local Windows destinations are in scope. No file durability guarantee. Windows denied the private station test on this host. The owner saw ordinary paste work without a Windows history entry. This is consistent with the marker. Independent exact RGB readback, other applications and cloud-sync exclusion remain unverified. Ctrl+C was not manually tested. Linux clipboard lifetime and handoff remain open.

## Revisit conditions

Revisit on verified paste failure, introduction of alpha, HDR or color profiles, material save latency or file-size regressions, different filesystem requirements or evidence from the Linux port.

## Related documents

[Requirements](../REQUIREMENTS.md) · [Capture scope](0003-visible-sdr.md) · [API](../ARCHITECTURE.md#image-outputs) · [Security](../SECURITY.md#explicit-outputs) · [Verification](../TESTING.md#image-outputs)
