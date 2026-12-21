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

The v0.1.0 early-access candidate is private and unsigned. There is no
publicly supported release yet. Treat any purported public download as
unverified. Do not execute a package whose origin you cannot establish.
An attacker could replace a file and its adjacent checksum together.
Compare SHA-256 against a reference obtained independently from a trusted
build. A match alone cannot identify the publisher.

Settings uses the system curl client to query GitHub for release information
when you request a check or open Settings with automatic checks enabled.
Keep the default manual policy and skip checks to stay offline. Treat release
notes as untrusted text. **Discovery never downloads or installs a package**,
even with the automatic installation preference selected. Publisher
authentication and installation safeguards still need qualification.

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
