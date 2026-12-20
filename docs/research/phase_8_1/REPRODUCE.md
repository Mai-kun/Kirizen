# Windows 0.1.1 qualification procedure

Only the lead runs these commands. Use PowerShell from the checkout, a trusted existing toolchain, the root lock and cached crates. Use new empty paths for each run. Keep both the previous 0.1.0 artifacts and the original 0.1.1 references untouched. Do not copy any personal settings. Never execute commands or test images recovered from an untrusted log.

## Create and verify separately

~~~powershell
$py = python -B -c "import sys; print(sys.executable)"
$env:PYTHONUTF8='1'
$out = 'target/fresh81'
$log = "$out.log"
& "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe" run --agent codex --queue-timeout 3600 --profile balanced $py -B packaging/candidate.py all $out 2>&1 | Tee-Object -FilePath $log
if ($LASTEXITCODE) {throw 'gate stopped'}
~~~

The driver checks notices, formatting, strict Clippy for both feature sets, all release test targets with timing enabled and frozen release builds. It stages the ordinary binaries, builds ZIP and MSI and inspects the MSI cabinet and tables. Compare all seven stage digests with binaries and reviewed files, review the build log, then retain a trusted manifest independently. Newly built MSI identifiers and archive timestamps can change digests. Never substitute a rebuild for the reference when checking delivered files.

~~~powershell
$ref='docs/research/phase_8_1/manifest.json'
python -B packaging/candidate.py verify ../kirizen-phase-8-1-candidate-0.1.1 --distributed --reference $ref
python -B packaging/candidate.py verify target/rc81b --reference $ref
& "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe" run --agent codex --queue-timeout 3600 --profile balanced $py -B packaging/test_integrity.py target/rc81b --reference $ref
powershell.exe -NoProfile -NonInteractive -File tests/msiSyntax81.ps1
~~~

The second and third checks require the retained original stage. Test newly reviewed builds with their own independent references. Stop on any nonzero exit. Never run [installer transactions](../../../packaging/LIFECYCLE.md) on the development machine.

## Native checks on prebuilt binaries

Use the idle 96 DPI dual-SDR Windows fixture with the secondary left of primary, pinned English/Russian resources and available hotkeys. Require no existing Kirizen windows, no user input, no competing compiler, no personal data, no startup change and no clipboard publication. Run serially. Substitute $lib, $sdr, $rec and $reader with the exact paths reported in the managed log for the library, native_sdr, recorder unit harness and video7. Keep test media in a separate private, disposable directory. Review every error before proceeding.

~~~powershell
$d='target/new-evidence81'
New-Item -ItemType Directory -Path $d
python -B tests/profiles8.py $log $d
python -B tests/png8.py $log "$d/png.jsonl"
python -B tests/observe.py $lib $sdr "$d/sdr.jsonl"
# Functional alternative without timing replay
python -B tests/layered81.py $log "$d/layered.jsonl"
& $rec --ignored --exact file::tests::reject_redirect_even_to_original_file --nocapture
python -B tests/interruption8.py $log "$d/interruption.jsonl"
python -B tests/portable8.py "$out/kirizen-0.1.1-windows-x64-portable.zip" "$d/portable.jsonl"
python -B tests/preferences81.py "$d/preferences.jsonl"
python -B tests/controls7.py "$d/controls"
python -B tests/indicator7.py "$d/panel"
python -B tests/tray81.py "$d/tray.jsonl"
python -B tests/product.py settings "$d/settings.jsonl"
python -B tests/product.py smoke "$d/smoke.jsonl"
python -B tests/product.py lifecycle "$d/lifecycle.jsonl"
python -B tests/editor45.py "$d/editor-functional.jsonl" --functional
python -B tests/resize6.py "$d/resize.jsonl"
~~~

The functional layered and editor checks can run on a loaded desk. They verify output without scoring performance. Use the original timed checks only when compilation is absent. The symlink case requires an already authorized file symlink capability. Never change OS policy to obtain it. The tray fixture targets owned windows and uses a localized mnemonic. No physical shell click is implied. Profile contention opens and closes the clipboard without requesting or replacing contents. Never run all ignored tests together.

## Audio and frame identity

Use only a controlled non-default playback endpoint, with no possible personal sound, no competing streams and no active microphone. A session snapshot alone cannot establish that condition. Do not run loopback if uncertain. Inspect non-default session counts with metadata8.py --snapshot. The loop fixture checks session identity throughout playback, generates brief low-amplitude bursts and rejects unexpected energy before enqueue. Run the longer test only on success. Use a fresh private $tmp folder. Delete synthetic media after independent decoding. Retain sanitized numerical logs only.

~~~powershell
python -B tests/record7.py $rec $reader "$tmp/short.mp4" "640,360,30,4,loopback,auto,pause" "$d/media-audio.jsonl"
python -B tests/record7.py $rec $reader "$tmp/long.mp4" "640,360,30,30,loopback,auto,pause" "$d/media-audio.jsonl"
python -B tests/metadata8.py --snapshot
python -B tests/record7.py $rec $reader "$tmp/quiet.mp4" "640,360,30,3,quiet,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$tmp/software.mp4" "1920,1080,30,4,pattern,software" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$tmp/preview.gif" "320,180,10,3,pattern,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$tmp/dual.mp4" "3840,1080,30,4,fixture,auto,pointer" "$d/media.jsonl"
python -B tests/moving8.py $rec $reader "$tmp/motion.mp4" "1920,1080,30,4,fixture,auto,moving8" "$d/media.jsonl"
python -B tests/results7.py $d
~~~

For the two additional cursor cases, omit the final pointer argument for stationary testing or replace it with pointer-left for negative coordinates. Repeat the moving trial at 60 requested FPS with a different filename. The duration fixtures use 25 seconds at each requested rate. Treat runs under unrelated host activity as functional checks only. Keep the two 25-second rows in media-duration.jsonl. Expand only viable trials under manageable load. Inspect decoded markers, signal peaks, drift, drops, pause acknowledgement and the encoder identity. Synthetic PCM cases exercise encoding separately. The silent no-packet test runs in profiles8.py and must leave the final name absent.

## Latency and idle

Place the four verified [Phase 8 control binaries](../phase_8/imports.jsonl) privately under target/control8. Use the same observer and geometry. Labels 32 and 45 mean control and candidate. The timing builds are diagnostic only. Keep the 30-second settling intervals, 301 one-second observations on each side and 100 actual worker requests. Include the temporary presenter in the settings fixture memory accounting.

~~~powershell
python -B tests/compare7.py 8 direct $d
python -B tests/compare7.py 8 resident $d
python -B tests/compare7.py 8 timing $d
python -B tests/lifetime8.py dispatch "$d/dispatch.jsonl"
python -B tests/lifetime8.py idle "$d/idle.jsonl"
# Unscored loaded lifecycle alternative, same idle windows, sparse active requests
python -B tests/lifetime8.py stability "$d/stability.jsonl"
python -B tests/replay81.py docs/research/phase_8_1
python -B tests/results7.py docs/research/phase_8_1
~~~

Replay reports incomplete coverage with nonzero status when any scored suite is missing. Loaded stability remains separate from a scored idle run. The final two commands replay the shipped evidence. For a fresh run retain imports6.py rows for the four release files under imports.jsonl before replaying $d. The optional prior timing trace belongs under before/vs7-timing.jsonl.
