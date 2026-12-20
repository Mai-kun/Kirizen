# Reproducing the private 0.1.2 checks

Only the lead runs these commands. Start at the repository root. Keep the workstation policy in [AGENTS.md](../../../AGENTS.md). Use fresh staging, profile and evidence directories. Never overwrite an earlier manifest. Do not use the test examples to install anything on the workstation.

## Windows

Use a fresh build location in place of target/phase12win when repeating. Follow the [candidate procedure](../phase_8_1/REPRODUCE.md) with version 0.1.2. In PowerShell set $bm to the configured buildmgr.exe path. Resolve the real interpreter first. The WindowsApps execution alias failed to launch inside the job. Save the complete combined candidate output as target/win12.log in UTF-8. Keep the original retained reference for the shipped files. A clean rebuild may have different bytes.

```powershell
$py = python -B -c "import sys; print(sys.executable)"
$ref = "docs/research/phase_12/manifest.json"
& $bm run --agent codex --queue-timeout 3600 $py -B packaging/candidate.py all target/phase12win
& $bm run --agent codex --queue-timeout 3600 $py -B packaging/test_integrity.py target/phase12win --reference $ref
python -B packaging/candidate.py verify ../kirizen-phase-12-private-0.1.2/windows --reference $ref --distributed
```

With a fresh folder $d and the trusted build log $log, use the prebuilt test runners. Require the unattended synthetic 3840 × 1080 fixture with secondary X = −1920 at 96 DPI, free hotkeys and no active Kirizen session. Do not force any preflight or use a personal clipboard. Run one command at a time.

```powershell
python -B tests/profiles8.py $log $d
python -B tests/png8.py $log "$d/png.jsonl"
python -B tests/layered81.py $log "$d/layered.jsonl"
python -B tests/portable8.py $zip "$d/portable.jsonl"
python -B tests/editor45.py "$d/editor.jsonl" --functional
python -B tests/visual7.py "$d/windows-ui"
python -B tests/indicator7.py "$d/panel"
python -B tests/interruption8.py $log "$d/interruption.jsonl"
& $rec --ignored --exact file::tests::reject_redirect_even_to_original_file --nocapture
```

Use the release timing test executables for kirizen-recorder and video7 recorded in that log as $rec and $reader. Use an empty disposable $tmp. Only perform the loopback fixtures with explicit controlled low-level playback authorization and an isolated non-default endpoint. Check session metadata first. Stop if unrelated activity is possible. Never select a microphone. The recorder checks source sessions, waveform and covered pixels. Discard local synthetic outputs after decoding. Test hardware is external to these instructions.

```powershell
python -B tests/metadata8.py --snapshot
python -B tests/moving8.py $rec $reader "$tmp/pair.mp4" "640,360,30,4,fixture,software,moving8,loopback,pause" "$d/media.jsonl"
python -B tests/moving8.py $rec $reader "$tmp/auto.mp4" "640,360,30,12,fixture,auto,moving8,loopback,pause" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$tmp/clip.gif" "320,180,10,3,pattern,auto" "$d/media.jsonl"
python -B tests/record7.py $rec $reader "$tmp/dual.mp4" "3840,1080,30,3,fixture,auto,pointer" "$d/media.jsonl"
```

For the bounded activation comparison verify the preserved 0.1.1 ZIP against its own trusted reference before extracting target/control81. Use tests/compare7.py with arguments 81, the suite name and a fresh output directory. Run direct, resident and timing serially without compilation, then replay on completed rows. Retain all deferrals separately. The timing build is diagnostic. Never infer presentation time from portable launch brackets.

## Experimental Linux

Use the approved WSL account, offline Cargo cache, [host facilities](../../../linux/DEPENDENCIES.md) and existing isolated SDK. Source linux/env.sh on the development host. Prefix each compilation and packaging step with the same manager and wsl.exe -u <build-user> --exec bash, through a local driver if required. Limit Cargo to two jobs. Do not run these in parallel with Windows jobs.

1. Run bash linux/build.sh gate. In a separate empty temporary directory set KIRIZEN_CODEC_FIXTURE to a nonexistent child and run cargo test --locked --release --lib -- --ignored --test-threads=1 through the manager. Inspect file, readelf -d, readelf --version-info and ldd on both local binaries.
2. Run bash linux/smoke.sh "$CARGO_TARGET_DIR/release" --screens target/fresh-ui on the prebuilt programs. Only the wrapper supplies the private Xvfb session and isolated home, D-Bus and dummy Pulse address. No user service or native compositor is required.
3. With the reviewed tool and runtime paths in APPIMAGETOOL and APPIMAGE_RUNTIME, manage bash linux/package.sh "$CARGO_TARGET_DIR/release" /fresh/absolute/folder. Retain the checksum file independently. Check the exact three regular files, reject symlinks, compare the adjacent list to the trusted copy, then use sha256sum --strict -c /trusted/path/SHA256SUMS from the distribution directory.
4. Only for a trusted local build use bash linux/check-package.sh "$CARGO_TARGET_DIR/release" /absolute/folder. Extract the tar archive privately and run bash linux/smoke.sh /absolute/extracted/folder --screens target/fresh-tar-ui. This checks the actual extracted recorder. The AppImage extraction tests do not establish native FUSE integration.
