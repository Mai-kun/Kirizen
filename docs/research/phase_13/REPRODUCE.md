# v0.1.0 local reproduction

Only the lead runs these checks. Use a clean, trusted local tree with locked inputs. The project requires one managed heavy job at a time across Windows and WSL. Use fresh output names on a rebuild. A new compilation may produce different bytes. Never rewrite a trusted reference during verification.

## Windows

Use x64 PowerShell, MSVC Rust, Python 3.11+ with NumPy, OpenSSL 3 from Git for Windows and the reviewed Inno Setup 7.1.1 toolchain. Verify the [compiler source and license](LICENSE_REVIEW.md). Set KIRIZEN_ISCC to the absolute ISCC.exe path if outside the local target/tools13/inno folder. The frozen gate needs its Cargo cache populated. Use the actual Python executable rather than the Windows Store alias.

```powershell
$py = python -B -c "import sys; print(sys.executable)"
$bm = "$env:LOCALAPPDATA/BuildMgr/buildmgr.exe"
& $bm run --agent codex --queue-timeout 3600 $py -B packaging/candidate.py all target/new13
& $bm run --agent codex --queue-timeout 3600 $py -B packaging/test_update.py -v
```

Retain the complete UTF-8 output of the first command for harness identification. Inspect new outputs before retaining an independent copy of the build manifest. For an original distributed set of exactly the two Windows packages plus manifest.json and SHA256SUMS.txt use the [retained Windows reference](manifest.json). For tampering tests use the matching staged directory with payload. Never use a manifest taken from the package under suspicion as an independent pin.

```powershell
$ref = 'docs/research/phase_13/manifest.json'
python -B packaging/candidate.py verify $distributed --reference $ref --distributed
& $bm run --agent codex --queue-timeout 3600 $py -B packaging/test_integrity.py $stage --reference $ref
& $bm run --agent codex --queue-timeout 3600 $py -B packaging/rehearse_update.py $onlyFourAssets $freshTestDestination
```

The last command makes a one-day local test catalog using a disposable key. No artifact is installed. No private key belongs in evidence. For an actual setup run use [the guest script](../../../packaging/test_setup.ps1) inside its designated disposable environment only. The optional lower-version test build must be independent of historical MSI packages.

## Native fixtures

Use the [Phase 12 workstation constraints and commands](../phase_12/REPRODUCE.md) with this build's release log and ZIP. Run sequentially. In particular reserve the dual-SDR fixture, avoid real shortcut or clipboard side effects and never force focus over owner activity. Run `python -B tests/register13.py` for temporary registrations only. Use `python -B tests/setup13.py target/new-wizard --consent` for disposable wizard checks and `python -B tests/hotkeys13.py target/new-keys.jsonl` for listener tests. The latter uses synthetic dispatch. Run `python -B tests/update13.py target/new-offline` with a fresh destination. The process-local loopback proxy refuses CONNECT without forwarding. Its short manual-mode observation bounds only that interval. Do not send Print Screen to the personal desktop. The private station tests require an isolated clipboard. For audio require an available, inactive non-default test endpoint, no unrelated playback and the controlled scene guards. Never activate a physical microphone.

## Experimental Linux

Use the same manager for WSL with the existing audit environment and no competing build. Under the managed command source linux/env.sh, set CARGO_NET_OFFLINE=true, then run `bash linux/build.sh gate` and the isolated ignored codec fixture from [Phase 12](../phase_12/REPRODUCE.md). Provide absolute reviewed APPIMAGETOOL and APPIMAGE_RUNTIME locations. Run `bash linux/package.sh "$CARGO_TARGET_DIR/release" "$fresh"` under management. Compare against a retained SHA256SUMS before testing a distributed set. Run `bash linux/check-package.sh "$CARGO_TARGET_DIR/release" "$fresh"`, then `bash linux/smoke.sh "$native" --screens "$freshScreens"` on the extracted native package with its isolated X server. For the synthetic double-scale view append `--setup-scale` with enough Xvfb screen space. This cannot qualify a native compositor.

## Publication boundary

Run `python -B packaging/audit_history.py` to count flagged objects. The count is a triage tool. Review identities, history, media provenance and license obligations individually. The local source-review export is a file allowlist for a potential separate public root. Resolve omitted documentation dependencies and independently review every included object before proposing a new repository. Never force-push the private tree.
