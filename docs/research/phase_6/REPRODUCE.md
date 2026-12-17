# Reproduce Phase 6

Run from the repository root. Follow [AGENTS.md](../../../AGENTS.md) and [SKILL.md](../../../SKILL.md). The lead alone runs commands. Run each line separately and stop on failure. Use the existing locked cache and Balanced BuildMgr on Windows 11 x64. No global installation, registry edit, personal clipboard write, forced paging or live user application scrolling is required.

## Build and static gate

```powershell
$mgr = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
cargo fmt --check
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo clippy --frozen --release --all-targets --features timing -- -D warnings
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo test --frozen --release --features timing --all-targets -- --test-threads=1
```

Preserve the newly generated timing worker as target/timing6/kirizen.exe in an empty location before restoring ordinary releases. Do not overwrite control files. Use the test binary printed for **src/main.rs only** for the five ignored synthetic profiles. Never run all ignored integration tests. Use Python subprocess capture for the Windows subsystem harness. Use a fresh, absent fixture directory.

```python
from pathlib import Path
import os, subprocess
os.environ["KIRIZEN_CODEC_FIXTURE"] = str(Path("target/codec-replay").resolve())
result = subprocess.run([main_test_exe, "--ignored", "--nocapture", "--test-threads=1"],
                        capture_output=True, check=True, timeout=60)
print(result.stdout.decode())
```

```powershell
python -B tests/decode6.py target/codec-replay
& $mgr run --agent codex --queue-timeout 3600 --profile balanced cargo build --frozen --release --bins
python -B tests/imports6.py
```

Use the available ImageMagick 7 decoder on generated files only. The gradient test requires exact PNG/WebP and JPEG per-channel mean absolute error at most 4 and maximum 16. The sharp text fixture separately tests JPEG mean at most 4 and records its maximum. The OCR fixture needs installed English and Russian recognizers. Inspect exact-match flags separately.

## Native checks

Use a vacant, unlocked dual 1080p SDR desktop at 96 DPI, x=0 and −1920. Use x64 Python with NumPy. Keep Ctrl+Alt+F5 through F9 available. Close existing Kirizen instances yourself before starting. Never suppress fixture or idle checks. Use disposable profiles. Recorded controls in target/control31, target/control32 and target/control45 are local release copies validated against historical hashes where used. Do not replace absent originals with unverified binaries. Product smoke requires the earlier control inventory. The archive excludes target. Run sequentially with no concurrent compilation. Choose a new directory and fresh logs.

```powershell
$d = 'target/check6'
New-Item -ItemType Directory -Path $d
python -B tests/resize6.py "$d/resize.jsonl" --runs 3
python -B tests/visual6.py "$d/ui"
python -B tests/flow6.py "$d/flow.jsonl"
python -B tests/large6.py "$d/release.jsonl"
python -B tests/output6.py "$d/output.jsonl"
python -B tests/modes45.py "$d/modes.jsonl"
python -B tests/workflow45.py "$d/workflow.jsonl"
python -B tests/product.py settings "$d/menu.jsonl"
python -B tests/product.py smoke "$d/smoke.jsonl"
python -B tests/product.py lifecycle "$d/lifecycle.jsonl"
python -B tests/product.py routing "$d/routing.jsonl"
python -B tests/product.py hints "$d/hints.jsonl"
python -B tests/product.py repeat "$d/repeat.jsonl"
python -B tests/product.py recovery "$d/recovery.jsonl"
python -B tests/paired6.py $d
python -B tests/compare6.py 45 direct $d
python -B tests/compare6.py 45 resident $d
python -B tests/compare6.py 45 resources $d
python -B tests/compare6.py 45 timing $d
python -B tests/compare6.py 45 replay $d
```

Use 32to45 instead of 45 for the separate historical direct and resident comparison. The raw alias 32 means control and 45 means candidate. Use the header hashes to identify the images. Product scripts retain their own older field names. Tests that cover focus, pointer injection and native dialogs may briefly own the desktop. An interrupted synthetic process can require job cleanup. Retain the failed attempt and use another log for recovery.

## Replay the delivered evidence

Run `python -B tests/results6.py docs/research/phase_6` on Windows with the same Python prerequisites. This offline reader checks stored event ordering, process identities, fixture assertions, UI hashes, final binary identities, completion counts and nearest-rank distributions. It reads no clipboard or desktop. The [summary](summary.jsonl) is its recorded output. Raw results live here and in [final](final/flow.jsonl). Preliminary release runs precede the picker ownership correction. Historical failures stay outside successful comparisons. Do not treat replay as fresh native execution.
