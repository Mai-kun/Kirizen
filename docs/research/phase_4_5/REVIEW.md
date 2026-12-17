# Independent review · Windows still images

The specialist inspected the integrated source and earlier evidence. All findings are execution-unverified by the reviewer. Only the lead executes checks. See the [milestone report](../PHASE_4_5_REPORT.md) for the final gate.

## Data flow and trust

- [Capture](../../../src/session.rs) validates the topology again and copies just the selected pixels. The frozen GDI owner closes before the chooser, editor or output. The editor takes the crop by value and releases the capture guard. Saving uses the document's committed pixels. The cursor, preview, lens, text controls and viewport DIB have no role in encoding.
- [Freeform](../../../src/lasso.rs) uses even-odd intersection pairs at pixel centers. It checks row pairing and bounds, eliminates zero-width spans, then fills every gap in the crop, including all four storage channels, with white. The clipboard and file publisher receive the same opaque result. A bad trace must remain unconfirmable. This operation does not confer any redaction guarantee on the annotation tools.
- [Window suggestions](../../../src/modes.rs) inspect visible top-level frames at keypress. Silhouettes, transparency, movement and occlusion can make the suggested bounds misleading. The user must inspect the frozen desktop rectangle before confirmation. No isolated window, HDR or protected-surface claim follows.
- [Import](../../../src/input.rs) reuses the publisher's ordinary local path and directory pin checks. It opens the leaf without following reparse points, rejects devices and recall attributes and bounds file size, dimensions and decoded bytes. Sixteen-bit precision and transparency are intentionally lost. Suppressed metadata and discarded chunks never become editor commands. The decoder's internal byte policy is best effort. Synchronous decoding has no strict wall-clock bound.
- [Outputs](../../../src/session.rs) still use explicit actions and the existing no-replace PNG and immediate clipboard implementations. The owner's Enter-to-Paint acceptance remains applicable to that handoff. No new clipboard readback, history policy or sync claim. A successful copy alone leaves the document unsaved.

## Resource and native review

- [History](../../../src/editor/document.rs) normally retains the immutable original and current packed surface. A replay can temporarily add a working surface and its transformed successor or eraser source, up to four 64 MiB image allocations. Cache patches are optional and evictable. Commands remain within 512 entries and 16 MiB including vector capacities. Large undo operations can replay long command sequences synchronously. A rejected operation must preserve committed pixels and the redo branch.
- The [viewport](../../../src/editor/paint.rs) has its own 64 MiB maximum DIB, separate from the document. [Rasterization](../../../src/editor/raster.rs) can allocate up to 2 MiB of coverage bits. [Text](../../../src/editor/text.rs) creates a temporary monochrome-on-BGRX rendering of at most 8 MiB and retains up to 2 MiB of coverage in the command. Do not equate any single bound with process memory. Count every open editor worker and its native resources.
- The private drawing contexts stay on the GUI thread. DIB bits are initialized and GDI is flushed before CPU preview access. Releasing a private DC before deleting its bitmap and font ends those selections. Document operations contain no Windows object handles. The owner-drawn child controls still require native keyboard, high-contrast, scaling and screen reader checks.
- [Listener](../../../src/bin/kirizen-listener.rs) permits a subsequent worker when the prior child has an editor window. Closing the listener must never terminate a document or pending save. [Repeat](../../../src/previous.rs) carries only geometry and a display fingerprint. A fingerprint detects ordinary topology changes, but cannot authenticate a peer. Treat same-session messages as untrusted and always require bounds validation, preview and explicit output.

## Findings raised during integration

1. Quitting during countdown should close a PID-matched delay window as well as an overlay. Avoid a later unexpected freeze.
2. Verify same-install listener identity before sharing geometry. A matching window class alone is weak evidence.
3. Keep the initiating mouse button distinct from other releases. Cancel on capture loss. Do not silently drop a previewed keyboard operation when the user requests output.
4. When a freeform selection overlaps the top hint, restore its previous position before composing the matte. Otherwise moving the panel can darken part of the preview despite correct exported pixels.

Suggested regression checks include a synthetic shape over the hint, keyboard drawing followed by Save, countdown quit, conflicting button releases, and a fresh capture followed by listener shutdown with an unsaved document still open. Keep any unexercised cases explicit.

## Follow-up source and evidence review

Execution-unverified by this reviewer. The lead ran the checks and replays. I inspected the revised source and existing evidence only.

- The listener checks worker PID before closing a countdown or overlay. Repeat-region lookup checks the installation peer. The editor tracks the initiating button and finishes pending marks before output. Overlay paint restores the hint area before drawing the lasso. These changes address the source findings. Conflicting releases and keyboard-only pending marks still warrant direct regression coverage.
- [Panel evidence](panel.jsonl) covers overlap and a decoded 900-pixel crop. [Workflow evidence](workflow.jsonl) includes countdown shutdown and saving from an editor after listener exit. [Mode evidence](modes.jsonl) records 17 successes including negative coordinates, both monitors, visible-window bounds, white-matte freeform output, repeat and cancellation. The lead reported successful smoke-retry, lifecycle and recovery replays.
- Keep the input preflight abort, first smoke fixture exposure, initial settings foreground timeout and editor pixel mismatch visible. Retries used synthetic backing, independent pen expectations and a repaint wait after the modal dialog. These earlier attempts do not count as successful trials.
- [Activation summary](summary.json) shows six trials per build and mode with no failures. Direct p50 rose from 192.59 to 212.87 ms and resident p50 from 152.92 to 189.82 ms at roughly 93–97% CPU load. Both targets remain missed. Small loaded samples flag regression risk and cannot establish cause or scanout timing. The short listener snapshots show 856 KiB minimal, 1,060 KiB with tray and 848 KiB after disabling it. Tray exceeded 1 MiB. Longer idle behavior remains unqualified.
- [Editor summary](editor-summary.json) records five completed runs at roughly 96% CPU load. Median opening, preview and export took 347.11, 28.58 and 6.11 ms respectively. The available launch diagnostics do not explain the historical nine-second delay.
