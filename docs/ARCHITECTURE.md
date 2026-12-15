# Architecture boundaries

[ADR 0001](adr/0001-product-boundaries.md) records the approved constraints. No implementation exists. The following describes behavior and ownership. Roles do not imply crates, threads, executables or a persistent service.

## Activation and lifetime

| Mode | Entry and idle | End of request |
| --- | --- | --- |
| A · required | Register available shortcuts, report conflicts, then block on OS events. Keep only the registration state, bounded dispatch settings and a way to reconfigure or quit. | Return to minimal idle after the last operation and window. Explicit quit unregisters and terminates all roles. |
| B · required | A user or supported OS launcher starts the executable for a request. With no Kirizen listener there is no Kirizen-owned global registration. | Complete or cancel requested operations, close windows, release resources and exit every owned process. No updater, tray helper or background history process remains. |
| C · research only | A future study could retain a graphics device or capture initialization state. No continuous idle capture, rendering or polling. | No implementation or adoption without end-to-end evidence, cost accounting and authorization. |

Keep UI engines, graphics devices, image codecs, OCR, recording, networking and general async runtimes out of the minimal listener unless a measured necessity is approved. No keyboard polling where messages suffice, no periodic keep-alive timers and no speculative preload. Check actual imports and allocations across activation and cleanup.

For Mode B evaluate direct launch and user-created shell shortcuts. For Mode A evaluate supported registration with visible failure and a user-selected alternative. Treat Print Screen and Windows-key conflicts as OS-dependent. Do not intercept reserved combinations or alter system associations silently. See [Windows behavior](research/WINDOWS_PLATFORM.md).

## One request

1. **Activation** validates a bounded action and snapshots the relevant settings. Define and test handling of a second activation while busy. Avoid unbounded queues or overlapping sessions by accident.
2. **Capture** owns the source, callbacks, frames and display geometry for this request. Bind pixels to a topology generation, signed physical bounds, orientation, stride, format, alpha and color information. Reject stale or incomplete data. Never present an old capture as a successful retry.
3. **Interaction** maps logical UI coordinates to captured pixels. Make correct imagery and input available together. Drive rendering by changes. Keep long decoding, copying, encoding and storage off the interactive path where needed, using bounded cancellable work.
4. **Editing and output** keep edits local and dispatch only configured actions. Track each result independently, including partial failure. Make an output self-contained before handing it to the OS. History, when enabled, is an explicit separate destination.
5. **Cleanup** stops new callbacks, cancels or drains work, waits for in-flight consumers safely, then releases frames, textures, device references, buffers, windows, handles and registrations at their owning scopes. Handle cancellation, partial initialization, device loss and normal exit with the same ownership discipline.

Track memory in bytes across all copies and in-flight frames. Check arithmetic before allocation. Bound outstanding work and release old buffers as soon as the last consumer finishes. Document observable errors and recovery. A denied capture ends safely. A display change invalidates affected geometry and resources before another selection.

## Engineering constraints

- Keep OS calls and unsafe Rust narrow. State validity, ownership, aliasing, thread affinity, callback lifetime and teardown invariants. No unwinding across foreign callbacks. Use scoped ownership and explicit handling for fallible finalization.
- Extract independent logic where useful today, for example rectangle clipping and checked pixel offsets. Avoid a hypothetical cross-platform layer. Linux work is deferred.
- Prefer direct calls and event-driven work. Require demonstrated need for runtimes, process boundaries, plug-ins, dependency injection frameworks, ECS or added dependencies. Record toolchain, versions, flags and inputs for reproduction.
- Follow the [security model](SECURITY.md). Optional updating has no role in capture readiness. Neither a dependency nor a distribution choice may create another network path.
- Compare complete paths under the [performance contract](PERFORMANCE.md). Win32, a single binary, and GPU processing each need evidence. The [open decisions](adr/README.md) identify how to choose.
