# Verification strategy and Phase 1 experiments

This is a plan. No prototype is authorized in Phase 0. [Performance](PERFORMANCE.md) defines event letters, measurement conditions, sampling, distributions and shortfall handling. Follow the [security model](SECURITY.md) for all fixtures and traces.

## Phase 1 prototype matrix

Use one external observer and small disposable experiments. First establish A. B, C and D can then share its timing conventions. Build E from surviving paths only. Use F to compare real lifetimes. Serialize builds and benchmark runs. Complexity estimates are relative and exclude obtaining hardware.

**Common prerequisites.** Record the release toolchain and environment. Use the local Windows 11 x64 system, standard account, offline synthetic desktop, known numbered frames with pixel rulers and color patches, and a quiet interval. Start with one 1080p output, then the dual-display negative-origin setup. Add the proposed Windows 10 floor, mixed DPI, rotation, HDR and multi-adapter systems as available. Mark missing fixtures as coverage gaps.

**Common output and gate.** Supply runnable instructions, binary identity, raw events, resource series, distributions, errors and a recommendation with uncertainty per candidate. Reject incorrect or unsafe paths for the affected use. A documented miss can complete an experiment without qualifying the candidate. Keep a decision open when evidence is inconclusive.

### P1-A · Minimal process startup · low complexity

- **Hypothesis and scope.** Launch and loader work may consume much of the cold budget before useful Rust work. Measure a minimal Windows-subsystem Rust `std` executable with no UI. No prototype dependencies.
- **Setup and method.** Use an already running launch harness, QPC and an ETW process trace. Mark A, P, I, ready signal and Z. Inspect imports, actual module loads, faults, file reads and memory. Separate fresh/warm, first boot and evidenced cold samples. Add a matched MSVC control only if needed to attribute costs.
- **Output and acceptance.** Produce an interval breakdown with startup distributions, observed combined OS/runtime cost and remaining time to each objective. Require matched process starts and exits, ordered events within uncertainty and measured observer overhead. Bound any unresolved runtime share.
- **Decision.** Choose the measurement baseline and whether startup needs deeper attribution before UI work.

### P1-B · Resident listener · low to medium complexity

- **Hypothesis and scope.** A blocking Rust `std` thread can deliver shortcuts within the listener budget. Requires A, an unused test chord and a controlled collision. Use RegisterHotKey and GetMessage with no graphics. Add a window only for demonstrated integration needs.
- **Method.** Measure registration cost, message delivery, rebind, held keys, cancellation and quit. Exercise a no-op activation in process and, if useful, as a fresh role of the same image. For worker tests split launch from dispatch and acknowledgment. Only compare bounded local IPC with direct dispatch if an existing peer needs requests. Test timeouts and invalid peers. Profile loaded modules, private pages, CPU and scheduler events in the idle protocol. Compare a separate listener binary only for import coupling. Test reduced runtime only if attribution identifies material removable cost.
- **Output and acceptance.** Report before/after idle series and hotkey outcomes. Require one dispatch per intended trigger, visible conflicts, safe unregister and no idle polling, capture or unnecessary wakeups. Flag every budget exceedance. Recheck with actual session work in F.
- **Decision.** Determine whether the listener is feasible, which topology merits testing and whether runtime work is justified.

### P1-C · Capture backends · high complexity

- **Hypothesis and scope.** Setup cost and source fidelity may favor different APIs. Requires A, the indexed scene and a controlled test window. Compare GDI BitBlt to a DIB, DXGI Desktop Duplication and Windows Graphics Capture (WGC) on the same visible SDR output. Test direct WGC window capture separately.
- **Method.** Hold cursor semantics, scene, pixel bounds and final destination constant. Time G, F, any readback or upload, conversion and Z separately. Record native-resource readiness as well as comparable CPU pixels. Compare static and moving scenes, then test occlusion, target close, output seams, device loss, denial and available extended fixtures. Record skew, format, peak RAM and GPU costs.
- **Output and acceptance.** Produce a per-source capability table with pixel diffs and failure traces. Require exact indexed geometry and deterministic SDR reference pixels on lossless paths. Declare conversion tolerances before color trials. Reject stale, clipped, contaminated or unauthorized frames. Require bounded waits and cleanup.
- **Decision.** Shortlist capture paths by source, including whether a fallback provides unique coverage and what transfers E must measure.

