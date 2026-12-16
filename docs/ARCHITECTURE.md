# Architecture boundaries

[ADR 0001](adr/0001-product-boundaries.md) sets product boundaries. [ADR 0002](adr/0002-platform-strategy.md) sets Windows-first delivery on Windows 11 and approves Linux on Wayland and X11. The [Phase 1.1 probes](../experiments/phase1/README.md) establish no production structure. The following describes behavior and ownership. Roles do not imply crates, threads, executables or a persistent service.

## Where platform differences matter

Validate Windows functionality before the full Linux port. During Windows design, check whether a proposed dependency or data structure assumes a global desktop, an HWND, synchronous consent, permanent shortcut ownership or persistent clipboard data. Keep those assumptions local to their actual use.

| Responsibility | Candidate for reuse | Keep close to the platform |
| --- | --- | --- |
| Source and image | Checked pixel access, crop, image processing, conversion rules, export intent | Source authorization, capture API, GPU import and synchronization, delivered format and color metadata |
| Interaction | Annotation data, editor operations, undo/redo, hit testing in image coordinates, localization | Window creation and placement, rendering and presentation, focus, accessibility, input and scale transforms |
| Workflow | Settings validation, post-capture order, action results, history policy, export encoders where justified | Lifecycle, shortcuts, clipboard ownership, filesystem locations and permissions, tray and autostart |
| Media and delivery | Requested output settings, cancellation and progress | Recording, audio capture, media clocks and device access, packaging and update installation |

These are responsibility boundaries only. Start with concrete Windows calls and test value transformations independently where useful. A real second implementation or measured need can justify extracting an interface later. Leave Cargo layout open. No placeholder Linux implementations, speculative traits or platform-wide framework. Evaluate the editor, overlay and listener separately under the [cross-platform study](research/CROSS_PLATFORM_ARCHITECTURE.md).

## Activation and lifetime

The Windows planning baseline is scoped to the visible SDR region workflow in [ADR 0003](adr/0003-visible-sdr.md), proposed for owner review. Use a single request worker with a detached GDI source DIB and a separate display buffer for the event-driven Win32 overlay. Direct activation runs that worker alone. Hotkey activation adds a minimal listener that launches one worker at a time and waits for completion. No image transport is needed. See [final qualification](research/PHASE_1_4_REPORT.md) for the limits of this evidence.

| Mode | Entry and idle | End of request |
| --- | --- | --- |
| A · required, subject to Linux capabilities | Register available shortcuts, report conflicts, then block on OS events. Keep only the registration state, bounded dispatch settings and a way to reconfigure or quit. | Return to minimal idle after the last operation and window. Report any retained clipboard payload separately and include it in total idle cost. Explicit quit unregisters and terminates all roles. |
| B · required | A user or supported OS launcher starts the executable for a request. With no Kirizen listener there is no Kirizen-owned global registration. | Complete or cancel requested operations, close windows, release resources and exit every owned process. No updater, tray helper or background history process remains. |
| C · research only | A future study could retain a graphics device or capture initialization state. No continuous idle capture, rendering or polling. | No implementation or adoption without end-to-end evidence, cost accounting and authorization. |

Keep UI engines, graphics devices, image codecs, OCR, recording, networking and general async runtimes out of the minimal listener unless a measured necessity is approved. No keyboard polling where messages suffice, no periodic keep-alive timers and no speculative preload. Check actual imports and allocations across activation and cleanup.

On Windows 11, evaluate direct launch and user-created shell shortcuts for Mode B. For Mode A evaluate supported registration with visible failure and a user-selected alternative. Treat Print Screen and Windows-key conflicts as OS-dependent. Do not intercept reserved combinations or alter system associations silently. See [Windows 11 behavior](research/WINDOWS_11_REVISION.md).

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
