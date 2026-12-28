# Phase 1.2 · Isolated Windows graphics probes

Run only on a local interactive Windows 11 x86-64 test desktop. **Synthetic windows will temporarily obscure the display being measured.** Keep other windows and notifications out of the way. Do not enter sensitive data during a run. Do not launch the subjects directly. Neither subject persists or transmits pixels. See the [report](../../docs/research/PHASE_1_2_REPORT.md) and [independent review](evidence/REVIEW.md).

## Build

Use the MSVC Rust toolchain, Windows SDK, 64-bit CPython and NumPy. [Phase 1.1](../phase1/README.md) supplies the QPC observer, process accounting, job guard and nearest-rank statistics without any edits to that package. This standalone package uses the locked Windows bindings for COM, WinRT, GDI, D3D11 and DXGI. serde_json encodes diagnostic markers outside frame acquisition calls, with some cost between markers. No application framework or async executor.

From `experiments/graphics` run these PowerShell commands separately. Follow [BuildMgr](../../AGENTS.md). Use `--queue-timeout 3600` before `cargo` when busy. Frozen commands assume cached packages. For an empty cache fetch just the locked inputs first with `cargo fetch --locked`.

```powershell
$manager = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $manager run --agent codex cargo build --frozen --release --bins
& $manager run --agent codex cargo test --frozen --release --all-targets
& $manager run --agent codex cargo clippy --frozen --release --all-targets -- -D warnings
python -B -m unittest -v test_graphics
& $manager status
```

## Reproduce

Wait for the build slot and other compilation to clear. Observe CPU, GPU and disk use first. Use a standard account with normal security controls. Both captured and observed rectangles require visible synthetic coverage. Use unrotated SDR and a primary large enough for the 800 × 600 window at (180,160). The span fixture assumes an adjacent left display and equal heights. The two-output GPU readbacks require the recorded dual-1080p geometry. No settings are changed to create these conditions.

```powershell
$run = New-Item -ItemType Directory -Path "target/run-$(New-Guid)"
python -B run.py smoke "$run/smoke.jsonl"
```

Inspect each status. Stop on denied access, unexpected pixels or broken cleanup. Never use another capture API to evade restrictions. Once validated, use fresh files for independent series. The driver checks the local manager before batches. If interrupted, retain the partial file and resume with `--start N` in a new file, where N is the next sequence. Use `--only gdi` or other backend names for a focused check. No row is an instruction to retry automatically.

```powershell
$python = python -B -c "import sys; print(sys.executable)"
& $manager run --agent codex --queue-timeout 3600 --profile balanced $python -B run.py capture "$run/capture.jsonl" --count 30
& $manager run --agent codex --queue-timeout 3600 --profile balanced $python -B run.py overlay "$run/overlay.jsonl" --count 30
& $manager run --agent codex --queue-timeout 3600 --profile balanced $python -B run.py extended "$run/extended.jsonl"
```

For targeted regression checks use the same managed invocation with `pair` and `--count 5` for dual WGC, or `recovery` and `--count 3` for transitions, resize and closure. The controller checks for its manager parent or an empty queue. Each attempt is recorded before advancing, including failures. Inspect the records even when the controller returns zero.

Replay without displaying anything. Substitute a new run directory for `evidence` as needed. The audit uses only Python's standard library. It recalculates recorded identities, marker order, pixel verdicts, stride and geometry consistency, drag and exit checks. Retained counts permit auditing the decisions. The pixel data themselves are deliberately unavailable.

```powershell
$raw = (Get-ChildItem evidence -Filter '*.jsonl').FullName
python -B audit.py @raw
foreach ($path in $raw) { python -B summarize.py $path }
```

## Reading a row

Each JSONL file is a run. Use `seq` and `pair` within each file, `pid` plus `created` (FILETIME) for process identity, and `sha256` for image identity. `request` precedes Popen, `launched` follows it, `main` is the first child QPC sample. `exit` confirms termination. Take tick differences divided by `freq`. Do not subtract a FILETIME or CPU time from QPC. CPU and kernel counters and WGC frame time have 100 ns units. All aggregate times include scheduling. Separate holds, probes and exits from the work being compared.

