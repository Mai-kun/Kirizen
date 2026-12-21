# ADR 0013 · Per-format release gates and signed portable delivery

**Decision for v0.1.0 early access.** This supersedes the discovery-only boundary in [0012](0012-early-access.md). Windows portable and experimental Linux screenshot archives have distinct payload lists. Setup and AppImage have no enabled installer. Reconsider them only after a guest lifecycle test and runtime provenance review respectively.

## Trust and limits

The release authority signs exact UTF-8 update.json bytes with Ed25519 using OpenSSL. Verification uses ring and the pinned [SPKI](../../src/release-1.der). Its SHA-256 is `ab63755dd571e06f30eeeb31e3c9da6f1c1f74c643498d5378b46ef268f31047`. Check this fingerprint through a separately trusted channel on first install. Windows programs lack Authenticode. Respect SmartScreen and OS policy.

Only Settings uses system curl over HTTPS. Public GitHub Releases and redirects to its asset delivery service receive ordinary network metadata, including the client IP. No account or app telemetry. The fixed repository release list supplies version hints only. Resolve the early-access prerelease channel, exclude drafts, private 0.1.1 and 0.1.2, build metadata and versions at or below the running release. Fail closed on a full page of 100. Construct download URLs from the validated version and local format. Signed schema 1 binds project, channel, version, issuance, expiry within 180 days, artifact name, length, SHA-256 and exact member digests. Machine time must be accurate. A compromised host can suppress updates. This single-key policy has no online revocation service or independent freshness quorum.

Manual and notification modes require confirmation. Unattended mode requires opt-in and rechecks the saved preference. Settings starts no daemon. While downloading, use Check again to see bytes received or cancel. The compressed download stays in memory up to 32 MiB. Verify the signature and artifact again at installation. The narrow ZIP and tar.xz parsers enforce single regular members, known names and bounded expansion. Linux uses system xz with restricted arguments. No archive name becomes a destination path.

## Lifecycle

Use a private local directory. Shared process leases cover app use. A one-shot Windows Settings copy verifies its launching process, pipe and image before receiving an update, then waits briefly for the parent to exit. Exclusive acquisition must succeed before replacement. The portable marker stays in place. Linux checks the running inode against the installed launcher and declines root-owned installations. AppImage, full Linux recorder builds and Windows installed copies must remain separate. This protocol assumes a trustworthy installation and same-user environment. It cannot defend against a writer who can replace running binaries or the update trust anchor.

Stage sibling files, compare bytes and retain backups through commit. Replace the update entry point last. On ordinary failure roll back replaced files. Power loss may leave mixed versions or a recovery directory. Keep all data, close the application and reapply a verified complete package, preferably to a new directory. No automatic sweep of unknown files or abandoned backups. Only the listed payload names are reserved. Keep user documents outside them.

## Key custody

The release machine protects the private identity with current-user DPAPI and restricted ACLs. A separately protected recovery copy on another physical volume was verified by deriving the matching public key. Both still require the account's DPAPI credentials and master keys. Preserve an encrypted offline profile recovery backup under owner control before retiring that machine. Do not copy secret material to the project, CI, issues or release storage.

For recovery use the authorized profile to unlock the recovery copy, derive the public SPKI in memory and compare its fingerprint against a trusted offline reference before restoring restricted primary storage. For planned rotation, ship a bridge release authenticated by the existing key that pins its successor, announce both fingerprints independently and retire the old key after migration. On compromise or loss freeze updates, disclose the event and require independent verification and manual installation of a new trust root. A compromised key cannot authorize its own trustworthy recovery.
