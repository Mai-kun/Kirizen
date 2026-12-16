# Kirizen · Experimental Windows region selection

Windows 11 x86-64, visible SDR desktop, standard user. No installation. This experiment freezes **all visible displays** into one local image. Review what is on screen before invoking it. No network, clipboard, history, file or editor output. A confirmed crop is checked against the frozen rows and discarded on exit. This is intentionally a selection and lifecycle test.

## Manual use

In PowerShell from the repository root, run one of these commands. Keep both executables in the same trusted local directory. The programs use the Windows GUI subsystem. No Python process or terminal window needs to stay open.

```powershell
# Mode B, one request
& .\experiments\region\target\release\region.exe

# Mode A, register two temporary shortcuts
& .\experiments\region\target\release\region-listener.exe
```

- In Mode A press **Ctrl+Alt+F8** to capture. Repeated triggers while busy are ignored. **Ctrl+Alt+F9** shuts down the listener and cancels outstanding work. If either binding is unavailable the listener reports a conflict and exits. No shortcuts are installed.
- Drag with the left mouse button in either direction. A click selects one pixel. Release to keep the selection, use arrow keys to move it one pixel, then press **Enter** to verify and finish. Press **Escape** to abandon a request. The label at the upper left indicates width and height in captured pixels.
- To inspect the worker's exit code from PowerShell, use `(Start-Process .\experiments\region\target\release\region.exe -PassThru -Wait).ExitCode`. Zero includes cancellation. Two indicates another session was active. One indicates failure such as denied activation or unsupported geometry.
- No separate emergency agent runs. If a global chord stops working, close the specific test processes through Task Manager. Do not start a second listener. Do not rely on this experiment for HDR, protected surfaces or isolated windows.

Optional owner check — invoke directly from a foreground shell, select across the seam in reverse, nudge and confirm. Repeat with Escape on the other display. In temporary resident mode try a second activation mid-drag, cancel and use the quit shortcut. Observe focus, any first-frame flash and any remaining processes.

## Build and offline verification

Run from `experiments/region`. Use the MSVC Rust toolchain, Windows SDK and cached locked crates. Fetch missing inputs separately via `cargo fetch --locked`. The [build policy](../../AGENTS.md) applies. Submit one finite command at a time.

```powershell
$manager = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $manager run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --bins
& $manager run --agent codex --queue-timeout 3600 --profile balanced cargo test --frozen --release --all-targets
& $manager run --agent codex --queue-timeout 3600 --profile balanced cargo clippy --frozen --release --all-targets -- -D warnings
python -B -m unittest -v test_region
python -B analyze_region.py
python -B audit.py --summary evidence/summary.json
```

The last command regenerates [summary.json](evidence/summary.json) using the existing nearest-rank code. [Independent review](evidence/REVIEW.md) and [report](../../docs/research/PHASE_1_3_REPORT.md) explain the scope. Offline replay can check recorded mismatches, geometry, event order and statistics. No image bytes are available for replay.

## Native runs

**These runs cover both displays and inject real input.** Use an unattended interactive desktop with no private content or notifications, no held keys, no competing applications taking focus and no competing compilation. The rig requires two adjacent, unrotated 1920 × 1080 SDR outputs with the secondary immediately left. Python x64 and NumPy are observer dependencies. The fixture and observer reuse the [component](../graphics/README.md) and [process](../phase1/README.md) packages without changing them.

```powershell
$python = python -B -c "import sys; print(sys.executable)"
$dir = New-Item -ItemType Directory -Path "target/run-$(New-Guid)"
& $manager status
& $manager run --agent codex --queue-timeout 3600 --profile balanced $python -B run.py base "$dir/base.jsonl"
```

Use the same invocation with a new output file per suite. Inspect rows even when the script exits successfully. Stop on denied access, unexpected input ownership or unexplained fixture errors. Do not automatically retry a partial batch. `--start N` resumes at sequence N in a fresh file.

