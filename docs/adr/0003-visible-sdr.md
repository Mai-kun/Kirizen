# 0003 · Windows visible SDR capture

- Status — Accepted by owner for the initial Windows visible SDR path in Phase 2.1
- Date — 2026-12-16

## Context

The owner accepted the narrow architecture freeze after reviewing Phase 1.4 and authorized the first Windows 11 x86-64 capture core increment. The overlay and activation choices describe later integration. No latency or compatibility guarantee follows. Other sources and the remaining [decision backlog](README.md) stay open.

## Decision drivers

Keep the first selection responsive, preserve exact source pixels, minimize resident memory, respect capture restrictions and release resources even on partial failure. Preserve both activation modes.

## Considered alternatives

DXGI duplication and Windows Graphics Capture (WGC) incurred device setup costs in fresh processes. D3D11 flip presentation had a similar startup cost. A shared long-lived process could avoid some launches but would retain more state and couple failures to the listener. Copying every frozen frame simplifies ownership at the cost of another full buffer. There is no demonstrated need for a reduced runtime or image IPC.

## Decision

- Use Rust `std` and narrow `windows-sys` features. Keep capture and overlay on one request path. In Mode B launch the worker directly and exit after the request. In Mode A use a separate minimal executable that waits for registered shortcuts and completion of at most one worker, rejects overlapping activation and unregisters on quit. Launch the same worker by trusted path with bounded arguments.
- For an authorized visible SDR desktop, use GDI BitBlt with SRCCOPY and CAPTUREBLT into a top-down 32-bit BGRX DIB. Bind the signed physical origin, validated dimensions, stride and topology to the frozen storage. Flush GDI and detach the selected bitmap before borrowing its bytes. Validate arithmetic and total live storage before allocation.
- Show an event-driven Win32 DIB overlay from a separate display buffer. Prepare before show, update on changed input and repaint on invalidation. Use checked half-open image coordinates. Copy only the confirmed region from the immutable source for consumers. Keep native handles and overlay decoration out of the result. X carries no alpha guarantee.
- Scope DCs, bitmap, window, pointer capture, process and registration handles to their owners. Check fallible cleanup explicitly and retain drop guards for early returns. Reject stale or unsupported layouts. Stop on denied access and preserve OS masking.

## Rationale

Single-worker ownership avoids moving an entire desktop between processes. The listener can stay small while a worker owns the expensive buffers and exits to release them. The hotkey mode provides convenience without a demonstrated speed advantage. Incremental recomposition preserves the original and avoids an extra full-frame restoration per move.

## Evidence

| Study on one host | Decision-relevant result |
| --- | --- |
| [P1-A/B](../research/PHASE_1_1_REPORT.md) | The standard runtime reached the no-op listener budget. Warm startup and occasional stalls include costs outside Rust. |
| [P1-C/D](../research/PHASE_1_2_REPORT.md) | Primary SDR request to CPU pixels took 35.23 ms median for GDI, 276.91 for DXGI and 371.01 for WGC. The isolated DIB overlay beat flip in 60/60 pairs. |
| [P1-E/F](../research/PHASE_1_3_REPORT.md) | Retaining the DIB reduced the median freeze transfer from 11.55 to 0.01 ms in the loaded screen study. All 100 real stress cycles passed. All 602 settled listener samples were ≤1 MiB. One separate direct launch required forced cleanup. |
| [Final qualification](../research/PHASE_1_4_REPORT.md) | The owner accepted the interaction qualitatively. [Independent replay](../../experiments/region/qualification/REVIEW.md) found 24/24 successful trials per mode, an even split on faster response and zero trials meeting either latency objective. |

## Consequences

Pay for a fresh process, desktop readback and presentation on every request. Budget for source, display buffer and crop according to their overlapping lifetimes. Verify trusted executable placement in portable and installed distributions. Keep the existing experiment as a comparison and rollback reference. Reuse row math and geometry where useful on Linux. Keep authorization, placement, capture and presentation local to the platform.

## Known limitations

The demonstrated desktop has contiguous equal-scale SDR outputs. A single blit gives no proof of simultaneous exposure across displays. Require validation for mixed DPI, gaps, rotation, topology races, protected content and HDR detection. The prototype does not enforce SDR eligibility. WGC isolation remains conditional on crash and target-loss testing. Desktop samples cannot establish first scanout, transient flash absence or physical input latency. Neither cold performance nor full compatibility is accepted here.

## Revisit conditions

Reopen the affected choice if fidelity, security or lifecycle checks fail, if sustained drag or larger surfaces expose a bottleneck, or if an actual authorized workload can amortize GPU initialization. Reconsider topology only with evidence of a material launch or retention cost and a safe alternative. Mode C needs additional evidence and owner authorization. The [performance targets](../PERFORMANCE.md) remain unchanged.

## Related documents

[Requirements](../REQUIREMENTS.md) · [Platform strategy](0002-platform-strategy.md) · [Architecture](../ARCHITECTURE.md) · [Security](../SECURITY.md) · [Roadmap](../ROADMAP.md)
