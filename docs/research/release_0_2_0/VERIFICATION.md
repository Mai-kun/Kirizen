# Release verification

See the [checksum list](SHA256SUMS.txt), [signed catalog](update.json), [signature](update.json.sig) and [components](COMPONENTS.md). The catalog covers the four distribution packages. Setup uses the manual filename so the automatic installed route cannot select this migration.

The published v0.1.7 upgrade was interrupted at eight file boundaries. All four entry points refused to run during each interruption. Rerunning the same verified installer restored a consistent installation. Current-user tests covered startup enabled and disabled, hotkey ownership, profile and media preservation, repair and backed-up rollback. Non-admin maintenance removed the installed notification identity and preserved the portable one. Use the same privileges throughout. A mixed-privilege uninstall failed. Physical power loss remains untested.

All 301 listener samples met the 1 MiB private working set budget. Median was 588 KiB and peak was 632 KiB. Windows Explorer pasted both MP4 and GIF after worker exit with automatic saving enabled and disabled. The copies matched their file hashes and decoded. Linux checks used WSL and Xvfb. Native desktop and physical audio qualification remain open.
