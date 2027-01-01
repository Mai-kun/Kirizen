# Kirizen 0.2.2 · verification

[Signed catalog](update.json) · [Signature](update.json.sig) · [Checksums](SHA256SUMS.txt) · [Components](COMPONENTS.md)

Windows Sandbox checks covered installation over published 0.2.1, rollback with a profile backup, uninstall, interrupted replacement, locked files, startup and notification ownership, screenshots, editing and recording delivery. The release listener stayed within 1 MiB across 301 samples over five minutes in Sandbox. Workstation measurements stopped after 228 samples due to host load.

Isolated update tests used a disposable trust pin with the 0.2.1 client source and verified the stable packages on both channels. Linux checks used WSL and Xvfb. See [limitations and upgrade paths](RELEASE.md).
