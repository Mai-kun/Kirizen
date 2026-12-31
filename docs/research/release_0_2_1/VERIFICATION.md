# Release verification

[Signed catalog](update.json) · [Signature](update.json.sig) · [Checksums](SHA256SUMS.txt) · [Payload](manifest.json) · [Components](COMPONENTS.md)

Windows Sandbox checks covered upgrades from published 0.2.0 with startup on and off, interrupted replacement, locked files, reinstall, rollback with a backup and profile and media preservation. The separate offline update fixture verified cancellation, package rejection, retry and manual Setup delivery. Portable migration tests covered v0.1.7 and v0.2.0 with automatic and manual settings. A new Windows profile defaults to Stable with automatic discovery.

Settings was tested at 96 DPI, including placement, scrolling, both languages, light and dark themes. Registration was occupied in the test shell. The fallback was installed with consent. A successful physical press remains unverified.

The unchanged recorder produced 107,551 distinct frames from 107,995 decoded frames in 1800.117 seconds at 1920 × 1080 with cursor. The run was silent. Separate controlled WASAPI loopback runs stayed within 9 ms. A separate 30-minute synthetic audio test measured 49.3 ms peak offset. The unchanged listener measured 840 KiB median and 876 KiB peak private working set in 301 samples over five minutes. Linux checks used WSL and Xvfb.
