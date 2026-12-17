# 0007 · Explicit offline tools in the existing worker

**Proposed · implemented in Phase 6.** [0003](0003-visible-sdr.md) continues to govern visible SDR capture. Preserve [0004](0004-image-outputs.md) for ordinary opaque images and [0006](0006-windows-editor.md) for document ownership.

## Decisions and evidence

Keep the three native executables and the existing process boundary. Initialize the new workflows after an explicit command. Enabling history is explicit consent to store original selections for normal output and Edit. Nothing in this decision authorizes an online fallback. See [measurements and limitations](../research/PHASE_6_REPORT.md).

| Choice | Reason and cost | Revisit when |
| --- | --- | --- |
| Retain BGRX for GDI. Tag straight BGRA for freeform and transparent imports. | A view still borrows four bytes per pixel. Ignore X on the fast path. Transparent content needs compositing in the viewport, source-over blending, and a distinct output rule. | Consider a registered clipboard format only after representative alpha paste tests. |
| Keep document commands and before-patches. Add deterministic local filters and step numbers. | Commits reuse the current raster. Small undo patches avoid replay. Geometry and uncached undo still replay synchronously. | Investigate checkpoints only with observed blocking on real histories. |
| Dedicated black-mask PNG release | A fresh opaque result and a separate confirmation reduce unintentional disclosure. Reject documents with active spatial filters. Original and optional history still exist. | Require independent file-level tests before any other redacted format or multi-mask workflow. |
| PNG by default, optional JPEG and lossless WebP | Existing local no-replace publisher handles complete bytes from focused Rust encoders. Avoid a general decoding surface. WebP costs working memory, JPEG loses fine detail. | Reconsider for incompatible viewers, excessive latency or new codec advisories. |
| Windows OCR on demand | Installed engines avoid bundled model files. One short-lived WinRT thread owns its apartment. Check language and dimensions before recognition. UI waits synchronously. | Packaging validation, slower images, missing languages or Linux may require a separately qualified engine. |
| Dedicated history folder | Bounded collection with explicit operations, no background indexer, database or preview cache. File identity checks and pruning add synchronous I/O for enrolled users. | Reassess storage permissions, interrupted cleanup and latency before increasing limits. |
| Manually stepped scroll | Explicit input avoids controlling another application. Require a consistent visible target, unique full-width RGB overlap and sufficient variation. | Dynamic pages, repeated patterns, occluded or isolated sources require separate evidence. |
| Temporary Shell DLL references | The tray uses the existing hidden window and icon. Retain the module only across synchronous registration or removal calls. Verify the registration directly. | Explorer recovery, removal or memory regressions. |

## Dependency review

- The Windows target uses [windows 0.62.2](https://docs.rs/windows/0.62.2/windows/) for typed WinRT interfaces, lifetime and async-operation completion. It adds generated bindings, proc macros and support crates alongside windows-sys. A hand-written ABI would reduce build inputs but increase ownership risk. There is no bundled service. Microsoft [documents desktop support for Windows.Media.Ocr](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr?view=winrt-26100) only with package identity. The unpackaged tests demonstrate behavior on this machine. Language resources remain OS-managed and their installed model size was not measured.
- [Tesseract](https://github.com/tesseract-ocr/tesseract) offers an Apache-2.0 alternative with portable engine dependencies and [separate trained data](https://tesseract-ocr.github.io/tessdoc/Data-Files.html). Integer fast models trade accuracy for size and speed. No model or engine was installed here. Comparative accuracy, memory and initialization remain unknown. Windows results cover two short clean phrases.
- [jpeg-encoder 0.7.1](https://docs.rs/jpeg-encoder/0.7.1/jpeg_encoder/) consumes BGRA and encodes 4:4:4 for colored text. [image-webp 0.2.5](https://crates.io/crates/image-webp/0.2.5) encodes VP8L. Disable its default features. Neither adds a permanent service or a public import format. Bound input dimensions, converted buffers and encoded sinks. Retain the library-specific memory caveats in [architecture](../ARCHITECTURE.md).
- Record the [locked licenses](../research/phase_6/licenses.json) and distribute the [notices](../../THIRD_PARTY_NOTICES.txt), including IJG and Unicode terms. Kirizen remains MIT. This software is based in part on the work of the Independent JPEG Group. Changing pins requires renewed review. These checks cover known inputs and metadata. No comprehensive dependency vulnerability audit was performed.

## Portability

Share packed samples, transforms, mask semantics, matching and safe basename rules when useful. Requalify permissions, clipboard ownership and target coordinates for Wayland and X11. A portal may expose only a user-selected stream without global window identity. Linux history needs private XDG storage with platform-specific safe file handling. No Linux backend or recording path is included.
