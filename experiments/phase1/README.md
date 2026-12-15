# Windows startup and hotkey probes

Phase 1.1 contains two independent Windows-subsystem programs in one unpublished Rust package. They run separately. Neither starts the other. The observer uses 64-bit Windows CPython and its standard library. The [report](../../docs/research/PHASE_1_1_REPORT.md) records the host, runs and gaps. No production layout follows from these experiments.

## Build and check

Run from `experiments/phase1` on Windows 11 x86-64 with the MSVC Rust toolchain, Windows SDK, Rustfmt, Clippy and Python. Use the local [BuildMgr policy](../../AGENTS.md). Run setup separately. The following PowerShell sequence assumes the locked dependencies are cached. For an empty cache fetch just the locked dependencies with `cargo fetch --locked` first.

```powershell
$manager = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $manager run --agent codex cargo build --release --frozen --bins
& $manager run --agent codex cargo test --release --frozen --all-targets
& $manager run --agent codex cargo clippy --release --frozen --all-targets -- -D warnings
& $manager run --agent codex cargo build --release --frozen --bins --target-dir target/recheck
python -B -m unittest -v startup test_observer
python -B -m unittest -v test_evidence
& $manager status
```

Use the default Cargo release profile. The lockfile pins `windows-sys` and its link support. The bindings cover QPC, process and pipe functions, hotkeys and thread messages. There is no toolkit, async runtime, alternate allocator or custom entry point. Inspect both images with MSVC `dumpbin /headers /imports`. Compare both build directories before drawing conclusions about byte reproducibility.

## Run on a quiet interactive desktop

Wait for compilation and competing jobs to finish. Verify volumes with `Get-Partition -DriveLetter $systemDrive,$projectDrive` and `Get-PhysicalDisk`. The example uses an existing SSD for the observer's temporary directory and the project's HDD for `target`. Adjust for the actual host. Use a fresh output directory per run. Do not write over evidence.

```powershell
$run = New-Item -ItemType Directory -Path "target/run-$(New-Guid)"
$ssd = New-Item -ItemType Directory -Path (Join-Path $env:TEMP "kirizen-$(New-Guid)")
Copy-Item -LiteralPath target/release/startup.exe -Destination $ssd.FullName
python -B observer.py --out "$run/calibration.jsonl"
python -B startup.py --hdd target/release/startup.exe --ssd "$ssd/startup.exe" --pairs 30 --out "$run/startup.jsonl"
python -B listener.py --exe target/release/listener.exe --settle 0 --seconds 2 --out "$run/smoke.jsonl"
```

Check each exit code and inspect smoke results before continuing. For the finalist comparison repeat the startup command with `--pairs 120` and a new `paired.jsonl` output. Keep both runs separate. Use only a local, unlocked test session with unassigned F23 and F24, no remapping software or global macros on those keys, and no held keyboard modifiers. The driver sends those two registered virtual keys. It does not open a window or change system shortcut preferences. Do not interact with the keyboard during the short injection block. For the long run that block occurs after the first observation interval. If a collision or input restriction interferes, preserve the failure. Never disable a system protection to obtain a sample.

```powershell
python -B listener.py --exe target/release/listener.exe --settle 30 --seconds 300 --out "$run/listener.jsonl"
Get-ChildItem -LiteralPath $run.FullName -Filter '*.jsonl' | ForEach-Object {
    python -B analyze.py $_.FullName --out "$run/$($_.BaseName)-summary.json"
}
```

For the committed data, pass each `evidence/*.jsonl` separately to `python -B analyze.py`. Omitting `--out` prints the summary. Use `--out` only for a new derived file or an intentional regeneration. The offline `test_evidence` suite checks the recorded runs against the original sample schedule and summaries without injecting any input. Keep sensitive ETW traces, paths, unrelated processes and other machine-specific details out of shared results.

## What is timed

