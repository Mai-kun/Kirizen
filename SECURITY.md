# Security policy

## Reporting a vulnerability

**Keep vulnerability details private.** This includes unexpected capture,
disclosure of image or audio data, and suspected package tampering. Avoid
public issues, discussions and pull requests for these reports.

Kirizen has no designated private reporting address yet. If the repository
offers private vulnerability reporting under **Security**, use **Report a
vulnerability** there. Otherwise, request a private reporting channel from
the maintainer without disclosing the issue. Wait for a confirmed private
route before sharing details.

Include the affected version, package format, operating system, impact and
minimal steps using synthetic content. Exclude credentials, device identifiers,
personal paths, raw logs, crash dumps, settings, clipboard data and recordings
of real sessions.

## Release status and updates

Use the [release verification procedure](docs/DISTRIBUTION.md#trust). Windows executables lack Authenticode. The Ed25519 signature covers the update manifest including package hashes. Establish trust in the public key independently. Never ignore an OS warning, mismatched digest or verification error.

New Windows profiles check GitHub during interactive use. Choose manual mode in About and skip checks for offline operation. Automatic installation requires separate opt-in on eligible Portable copies. Installed Windows users launch verified Setup manually. See [trust and recovery](docs/adr/0013-signed-delivery.md).

## Protecting captures

- On Windows, starting a screenshot freezes all supported displays before
  you select a region. A window suggestion can include overlapping content.
  Keep sensitive material off screen.
- Copying exposes data to other applications. Clipboard managers and Linux
  screenshot portals can retain copies independently of Kirizen history.
- Local history is optional and can store originals before edits. Review each
  exported image separately. Blur and pixelation can expose details.
- Check playback and microphone choices before each recording. Failed recordings
  can leave sensitive incomplete files. Use private, unsynced folders.

See the [threat model](docs/SECURITY.md) for technical limits and checks.
