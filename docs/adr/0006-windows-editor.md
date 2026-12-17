# 0006 · Edit a local image in the requesting worker

**Status** Proposed for owner review. Implemented under the combined Phase 4–5 authorization on 2026-12-17.

[0007](0007-offline-tools.md) extends the image contract with transparent crops and adds optional offline tools. The original process boundary remains unchanged.

## Context and decision drivers

[0003](0003-visible-sdr.md) isolates the hotkey listener and [0004](0004-image-outputs.md) consumes opaque pixels. A crop can contain secrets. Copy, Save and an ordinary selection must avoid editor initialization. Another activation must leave an unsaved document intact.

## Decision and rationale

Use an on-demand Win32 editor in the existing worker. Move the owned BGRX crop into one document after dropping the desktop and releasing capture exclusivity. An explicit local PNG is a second entry to the same editor. Keep checked commands, rasterization, transforms and undo independent of window handles. Use GDI for text coverage, UI and viewport presentation. Reuse the locked PNG decoder and existing output contracts. Preserve unsaved work on listener exit.

A separate editor image could shrink the worker but would require secured pixel transfer, lifetime coordination and another launch. No temporary file or clipboard transport is acceptable. A shared Rust toolkit might reduce future platform UI work but adds rendering, accessibility and dependency choices without evidence of better activation or measured editor behavior. Neither alternative has a matched timing result. Do not select one for Linux from this evidence.

## Consequences and evidence

The worker grew from 390,656 to 594,432 bytes. The [matched screen](../research/PHASE_4_5_REPORT.md) shows a small active memory difference on ordinary captures and wide latency variation under heavy CPU load. [Workflow trials](../research/phase_4_5/workflow.jsonl) cover another capture during editing and save after listener shutdown. Multiple editors consume independent budgets. There is no global working set cap. A document can replay many commands synchronously. See [limits](../ARCHITECTURE.md#selection-and-editing) and [input security](../SECURITY.md#explicit-editing-and-capture-suggestions).

## Known limitations and revisit conditions

Revisit if comparable lower-load trials establish an activation regression, large documents block interaction, native accessibility or DPI coverage proves inadequate, or the Linux port justifies a shared UI. Text metrics depend on available fonts. Wayland authorization, X11 visibility and clipboard owner lifetime need independent validation. No approval of universal window capture, HDR, transparent output, recording or parity is implied.