Each JSON line carries `kind`, `status`, `pid`, `created` (process creation FILETIME) and `freq` (QPC ticks/s). Use PID plus creation time for identity and the original process handle until exit. Timestamps from different clocks cannot be subtracted directly. For QPC intervals divide the tick difference by `freq`. Counts, byte fields and 100 ns CPU times are separate. See the [performance contract](../../docs/PERFORMANCE.md).

- **Startup.** `request` precedes Popen setup. `launch_start` and `launch_end` bracket CPython's Windows CreateProcess wrapper, including any wrapper overhead. `main` is the first child QPC sample after runtime startup. `ready` precedes a synchronous 24-byte write of main, PID and ready. `read_start` and `received` bracket the observer read. `exit` is the observer's confirmation. The child can run before launch returns. The time after ready includes pipe, reader and scheduling effects. Use `created` and `exit_filetime` for OS lifetime, in 100 ns units. The anchor triples bracket precise UTC with two QPC values. They cannot recover sub-tick precision from a coarse process timestamp.
- **Storage.** Verify identical SHA-256 before and after the batch. Hashing itself reads both images. Keep one prime per drive separate, alternate the first drive of each pair, then run one held diagnostic per drive. Only a diagnostic child waits on stdin after publishing readiness to permit external resource inspection. Idle and diagnostic costs stay out of primary startup timings. No claim of cold file reads follows from a fresh process.
- **Listener.** The observer receives a queue-ready message, measures initial state, binds F23, then measures registered state. A temporary observer reservation of F24 tests rollback. Four injected downs before one release test repeat suppression, then 30 single F24 taps test dispatch after rebinding. One hundred posted cycles each attempt one accepted and one busy action followed by cancellation. Posted messages skip keyboard routing. No action acquires pixels. The single busy flag holds no pending work.
- **Controls.** The Python driver posts only to its child thread and reads line replies. `trigger` precedes SendInput or posting, `submitted` is the return, `received` follows GetMessageW, `processed` follows the state change, and `observed` records the reply read. A reply is evidence of the no-op state change. It cannot prove physical input latency. Normal shutdown sends WM_QUIT, checks unregister and exit, then attempts to acquire the released binding. A kill-on-close job limits orphan risk if the observer disappears. These test messages are unsuitable for production IPC.

## Observation limits

The controller is measurement equipment. Each subject has one owned process. Inspect actual loaded modules in addition to imports. Resource samples bracket the cost of cross-process queries. The observer's loop and any timeouts run outside the listener. Two five-minute idle intervals use inclusive endpoints and a fresh 30-second settle each. No cache purging or memory trimming is allowed.

- [PSAPI EX2](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2) supplies private WS, total and peak WS, private and peak commit and faults. The observer requires a host with populated EX2 fields. Private commit and Private Bytes describe the same charge. The diagnostic samples use [working-set flags](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-psapi_working_set_block) and [mapping type](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualqueryex) to count nonshareable pages, including private copies of image pages. This cannot distinguish every heap, stack or runtime allocation. Snapshots are sequential.
- The x64 [system process information](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntquerysysteminformation) diagnostic relies on [native record layouts](https://raw.githubusercontent.com/winsiderss/systeminformer/master/phnt/include/ntexapi.h). Cross-check identity and sizes. Context switch deltas refer to live threads at each endpoint. Departing threads can invalidate comparisons. They cannot establish wakeup causes. [Process CPU times](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes) and cycle deltas are complementary. Read counters and faults do not identify hard faults or prove disk reads.
- Calibration records Python QPC-call spacing. The child timestamps bracket a different, smaller path. Report this distinction, measurement load and any missing traces. Never subtract a guessed observer cost. Nearest-rank small-sample p99 values are descriptive. A quiet synthetic listener cannot establish cleanup after actual capture.

Stop at P1-A and P1-B. No capture, overlay, Snipping Tool comparison, Linux experiment or production work is authorized here.
