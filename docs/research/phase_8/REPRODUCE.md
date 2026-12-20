# Windows engineering gate · Phase 8

Run from the root as the sole execution owner under [AGENTS.md](../../../AGENTS.md). Use a new trusted local folder for every attempt. Keep the failed logs. Nothing here installs software, approves an update, opens a microphone or enables startup. No clipboard payload may be read or replaced. Functional clipboard checks are limited to construction, contention and routing under a lock. Never run all ignored integration profiles together.

## Local build

Use the configured Windows x64 toolchain, locked sources already in the Cargo cache and an existing Python 3.11+ with NumPy. Existing Windows Installer APIs, makecab and expand are required. Independent fixture decoding uses ImageMagick and Windows Media Foundation. No other managed job from this project may be outstanding.

```powershell
$env:PYTHONUTF8='1'
$mgr="$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
$out='target/fresh8'
$log='target/fresh8.log'
$d='target/evidence8'
New-Item -ItemType Directory -Path $d -ErrorAction Stop
$py = python -B -c "import sys; print(sys.executable)"
& $mgr run --agent codex --queue-timeout 3600 --profile balanced $py -B packaging/candidate.py all $out 2>&1 | Tee-Object -FilePath $log
if ($LASTEXITCODE) {throw 'Inspect gate diagnostics before proceeding'}
python -B packaging/candidate.py verify $out
```

Use PowerShell 7 with UTF-8 logs. The candidate driver checks the notice inventory, formatting, strict Clippy for default and timing features and all release test targets with timing enabled. It preserves diagnostic workers under target/timing8 and restores ordinary binaries before staging. MSI inspection uses read-only tables and compares expanded files. See [distribution](../../DISTRIBUTION.md) for separate installation and trust gates. Inspect the full graph with the locked Cargo manifest, lockfile and notices. Refresh the [RustSec snapshot](advisories.json) from a trusted source before distribution. Compare every locked version with each matching advisory's patched and unaffected ranges.

## Controlled native checks

Use a vacant, unlocked dual 1920 × 1080 SDR desktop, both at 96 DPI, secondary at −1920. Use only a trusted temporary directory, free default chords and no competing Kirizen windows. Keep compilation and measured runs separate. Stop on input or focus loss. Wait for 4 s of input inactivity between profiles. Each line is a separate check. Stop and diagnose a failure before relying on its outputs.

Set $lib, $sdr, $outputs, $rec and $reader to the exact paths reported in the managed log for src/lib.rs, native_sdr, outputs, kirizen-recorder tests and video7 respectively. The profiles driver reads those paths from the trusted log. Do not execute arbitrary logs.

```powershell
python -B tests/profiles8.py $log $d
python -B tests/interruption8.py $log "$d/interruption.jsonl"
python -B tests/png8.py $log "$d/png-functional.jsonl"
python -B tests/observe.py $lib $sdr "$d/sdr.jsonl"
python -B tests/portable8.py "$out/kirizen-0.1.0-windows-x64-portable.zip" "$d/portable.jsonl"
python -B tests/visual7.py "$d/ui"
python -B tests/output7.py "$d/output.jsonl"
python -B tests/output7.py "$d/dark.jsonl" --dark
python -B tests/history7.py "$d/history"
python -B tests/controls7.py "$d/controls"
python -B tests/indicator7.py "$d/panel"
python -B tests/flow6.py "$d/flow.jsonl"
python -B tests/modes45.py "$d/modes.jsonl"
python -B tests/editor45.py "$d/editor.jsonl"
python -B tests/resize6.py "$d/resize.jsonl"
foreach ($s in 'settings','smoke','routing','lifecycle','recovery') {
    python -B tests/product.py $s "$d/$s.jsonl"
    if ($LASTEXITCODE) {throw $s}
}
```

## Recording

The ordinary recorder has no fixture entry point. The prebuilt timing test uses the same engine, writer, mux and publication code. For loopback, use only a controlled non-default output with no other streams. It emits short low-level tones. Never use a microphone. Keep real endpoint media private, even for this fixture. A refusal is an unsuccessful attempt. Each specification is width, height, requested FPS, seconds, source, preference and optional controls. Use the exact scenarios in the evidence where supported.

```powershell
python -B tests/metadata8.py
python -B tests/record7.py $rec $reader "$d/loop.mp4" "640,360,30,3,loopback,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/pulse.mp4" "640,360,30,3,pattern,auto,pause" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/software.mp4" "1920,1080,30,4,pattern,software" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/preview.gif" "320,180,10,3,pattern,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/dual.mp4" "3840,1080,30,4,fixture,auto,pointer" "$d/media.jsonl"
python -B tests/moving8.py $rec $reader "$d/sixty.mp4" "1920,1080,60,4,fixture,auto,moving8" "$d/media.jsonl"
python -B tests/results7.py $d
```

A unique frame ID is the decoded 12-bit marker from a generated desktop update. DWM may skip submissions. Test-only frame verification incurs extra CPU time. Separate process-level GPU engine counters depend on driver attribution. Treat missing values as unavailable.

## Activation and lifecycle

These comparisons require the four exact [Phase 7 binaries](../phase_7/imports.jsonl) privately preserved under target/control7. The source archive deliberately excludes them. Run both orders if block sequencing or load could change a decision. A reverse-order replay needs the same --reverse option and its own folder.

```powershell
foreach ($s in 'direct','resident','resources','timing') {
    python -B tests/compare7.py 7 $s $d
    if ($LASTEXITCODE) {throw $s}
}
python -B tests/lifetime8.py dispatch "$d/dispatch.jsonl"
python -B tests/lifetime8.py idle "$d/idle.jsonl"
python -B tests/compare7.py 7 replay $d
python -B tests/replay8.py $d
```

Keep preflight failures and interruptions outside completed distributions. Never use partial samples to claim the full stable-idle gate. Check each test-owned process exit and the absence of remaining Kirizen processes. Store no personal pixels, device names, session identifiers or clipboard contents.
