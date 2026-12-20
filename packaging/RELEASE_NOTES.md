# Kirizen 0.1.0 · Phase 8 local build

For private Windows 11 x64 evaluation only. Unsigned. No update service or automatic installation. Use a fresh folder and read [usage](USAGE.md) before launching.

- The recorder distinguishes absent packets and a silent signal, checks each selected source and the mix, and signals when it detects sound. A failed signal check withholds publication and can leave an incomplete file. A transient sound can satisfy the check. Continuous audibility and device-specific behavior still require verification.
- Cursor exclusion allows time for separate DXGI pointer metadata at startup. It can still refuse a source. The visible desktop is the recording source, including occluders.
- F6 reveals the editor's keyboard target after panning. A color picker session now checks for changed display topology.
- Existing history remains opt-in. Screenshots and recordings stay local. Keep sensitive outputs out of synchronized directories.
- This build adds release integrity checks and portable packaging. See [current qualification](../docs/research/PHASE_8_REPORT.md) for limitations before relying on the package. Keep incomplete media private.