| Suite | Purpose |
| --- | --- |
| base | Initial copied image and full background, layered and plain blits |
| screen --count 30 | Rotating baseline, optimized composition with copied source, then direct DIB |
| check | Native correctness, failure handling and no-argument request |
| storage --count 5 | Alternate identical primary image with a temporary copy under system TEMP |
| resident | Missing worker, chord collision, busy, forced worker exit and recovery |
| modes --count 30 | Alternate injected Mode A and direct process launch with a registered but uninvolved listener |
| shell | Launch the bare worker via ShellExecuteExW, then verify listener shutdown during a live selection |
| qualify | Two 30 s settles and five-minute observations around 100 real Mode A requests |
| pilot --count 10 | Alternate Snipping Tool and listener. Never confirm the reference selection. Requires compatible rectangular mode already set |

For a single finite benchmark invocation after correctness checks, `comparisons` takes an existing empty directory instead of a file and serializes screen, storage, modes, shell and pilot. The pilot has separate strata. Pairs 0–2 move immediately after pointer-down. Pairs 3–9 preposition the pointer and use three moves with a 12 ms nominal gap each. The dim-to-down offsets vary across pairs. All input is synthetic. The driver requires a matching foreground and hit test. It sends Escape before releasing the reference drag. Stop if dismissal is uncertain. No reference settings are changed.

## Interpretation

`--probe` enables a single result after teardown. No subject signals readiness before receiving input. Control flags only apply in probe mode. `--baseline` retains both full copies, `--copy` retains the frozen copy alone, `--plain` omits CAPTUREBLT, and `--layer` validates the synthetic layered popup. No image is transmitted between processes.

A row contains the external QPC frequency, launch or injection bracket, worker identity, first observed foreground, matching scan-line read, pointer injection and first changed edge read. The selectable rectangle uses local half-open pixels with the signed desktop origin subtracted once. Worker `result` carries internal QPC ticks through original-image verification. Read `visible` and `response` as upper bounds for the sampled states, including observer overhead. The reference pilot uses different probes for both subjects, including a held drag with restored source pixels in the interior. Do not mix it into the edge series.

The external fixture checks the entire desktop before dispatch. The worker's post-interaction probe derives the index from the top-left red channel and checks all other RGB samples and the crop against the pattern. External markers check the expected index independently. Ignore only reserved X. Source bytes never include the overlay. Diagnostic counters pause the observer while selection is active. Sequential listener and worker samples approximate concurrent usage. Null GPU fields mean unavailable. The listener and worker share a test-only stdout pipe in probe mode. Production IPC is undecided.

## Phase 1.4 qualification

Use the native precautions above. Confirm the prebuilt release hashes, a free pair of bindings, and an unattended synthetic desktop. Record Snipping Tool version and observable residency before starting. Use the same `$manager` and `$python` as above. Never overwrite the [reviewed evidence](qualification).

```powershell
Get-FileHash target/release/region*.exe
Get-AppxPackage Microsoft.ScreenSketch | Select-Object Name,Version
Get-Process SnippingTool -ErrorAction SilentlyContinue | Select-Object Name,MainWindowHandle
$dest = New-Item -ItemType Directory -Path "target/final-$(New-Guid)"
& $manager run --agent codex --queue-timeout 3600 --profile balanced $python -B run.py final14 $dest.FullName
python -B qualification/analyze.py $dest.FullName
$raw = Get-ChildItem -LiteralPath $dest.FullName -Filter '*.jsonl'
python -B audit.py $raw.FullName
```

For offline replay of the committed evidence run `python -B qualification/analyze.py` without arguments, then `python -B audit.py (Get-ChildItem qualification/*.jsonl).FullName`. See the [qualification report](../../docs/research/PHASE_1_4_REPORT.md) for interpretation. The [focused checks](../../docs/TESTING.md#phase-14-focused-checks) use four separate series. The optional `--qualification` flag selects these controls for a single suite. Preserve interrupted files and inspect any failure before a separate invocation. Only a strictly unmatched reference drag with confirmed dismissal may continue automatically.

Stop before Phase 2.
