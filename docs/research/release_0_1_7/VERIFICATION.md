# Kirizen 0.1.7 Windows release verification

The [signed catalog](update.json) authenticates both Windows downloads. The [assembly manifest](manifest.json) records the unsigned executables and their original payload hashes. The [checksum list](SHA256SUMS.txt) covers the downloads, catalog, signature and [license metadata](COMPONENTS.md).

## Scope

The verified Windows 11 x64 packages were reused byte for byte. The release build passed formatting, strict Clippy and 210 top-level tests. The 17-case Windows Sandbox run covered fresh per-user installation, migration over the public v0.1.6 installer, all eight Home actions, settings, shortcut delivery and removal. Each installed Start catalog contained one Kirizen application. The migration preserved settings, history, startup and a user-modified shortcut.

The pinned minimal listener registered on a hidden Windows desktop and settled for 30.001 seconds. All 301 private working set samples over 300.010 seconds met the 1,048,576-byte limit. The median was 843,776 bytes and the maximum was 884,736 bytes. The process exited normally. This series measures initial registered idle only.

## Delivery

The installer uses the manual filename specified in [ADR 0019](../../adr/0019-home.md) so legacy repair clients cannot discover it. The portable ZIP preserves the usual update route. See the [migration instructions](RELEASE.md). The experimental Linux archive and AppImage keep their [v0.1.6 catalog](../release_0_1_6/update.json). Native Linux desktop qualification remains pending.