### P1-D · Rendering and overlay · medium to high complexity

- **Hypothesis and scope.** A CPU frozen-image overlay may reach usable input sooner, while a GPU path may improve drag pacing. Requires A and a synthetic frozen buffer independent of C. Compare an opaque borderless Win32 DIB window with D3D11/DXGI flip presentation and Direct2D/DirectWrite where needed.
- **Method.** Match pixels, selection, text, controls and DPI. Observe W, G, S, V and R. Probe the first drag and Escape, then script the same drag and measure displayed frame intervals, misses, CPU/GPU, memory and static presents. Test one and two outputs. Introduce composition only for a demonstrated layering need. Test one small toolkit panel only if controls, accessibility or maintenance justify it.
- **Output and acceptance.** Produce visibility evidence, input timing brackets, pacing distributions, bilingual text and keyboard/accessibility checks. Require accurate selection across seams, no flash of stale content, usable input, cancellation and no continuous redraw when still.
- **Decision.** Select the smallest credible overlay candidates for E. Keep the editor toolkit open.

### P1-E · End-to-end activation · high complexity

- **Hypothesis and scope.** Copy transitions and first presentation may dominate isolated API gains. Requires A, C and D, plus B for listener trials. Join one correct capture/overlay pair first. Add one challenger only if it tests a specific bottleneck.
- **Method.** Launch against a changing indexed desktop. Freeze prior to showing chrome, verify visible source IDs and exercise immediate drag, confirm and cancel in separate runs. Record H or A through R, C and Z, including all outputs and transfers. Compare static scenes, activation during a display change and repeated cleanup.
- **Output and acceptance.** Supply the critical path, visible frame proof, input bounds, peak resources and rate meeting both latency objectives per condition. Require valid frames, successful probes and clean cancellation. Report cold feasibility as unresolved without cold evidence.
- **Decision.** Identify the viable combinations and the first optimization worth testing. Avoid inferring end-to-end performance by adding independent medians.

### P1-F · Operating modes · medium complexity

- **Hypothesis and scope.** A minimal listener may improve activation enough without retaining graphics. Requires B and E. Compare direct and shell-triggered Mode B with Mode A using the same slice. Compare in-process dispatch and one justified worker choice if residual state or startup warrants it.
- **Method.** Alternate runs in matched cache groups. Time actual activation including process launch, any IPC, input readiness and last exit. Repeat success, cancel, busy, failure and worker crash. Inspect aggregate idle, peaks, GPU and handle trends. Validate no hidden descendants or scheduled relaunch.
- **Output and acceptance.** Supply a mode cost table. Require zero surviving processes for B and restored listener-only idle for A. Evaluate all applicable targets separately. If repeatable setup dominates, estimate the upper bound saved by pre-initialization, retained resources, wakeups and recovery costs from E. Request review before any Mode C implementation.
- **Decision.** Recommend process and executable topology, whether IPC is necessary and whether there is evidence for a separate Mode C study. Both required modes remain in scope.

## Ongoing test layers

| Layer | Checks and evidence |
| --- | --- |
| Pure logic | Table and property tests for negative coordinates, clipping, one-pixel seams, rotations, checked stride/size, alpha, undo and localized messages. Keep minimal synthetic regressions. |
| Native integration | Inject lost devices, session changes, stale callbacks, unsupported APIs, clipboard contention, permission errors, full disks, corrupted files/settings and repeated teardown. Track handles and late writes. |
| Desktop workflows | Use UI Automation where available and independent pixel references. Test keyboard-only, Narrator, visible focus, contrast, text scaling, both locales and layouts, motion/sound toggles, mixed refresh and DPI, remote sessions and physical displays. Verify paste after exit and reopen exports. |
| Adversarial | Fuzz bounded parsers and IPC if used. Test denied captures, history off, redaction twins, blocked egress and attempted network calls. Use isolated synthetic fixtures for update integrity and rollback. |
| Release | Test clean portable and installed paths, ordinary-user operation, offline resources, upgrade, interrupted install and removal. Repeat performance baselines on equivalent hardware. Document missing cases. |

For defects first preserve a failing reproduction where feasible. Record expected and observed behavior, versions and a minimal safe fixture. Verify the fix against the original failure and neighboring cases. Keep raw traces private and provide a sanitized summary.