- **Source.** `fixture.py` paints a square-cornered opaque HWND using a NumPy oracle. Within a frame B and G are the low bytes of x and y. R is index + floor(x/256) + 17 × floor(y/256), modulo 256. X is ignored. Every RGB sample must match exactly. A full desktop read checks the fixture before launch. The child independently compares all bytes of interest in Rust. Never record the pixels, clipboard, titles or unrelated PIDs.
- **P1-C.** `static` freezes one index. `change` advances it after setup and before acquisition, including before WGC StartCapture. This step test can expose stale first frames. It does not measure continuous video throughput. `available` marks acquire, `native` the usable API object or flushed DIB, `cpu` the completed tight CPU copy. Successful validation retrospectively qualifies those times. Native GPU readiness allows dependent commands and does not imply GPU completion. `copy_submitted` marks copy submission, blocking Map includes synchronization, `mapped` precedes the pitch-aware copy. No RGB conversion. `cleanup_end` follows backend teardown, `verified` follows comparison and final byte-buffer release. The diagnostic sample is taken after CPU copy and before teardown. Its cost is excluded from static timing series.
- **Window tests.** An unrelated occluder must be absent. The default owned popup must be absent. With explicit secondary inclusion the inner 80 × 120 pixels are expected and the outer 80 × 120 are clipped. Resize expects a new pool size and two valid frames. On close, score the Closed notification separately. After a two-second timeout the controller's destruction of the synthetic target plus a failed IsWindow check can establish closure alone. `inject_loss` inserts an HRESULT after a real acquisition and checks release. `pair` reads left then right serially and checks the concatenated CPU result. Skew includes sequential setup and cannot establish atomic exposure.
- **P1-D.** A separate frozen buffer drives both renderers. `ready` records preparation, window and submission events. The observer targets only the subject HWND with posted mouse and key messages. `fast` probes immediately on receipt. `visual` checks full initial pixels, then 24 visible drag steps, full final pixels and a one-pixel keyboard shift. `pace` sends 48 moves with acknowledgements and no intermediate pixel reads. Identical pointer-up must not draw. Escape triggers cleanup. Two counter requests around a 500 ms static wait check application presents.
- **Visibility.** `marker_start` and `marker` bracket a matching GDI desktop sample, `miss_start` the last negative sample when available. `check_start` and `check_end` bracket a separate full read, followed by independent NumPy comparison of every pixel including the bilingual label. These are observer upper bounds on reconstructible desktop content. They cannot establish first scanout, unobserved transient frames, physical input or refresh synchronization. Counts over 1.5 refresh periods describe long intervals only. GDI reads and pipe replies perturb pacing.
- **Resources.** PSAPI EX2 private WS, total WS, private commit, lifetime peaks, CPU, module basenames and native thread counts follow the [earlier observation limits](../phase1/README.md). Private commit is Private Bytes. GPU Process Memory PDH counters sum Dedicated and Shared Usage separately for the child PID while the original handle remains live. Null means unavailable. They do not measure shader utilization or DWM's cost. Host CPU is based on GetSystemTimes. GPU utilization, GPU memory in MiB and physical disk queue are spot checks. The controller, fixture and OS services are external costs. Avoid adding their aggregate usage to subject counters.

Stop after P1-C/D. The isolated probes do not compose capture with an overlay or determine a production backend.

## Synthetic recorder presenter

The private [motion example](examples/motion.rs) draws only generated pixels. Its DLL is loaded by the guarded [recording driver](../../tests/moving8.py) for the [source control](../../docs/PERFORMANCE.md#selection-and-source-controls). It is excluded from product builds. Keep native collection separately authorized and bound to the temporary desktop. Only the main agent may run the managed build and component test.
