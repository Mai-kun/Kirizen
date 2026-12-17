# Offline still images · comparison 1 · 2026-12-17

Local reference inventory via `Get-AppxPackage Microsoft.ScreenSketch` returned **11.2609.15.0**, Windows 11 x64 build **26300**. Feature descriptions follow [Microsoft Support, Use Snipping Tool to capture screenshots](https://support.microsoft.com/en-au/windows/apps/use-snipping-tool-to-capture-screenshots). The page spans releases and hardware. Inventory confirms installation only. No reference capture ran on the user's session because the workflow can replace the clipboard or write screenshots automatically. No claim about identical masks, shortcut timing, occlusion handling or relative speed. All native fixture results below concern Kirizen.

| Task and reference behavior | Kirizen and evidence | Cost, limits and remaining work |
| --- | --- | --- |
| Rectangular drag | [Native](smoke-retry.jsonl), one pixel, reverse and signed seam | Full SDR desktop acquisition. Check other DPI combinations. |
| Full screen | A selects all. M selects one monitor. [Both sides tested](modes.jsonl). | Same acquisition even for one screen. Exact reference multi-display semantics unverified. |
| Single window | W suggests an exposed frame. [Native occluder check](modes.jsonl) retained overlapping pixels. | One enumeration on demand. **Partial**. No underlying content, moving-window synchronization or isolated source. WGC remains conditional. |
| Freeform outline | F traces a polygon. [Native](panel.jsonl) and raster tests cover opaque white matte. | Bounded scan conversion at release. No transparency or exact reference equivalence. |
| Delayed capture | Off, 3, 5 or 10 seconds. [Native](modes.jsonl) changed content during 3 seconds, Escape canceled. | Explicit wait before freeze. Other intervals need live inspection. |
| Selection refinement | Z lens, arrows and Shift+arrows, R preview in one listener lifetime. [Native](modes.jsonl). | Lens on demand. No persisted coordinates. No claim of identical reference controls. |
| Markup with pen, highlighter, shapes and eraser | [Editor](editor.jsonl) supports these after capture plus lines, arrows and text. | No direct pre-capture ink or reference quick markup. Per-command coverage, bounded replay. |
| Crop, undo and edit | [Native](editor.jsonl) reverse crop, rotate, resize, zoom, pan, undo and redo. Explicit PNG open. | Single document per worker. Synchronous replay and transforms. No project files or object editing. |
| Copy, save and share | Explicit copy or PNG. [Paint after exit](../../adr/0004-image-outputs.md) accepted previously. [Edited PNGs](editor-summary.json) decoded. | Separate consent for output. No automatic archive, share service or upload. New edited-image paste needs a willing user. |
| Appearance and accessibility | [Settings](settings-retry.jsonl), keyboard controls, Russian and English, light and dark. | Native controls and on-demand paints. Inspect high contrast, Narrator and scaling manually. Exact reference build behavior unverified. |
| Text actions and recording | Outside this milestone. | Overall parity open. No OCR model, capture stream or audio engine. |
| Device-specific framing and color tools | No AI framing or color picker. | Separate product decision. Cloud processing excluded by policy. |

**Result** Partial still-image coverage. Overall product parity remains open. A future paired comparison requires a disposable interactive desktop where both applications may publish the same synthetic rectangle and save files. Inspect occlusion, masks and keyboard access before interpreting timing. See [measurements and remaining checks](../PHASE_4_5_REPORT.md).
