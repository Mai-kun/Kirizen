# Phase 7 independent evidence review

This static review covers the source and retained records linked below. The lead owns execution. See the [milestone report](../PHASE_7_REPORT.md) for subsequent native runs and the [comparison](PARITY.md) for remaining gaps.

## What the initial recording demonstrates

The [initial run](media-initial.jsonl) used the recorder test harness on a static, indexed 1920 × 1080 desktop fixture with audio off and Auto encoding. The [reader](../../../tests/video7.rs) decoded 67 H.264 samples with increasing timestamps ending at 29,999,999 units of 100 ns. The file was 2,077,884 bytes. The engine reported 4,700 ms elapsed including setup and 125 ms finalization. Active acquisition time cannot be recovered by subtracting finalization alone.

- Of 90 scheduled slots, 23 were skipped. The resulting rate was 22.33 samples per media second at a requested 30 FPS. The 66 duplicate reads are a separate count. They are consistent with a static scene. This run cannot establish moving-image freshness. The reported peak queue was one, so saturation of the three-packet queue is unproven here.
- The [engine](../../../src/record/engine.rs) checks changed fixture pixels against permitted colors. The red channel allows a 32-level stripe increment without verifying stripe location. The decoder checks an 8 × 8 luma grid with a lossy tolerance. Its nominal FPS label comes from the test request. These checks leave motion cadence, chroma fidelity and cross-display skew open.
- The NVIDIA H.264 entry records a registered candidate. [Auto](../../../src/record/mp4.rs) lets Media Foundation negotiate. This row provides no encoder identity or per-process GPU utilization. The [binary inventory](imports.jsonl) places direct D3D11, DXGI, mfplat and mfreadwrite imports in the recorder alone. Dynamic loads and idle cost require separate observation.
- [Pattern mode](../../../src/bin/kirizen-recorder.rs) generates both flash and PCM timing from scheduled slots. Decoded offsets test encoding and muxing. They bypass [WASAPI](../../../src/record/audio.rs), including the 30 ms holdback, silence insertion and restart after pause. Device synchronization, loss and long-session drift remain separate qualification tasks.

## Consent, publication and UI

The [console](../../../src/record/ui.rs) starts both inputs off, retains choices while open, omits audio for GIF and requires successful panel exclusion and compositor flush before launching acquisition. Other visible content can enter the recording. The [publisher](../../../src/record/file.rs) pins local parents, reopens and flushes the completed stage and requests a no-replace rename. The passing destination-race test covers a competing final filename. A trusted private directory is still necessary during stage reopen. Failed sessions can leave sensitive incomplete media. See [ADR 0008](../../adr/0008-recorder.md) for storage and codec limits.

The [gate](gate.txt) records successful release Clippy, tests and ordinary binary build. The timing-feature suite passed 97 tests and ignored 15, including recording and decoding. The [five separate profiles](profiles.txt) include three exact synthetic OCR results per language. [Still-image decoding](decode.txt) reports exact replacement twins, zero error on the PNG and WebP gradients and maximum JPEG errors of 5 and 4 levels at qualities 60 and 90. [Clipboard preparation](clipboard-prepare.txt) covers unpublished data only.

The [edge tests](../../../src/smooth.rs) exercise synthetic 96, 120, 144 and 192 DPI. The [OCR selection test](../../../src/ocr.rs) covers long UTF-16 offsets. Neither establishes physical mixed-DPI layout, keyboard focus visibility, selected-text transfer, Narrator behavior or History discoverability. Those outcomes need direct observations of the relevant controls.
