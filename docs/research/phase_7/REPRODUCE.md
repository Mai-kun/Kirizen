# Phase 7 checks on Windows 11 x64

The lead runs each command once, serially, under [AGENTS.md](../../../AGENTS.md). Use a new local evidence directory each time. Do not mix compilation with native measurements. Keep discarded, failed and successful attempts distinct. Do not replace original control binaries with unverified rebuilds. Preserve the three Phase 6 images identified by [imports](../phase_6/imports.jsonl) in target/control6 before changing the build. Do not include them in source review archives.

## Build and integrated tests

```powershell
$mgr = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo clippy --frozen --release --all-targets --features timing -- -D warnings
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo test --frozen --release --features timing --all-targets -- --test-threads=1
```

Record the exact test harness paths printed by Cargo. Use $rec for the recorder **unit test** executable, $reader for video7, $unit for lib, $native for native_sdr and $outputs for outputs. Never pass --ignored to all packages. Use the [Phase 6 fixture procedure](../phase_6/REPRODUCE.md) for the five synthetic main.rs profiles, with an absent KIRIZEN_CODEC_FIXTURE directory. Restore ordinary release images before desktop testing.

```powershell
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --bins
$d='target/check7'
New-Item -ItemType Directory -Path $d
python -B tests/record7.py $rec $reader "$d/pulse.mp4" "640,360,30,3,pattern,auto,pause" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/software.mp4" "1920,1080,30,5,pattern,software" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/rate.mp4" "1920,1080,60,5,pattern,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/preview.gif" "320,180,10,3,pattern,auto" "$d/media.jsonl"
```

Pattern mode generates a moving line, one flash per second and PCM tone bursts for AAC. It bypasses desktop and audio sources. Only local synthetic files are appropriate for the test decoder. GIF requires the existing ImageMagick command. Check exit, dimensions, decoded timestamps and A/V event deltas. A provisional 100 ms fixture tolerance allows encoder priming and quantization. It does not establish a product synchronization guarantee.

## Vacant dual SDR desktop only

Use x64 Python, NumPy and the existing [desktop prerequisites](../phase_6/REPRODUCE.md). Both screens must be 1920 × 1080 at 96 DPI, with the secondary at −1920. Do not use the foreground if another person is interacting. No personal audio, microphone, system clipboard writes or startup changes. An interrupted attempt can require closing a job-owned synthetic worker. Use an existing local output folder and no concurrent Kirizen sessions. Run focused profiles separately. Do not force a denied clipboard station.

```powershell
python -B tests/record7.py $rec $reader "$d/index.mp4" "1920,1080,30,4,fixture,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/seam.mp4" "3840,1080,30,4,fixture,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/motion.mp4" "1920,1080,60,4,fixture,auto,moving" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/long.mp4" "640,360,30,30,pattern,auto,pause" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$d/pointer.mp4" "3840,1080,30,4,fixture,auto,pointer" "$d/media.jsonl"
python -B tests/results7.py $d
python -B tests/visual7.py "$d/clients"
python -B tests/output7.py "$d/output.jsonl"
python -B tests/output7.py "$d/dark.jsonl" --dark
python -B tests/history7.py "$d/browser"
python -B tests/controls7.py "$d/controls"
python -B tests/indicator7.py "$d/panel"
python -B tests/flow6.py "$d/flow.jsonl"
python -B tests/product.py settings "$d/settings.jsonl"
python -B tests/resize6.py "$d/resize.jsonl" --runs 1
python -B tests/observe.py $unit $native "$d/sdr.jsonl"
python -B tests/check_outputs.py $unit $outputs "$d/png.jsonl" --png-only
python -B tests/compare7.py 6 direct $d
python -B tests/compare7.py 6 resident $d
python -B tests/compare7.py 6 resources $d
python -B tests/compare7.py 6 replay $d
```

For one reverse-order follow-up, pass --reverse to both the resident command and its replay in a separate fresh directory.

The recording fixture checks changed frames before encoding. The pixel oracle allows the base red or its +32 motion variant at each coordinate. It does not enforce stripe position or prove freshness. The separate indicator test uses a strictly interior region of the synthetic desktop and a disposable file. Screenshots are captured from PID-checked native windows. The launcher and diagnostic timing programs remain separate. Run replay on each fresh directory containing trial headers. Control checks use the Phase 6 release inventory, which differs from the older comparison candidate hash. The optional pointer fixture moves the cursor within the owned foreground scene and restores its starting location. Comparison raw labels 32 and 45 stand for control and candidate, identified by SHA-256. Use nearest-rank distributions. Compare matched host load and equivalent end boundaries only. No physical scanout inference.
