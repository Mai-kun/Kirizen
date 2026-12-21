# Architecture boundaries

## Early-access delivery boundary

[ADR 0013](adr/0013-signed-delivery.md) governs authenticated portable updates and process leases. Setup and AppImage use manual installation. The public Linux archive and [AppImage](APPIMAGE.md) share a still-image build without direct multimedia dependencies. The full Linux recorder remains in source.

[ADR 0012](adr/0012-early-access.md) governs setup, release checks, clipboard requests and Inno Setup. The listener never starts an update thread. Only Settings can request the fixed GitHub API using the absolute system curl executable. Windows posts completion to the Settings message loop. GTK uses a worker with a referenced window and an exclusive bounded Rust output buffer. No remote field becomes a command or download destination. The historical Windows MSI design remains evidence for private versions.

[ADR 0001](adr/0001-product-boundaries.md) sets product boundaries. [ADR 0002](adr/0002-platform-strategy.md) sets Windows-first delivery on Windows 11 and approves Linux on Wayland and X11. The [Phase 1.1 probes](../experiments/phase1/README.md) establish no production structure. The following describes behavior and ownership. Roles do not imply crates, threads, executables or a persistent service.

## Where platform differences matter

Windows remains primary during experimental Linux development. During Windows design, check whether a proposed dependency or data structure assumes a global desktop, an HWND, synchronous consent, permanent shortcut ownership or persistent clipboard data. Keep those assumptions local to their actual use.

| Responsibility | Candidate for reuse | Keep close to the platform |
| --- | --- | --- |
| Source and image | Checked pixel access, crop, image processing, conversion rules, export intent | Source authorization, capture API, GPU import and synchronization, delivered format and color metadata |
| Interaction | Annotation data, editor operations, undo/redo, hit testing in image coordinates, localization | Window creation and placement, rendering and presentation, focus, accessibility, input and scale transforms |
| Workflow | Settings validation, post-capture order, action results, history policy, export encoders where justified | Lifecycle, shortcuts, clipboard ownership, filesystem locations and permissions, tray and autostart |
| Media and delivery | Requested output settings, cancellation and progress | Recording, audio capture, media clocks and device access, packaging and update installation |

These are responsibility boundaries only. Start with concrete Windows calls and test value transformations independently where useful. A real second implementation or measured need can justify extracting an interface later. Keep the final package split open. No placeholder Linux implementations, speculative traits or platform-wide framework. Evaluate the editor, overlay and listener separately under the [cross-platform study](research/CROSS_PLATFORM_ARCHITECTURE.md).

## Visible SDR library

The root [kirizen library](../src/lib.rs) uses Rust std. The capture code uses [windows-sys 0.61.2](https://docs.rs/windows-sys/0.61.2/windows_sys/) on Windows, with Display, Foundation, GDI and HiDpi bindings. This follows the measured control and avoids duplicating Win32 declarations. The ABI shim for the newer color packet is local. The locked bindings use windows-link and permit MIT licensing. Regression tests enable QPC and process counters, with serde_json for the unchanged experimental control. The experimental control stays outside production. Settings uses serde_json for release discovery. Capture and listener startup do not parse release metadata.

### Request and lifetime

1. Ask for the entire authorized visible desktop only. [windows::discover](../src/windows.rs) inspects eligibility without capturing. Its snapshot is advisory. `windows::capture()` discovers the current source itself and returns a thread-bound `Frozen` or `CaptureError`. A caller needing a constrained source must not substitute a desktop capture.
2. The capture thread temporarily enters PMv2, enumerates active display paths and cross-checks physical monitor rectangles. The signed origin, sorted output bounds, adapter LUID, source IDs, target IDs and layout bind the source. Accept only known SDR, 32 bpp, unrotated rectangular coverage on one adapter. Reject gaps, overlaps, ambiguous clones, invalid extents or unsupported metadata. Current caps are 32 paths, 96 modes and 32,767 pixels per axis. The [native coverage](research/PHASE_2_1_REPORT.md) is narrower.
3. BitBlt with SRCCOPY and CAPTUREBLT writes directly into one initialized top-down DIB. Flush GDI, restore the original bitmap, dispose of DCs, then check the source again. Reject a change or an invalid second lookup. This comparison cannot catch every transient change. No atomic cross-output frame time is promised.
4. Read `frozen.source()` and `frozen.view()` together. The original bitmap stays private and immutable until the last borrow ends. `frozen.close()` consumes it and reports release failure. Drop provides fallback cleanup. Cancel before the call or discard the returned source. Native operations are synchronous with no mid-call cancellation or latency bound.

### Image contract

[Layout](../src/image.rs) describes top-down four-byte pixels. Native capture supplies BGRX8. A separate image or view flag identifies straight BGRA8. Width and height must be positive, stride at least four bytes per pixel across the row, and storage exactly stride times height including final padding. Raw bytes alone cannot identify shape. Use `ImageView::validate_layout` when matching a view to separate metadata. The frozen view has no caller-supplied shape. Preserve B, G, R in that order. Ignore X when comparing RGB and discard X or explicitly replace it with 255 for future opaque alpha output. Never export row padding.

Use `layout.local_pixel(origin, physical_point)` before `Rect::from_drag`. Drag endpoints include both clicked pixels. `Rect::new` takes ordered image-local half-open bounds. Neither path silently clamps. `view.crop(rect)` checks bounds and returns a packed `OwnedImage` containing only selected rows and columns. It can outlive the source and has no OS handles. Invalid geometry and allocation failures return `ImageError`.

The limit is 256 MiB of **image payload per operation**, including the full native or borrowed source with padding and one simultaneous packed crop. Reject excessive dimensions before acquisition and excessive combined size before crop allocation. Allocator overhead, OS surfaces and other retained results are separate. Consumers must budget concurrent images and future display buffers. The image model has no mandatory global origin, so a later portal-authorized image can use local coordinates directly.

## Image outputs

Both actions are explicit, synchronous and independent. Finish the crop first, then release the larger native source when no longer needed. Call only the requested operations and keep both results if both were requested.

```rust
let crop = frozen.view().crop(rect)?;
frozen.close()?;
let copy_result = kirizen::clipboard::publish(crop.view());
let file_result = kirizen::export::save_png(crop.view(), destination);
```

Here `destination` is a borrowed absolute Windows path. Both modules accept the same immutable checked `ImageView`, so a failure leaves the image available. Never infer alpha from X or include padding. Check for cancellation before each action. Once started, native calls and encoding have no cancellation or deadline guarantee. Keep this work off the overlay readiness path and out of the resident listener.

### Windows clipboard

[Publication](../src/clipboard.rs) writes a positive-height, bottom-up 24-bit BI_RGB CF_DIB. Each row has zero padding to a four-byte boundary. One movable block holds the header and converted pixels. One more holds the one-byte history and sync exclusion marker by default. Allowing either feature replaces it with two independent DWORD blocks. Only permissions granted at both document opening and copy time apply. Create the message-only owner on the calling thread, register the marker and acquire the clipboard before clearing. Try at most four opens with 5 ms sleeps between failures. Report contention as unavailable. Windows owns each block only after its successful immediate transfer. Close and destroy the temporary owner without delayed rendering or a helper.

`ClipboardError::BeforeTransfer` describes failure before **image** transfer and carries any separate cleanup failure. Preparation errors leave the old data alone. Once emptied, marker or image rejection can leave an empty or marker-only clipboard. No automatic rollback. `AfterTransfer` reports a cleanup problem after Windows accepted the image. Never retry automatically. Neither a return value nor the marker proves successful paste. Linux offers use a visible owner. Persistence after exit remains manager-dependent. Wayland offers and X11 selections can depend on a live owner or independent manager. Never leave a hidden helper in non-resident mode.

### Local PNG

[Export](../src/export.rs) converts one row at a time to RGB8 or RGBA8 using png 0.18.1 with adaptive filtering and DEFLATE level 1. See the [compression comparison](research/PHASE_2_2_REPORT.md#compression-choice). Finalize the PNG stream and writer, including the last chunk and buffered flush. Retain the first writer error even if the encoder ignores a destructor error. Stage with exclusive creation in the destination directory. Publish by renaming the still-open file handle with replacement disabled. A racing destination cannot be silently replaced. Close the handle before returning. No explicit durability flush. The API reports path, creation, encoding, write, collision, publication and cleanup failures separately. A cleanup error retains the original error. See the [security assumptions](SECURITY.md#explicit-outputs).

### Live bytes

Keep the existing source-plus-crop check. For each output separately, count the borrowed input including padding against the same 256 MiB admission limit. Add 40 bytes plus four-byte-aligned 24-bit rows and one marker byte for clipboard. Count transferred blocks separately as OS-owned from the moment of transfer. For PNG add four RGB or RGBA rows (conversion, current, previous, filtered) and a 2 MiB allowance for codec and I/O buffers. The latter is an estimate. Internal allocations may be infallible. Neither limit bounds the process working set, allocator overhead, filesystem cache, OS conversions or buffers retained by other callers. Sequence operations or budget independent overlapping allocations explicitly.

## Selection and editing

The [countdown](../src/delay.rs) is optional. Its window closes before desktop discovery and freeze. A disabled countdown creates no countdown window. All modes preview the same immutable all-screen SDR image. [Suggestions](../src/modes.rs) convert signed monitor and top-level frame bounds into half-open image coordinates. Geometry observed at W can change after freeze. Visible occluders remain. No attempt is made to see behind other windows. A new drag overrides the suggestion.

The [previous rectangle](../src/previous.rs) is session-local. A running listener can remember the last confirmed rectangular crop and a fingerprint of its output identities and geometry, even if a later output is canceled. R requests only a preview, subject to the same fingerprint and bounds. No listener means no retained rectangle. [Freeform](../src/lasso.rs) uses even-odd polygon coverage at pixel centers. The preview and output share the span rule. Only the tight bounding crop is owned. A freeform crop uses straight BGRA. Zero all channels outside the polygon and set alpha to 255 inside. The clipboard requires explicit flattening for transparent images. Invalid or over-complex shapes must be redrawn. Allow 8,192 vertices and 131,072 crossings with 576 KiB of scratch allowance.

On Edit the worker releases the capture guard and moves the crop into the [editor](../src/editor/mod.rs). The listener can release its child handle when it recognizes that child's editor. A subsequent hotkey starts a new worker. Each editor owns one document, runs its own event loop and closes independently. Closing the listener never discards an editor. Opening an explicit local PNG bypasses capture. The listener and ordinary selections never create an editor surface, decode PNGs or initialize text masks.

The [document](../src/editor/document.rs) retains an immutable original and a packed, flattened current image. Check 16,384 pixels per axis and 64 MiB per surface. Replay may overlap four surfaces including transform or eraser input. Keep at most 512 commands within 16 MiB including point storage, masks and optional before-patches up to 256 KiB apiece. Evict cached patches and replay as needed. Refuse an over-budget edit without quietly dropping operations. A new committed operation branches from the current revision. Edit commands stay in the session. Optional local screenshot history stores separate PNGs.

Budget the viewport separately up to 64 MiB, raster coverage up to 2 MiB and temporary text DIB up to 8 MiB with up to 2 MiB of retained glyph coverage per command. The output limits above apply per operation while the document remains alive. These are logical bounds per editor. Several editors, allocator capacity and native resources can raise the total. See [ADR 0006](adr/0006-windows-editor.md) for the UI boundary.

## Activation and lifetime

The owner accepted [ADR 0003](adr/0003-visible-sdr.md) for the Windows visible SDR region workflow. The [worker](../src/main.rs) serializes requests by holding a session-local named mutex handle. Duplicate activation returns code 2 before capture. The worker scopes PMv2 to its thread. [Selection](../src/overlay.rs) borrows the detached GDI source and allocates one equally sized packed display buffer under the combined 256 MiB budget. Restore the old rectangle and redraw the new one on changes. Compose the shortcut strip into the same display buffer before a single visible upload. The auxiliary strip counts toward the image budget. No draw loop at rest. Focus loss, lost drag ownership, display changes and explicit cancellation discard the request.

The [session](../src/session.rs) validates topology again after confirmation, drops the display and hint buffers before allocating the exact crop and closes the frozen bitmap before output. Enter follows the action snapshot. Ctrl+C, Ctrl+S and Ctrl+E override it. Ask offers a native action menu. Copy and save runs the two outputs in order and reports failures independently. A copy-only failure before transfer offers a manual PNG alternative. Never retry after transfer. A configured folder uses a UTC millisecond filename. Other saves and collision retries require an explicit destination. Drop the crop before reporting final success. The optional [notice](../src/feedback.rs) carries only an outcome and expires after about one second. Release the capture guard before feedback. A new request can dismiss the notice.

The [listener](../src/bin/kirizen-listener.rs) registers one configurable capture chord and Ctrl+Alt+F9 with repeat suppression. It waits for messages or completion of one child. Busy requests are discarded during capture. Quit requests closure of a matching countdown or overlay after a bounded startup wait. An unfinished dialog, slow startup or output can outlive shutdown. Never terminate pending writes. With the optional [tray](../src/tray.rs), resolve the Shell notification API on demand and handle TaskbarCreated broadcasts. See [settings and integration](adr/0005-settings-integration.md) and [production verification](research/PHASE_3_2_REPORT.md).

| Mode | Entry and idle | End of request |
| --- | --- | --- |
| A · required, subject to Linux capabilities | Register available shortcuts, report conflicts, then block on OS events. Keep only the registration state, bounded dispatch settings and a way to reconfigure or quit. | Return to minimal idle after the last operation and window. Report any retained clipboard payload separately and include it in total idle cost. Explicit quit unregisters immediately. Pending user work exits on completion or cancellation. |
| B · required | A user or supported OS launcher starts the executable for a request. With no Kirizen listener there is no Kirizen-owned global registration. | Complete or cancel requested operations, close windows, release resources and exit every owned process. No updater, tray helper or background history process remains. |
| C · research only | A future study could retain a graphics device or capture initialization state. No continuous idle capture, rendering or polling. | No implementation or adoption without end-to-end evidence, cost accounting and authorization. |

Keep UI engines, graphics devices, image codecs, OCR, recording, networking and general async runtimes out of the minimal listener unless a measured necessity is approved. No keyboard polling where messages suffice, no periodic keep-alive timers and no speculative preload. Check actual imports and allocations across activation and cleanup.

On Windows 11, evaluate direct launch and user-created shell shortcuts for Mode B. For Mode A evaluate supported registration with visible failure and a user-selected alternative. The [Windows integration guide](WINDOWS_SHORTCUTS.md) covers independent Print Screen registration and OS-dependent conflicts. The listener binds the replacement chord under a spare ID before releasing its old one. A conflict acquiring Print Screen cancels that change. Do not intercept reserved combinations or alter system associations silently. See [Windows 11 behavior](research/WINDOWS_11_REVISION.md).

On Linux distinguish native Wayland, a real X11 session and Xwayland. Assess [capabilities](research/LINUX_PLATFORM.md) per action and session. A desktop shortcut can launch Mode B. Portal-bound Mode A shortcuts require a live session. An X11 grab can conflict. Explain unavailable bindings and offer direct launch. Tray absence must not prevent exit. Close sessions, streams and descriptors on revocation or cancellation. Never leave a clipboard helper behind.

Treat missing support, pending authorization, user refusal, cancellation and a lost source as distinct results. Request only the needed source. Never widen a denied request. If global overlay placement is unavailable, evaluate selection inside a normal window displaying the authorized image. Report this as a workflow difference.

## One request

1. **Activation** validates a bounded action and snapshots the relevant settings. Define and test handling of a second activation while busy. Avoid unbounded queues or overlapping sessions by accident.
2. **Capture** owns the source, callbacks, frames and display geometry for this request. Bind pixels to a topology generation, source pixel bounds, any supplied placement and scale transform, orientation, stride, format, alpha and color information. On Windows preserve signed desktop origins. On Linux never infer a global physical rectangle from stream size alone. Reject stale or incomplete data. Never present an old capture as a successful retry.
3. **Interaction** maps logical UI coordinates to captured pixels. Make correct imagery and input available together. Drive rendering by changes. Keep long decoding, copying, encoding and storage off the interactive path where needed, using bounded cancellable work.
4. **Editing and output** keep edits local and dispatch only configured actions. Track each result independently, including partial failure. For copy, distinguish offering data from transferring it. Require a verified independent handoff for paste after exit. If persistence is unavailable, explain the limitation and offer explicit local export without silently saving. History, when enabled, is an explicit separate destination.
5. **Cleanup** stops new callbacks, cancels or drains work, waits for in-flight consumers safely, then releases frames, textures, device references, buffers, windows, handles and registrations at their owning scopes. Handle cancellation, partial initialization, device loss and normal exit with the same ownership discipline.

Track memory in bytes across all copies and in-flight frames. Check arithmetic before allocation. Bound outstanding work and release old buffers as soon as the last consumer finishes. Document observable errors and recovery. A denied capture ends safely. A display change invalidates affected geometry and resources before another selection.

## Engineering constraints

- Keep OS calls and unsafe Rust narrow. State validity, ownership, aliasing, thread affinity, callback lifetime and teardown invariants. No unwinding across foreign callbacks. Use scoped ownership and explicit handling for fallible finalization.
- Extract independent logic where useful today, for example rectangle clipping and checked pixel offsets. Keep native handles and borrowed capture buffers out of durable edit and history data.
- Prefer direct calls and event-driven work. Require demonstrated need for runtimes, process boundaries, plug-ins, dependency injection frameworks, ECS or added dependencies. Record toolchain, versions, flags and inputs for reproduction.
- Follow the [security model](SECURITY.md). Optional updating has no role in capture readiness. Neither a dependency nor a distribution choice may create another network path.
- Compare complete paths under the [performance contract](PERFORMANCE.md). Win32, a single binary, and GPU processing each need evidence. The [open decisions](adr/README.md) identify how to choose.

## Advanced offline actions

[ADR 0007](adr/0007-offline-tools.md) extends the worker and settings process. Version 1 accepts optional history, history_limit, quality and template keys. Existing files retain defaults. The UTC naming parser handles a single component of at most 128 UTF-16 units. Mode is inferred from mask and extent or marked as edited. With {seq}, try 001 through 100 on actual collisions. User-provided paths and the no-replace publisher remain authoritative.

- Sampling extracts one value and a 9 × 9 neighborhood before closing the desktop. A modal reader can copy one selected representation. Ignore BGRX padding. Treat BGRA as straight alpha, reject hidden samples, and show transparent pixels over checks. PNG writes RGB8 or RGBA8 and clears hidden RGB. JPEG uses quality 1–100, default 90. Lossless WebP has no quality slider. Cap JPEG source and encoded sink at 64 MiB each, WebP source at 32 MiB to allow a converted copy and codec staging, and axes at 16,384. A matte may cost an additional surface. No process-wide cap is implied.
- OCR uses at most 16 Mi pixels subject to the lower OS dimension limit. Grayscale conversion composites on white. Buffer and SoftwareBitmap copies overlap. Limit result text to 256 KiB and 4,096 lines. Recognition is synchronous from the user's perspective. The language engine, operating system models and internal allocations have no measured hard limit.
- Local history uses a Kirizen-History-v1 folder beside preferences with an exclusive marker during maintenance, checks file identity, and keeps one sampled browser preview. Count defaults to 20, range 1–200. Prune at 30 days or 512 MiB on enabled browse and insertion. One new record and stages can exceed the steady-state budget. Fail on excessive enumeration (512), unsafe paths or invalid records. Existing entries remain accessible while disabled.
- Manual scrolling revalidates the signed source and target per explicit frame. Compare exact RGB rows after common header and footer strips. Accept only unique forward overlap of at least 24 rows and one fifth of the moving band with four row changes. Stop on duplicate, reject ambiguous seams. Cap at 32 frames, 120 seconds after confirmation, 16,384 per axis and 64 MiB per assembled image. During acquisition reserve the old image, crop and source against 256 MiB. During joining, previous, next and replacement may overlap. The timeout cannot interrupt a blocking native call.

## Recording boundary

[ADR 0008](adr/0008-recorder.md) places the console and media work in kirizen-recorder.exe. Settings and optional tray actions launch it independently of the screenshot busy slot. A single named session marker blocks another console. MP4 and GIF share controller, bounded pacing, acquisition, scaling and staged publication. Native capture and encoder interfaces stay in separate worker apartments. Controls never receive borrowed frame storage. A separate recorder.ini stores validated preferences. Only explicit microphone selection in the current workflow can arm a microphone. No listener configuration migration or media preloading.

## Windows candidate boundary

[ADR 0009](adr/0009-private-windows-candidate.md) stages the four existing executables. No runtime is added to the screenshot path. The recorder takes explicit active endpoint identities, requests shared 48 kHz stereo PCM16 and leaves conversion to WASAPI. It aligns packets to active video time, allows 30 ms delivery lag and trims stale data. Missing or stuck timestamps use continuity or a bounded restart anchor. The audio check counts packets and measures absolute sample peaks on consumed, gain-adjusted data before mixing and again after saturated summation. For each active segment, require packets from every requested source and fail on two seconds of missing packets. A peak below 32 indicates quiet output and triggers a warning. Pause closes the clients, hides levels and resets segment checks. The recorder reads its own bounded preferences only on demand. See [ADR 0008](adr/0008-recorder.md).

The optional tray menu is a short invocation of the same listener executable. A one-process job ties it to the original listener. Only the original dispatches the returned action, observes worker exits and owns shortcuts. Treat both processes as application memory while the menu is open. No periodic monitor or listener restart is needed.

For exclusion, a separate cursor indication on one output cannot authorize exclusion on another. First acquisition can use the remainder of its existing two-second budget for DXGI pointer metadata. Ambiguity fails the request. This does not authorize isolated-window recording or new color configurations.

## Experimental Linux execution model

[ADR 0010](adr/0010-linux-desktop.md) describes the platform boundary. The build links a private Rust static library into two x86-64 programs. The Linux GTK 3 host owns toolkit events and native callbacks. The Rust library owns the selected pixels, transformations, replay, codecs, masks, stitching and no-replace image publication. A C view borrows the current pixels until mutation or destruction. Cairo previews have their own premultiplied surface. A saved image derives from the document, never from that surface.

The default kirizen process handles a single request. X11 validates a local visible root and checks its layout around GetImage. Wayland uses an interactive Screenshot grant and image-local coordinates. Selection releases the full frame before editing. The same executable can own an optional GLib listener. On X11 an anonymous file descriptor carries only a previous rectangle and topology between workers. A visible GTK clipboard owner serves requested content. There is no background clipboard service.

The sibling kirizen-recorder alone links the media stack. Its worker uses XCB or a single portal ScreenCast grant with PipeWire, a latest CPU frame, a monotonic active-time clock and bounded Pulse-compatible source queues. Host libav writes through the open stage descriptor. The UI holds its job until join. See the [matrix](research/phase_9_11/MATRIX.md) for missing routes and qualification levels.

[ADR 0011](adr/0011-recorder-lifetime.md) extends the recorder and package lifetimes. GTK manages consent and grants. C handles frame freshness, native audio and codec callbacks. Rust verifies input extents and paths, anchors stage directories and publishes open descriptors. See the [current matrix](research/phase_12/MATRIX.md).
