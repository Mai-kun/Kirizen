# Threat model and privacy defaults

[PRIV-01, NET-01 and EX-01](REQUIREMENTS.md) are binding. The safeguards below are proposed design and test criteria. No controls have been implemented.

## Assets and trust boundaries

A frame may contain credentials, conversations, faces or information from a second monitor the user never meant to save. Treat cropped-away pixels, layers, previews, OCR, audio, paths, filenames, window titles, clipboard formats and diagnostic traces as sensitive. Protect update trust roots and the installed executable separately.

Consider malicious files and local clients, other clipboard readers, shared folders, compromised dependencies, network attackers and interrupted operations. The trusted path runs from OS-authorized capture to bounded in-memory editing to user-selected destinations. A user account or OS already under attacker control is outside the confidentiality guarantee. Backups, OS dumps and previously shared outputs may survive deletion.

## Proposed defaults

- Start with no history, recording, microphone, system audio, background capture, automatic file copies or update traffic. Let users choose actions explicitly, including an edit-first workflow. Keep ordinary use unprivileged.
- Keep pixels in memory until a chosen action requires persistence. Do not retain hidden originals, thumbnail caches, OCR indexes or crash attachments. Keep errors useful without pixels, user paths, document titles or recognized text.
- Bundle necessary resources locally. Exclude network listeners, remote inspection, analytics SDKs, telemetry, uploaders and automatic crash submission. Test with blocked networking and check for attempted traffic even when requests would fail.

## Failure cases and checks

| Boundary and threat | Required outcome for a candidate |
| --- | --- |
| Secure desktop, protected content, session switch or lost access | Preserve masks and OS indicators. Stop on denial, drop stale frames and revalidate the session. Never elevate or switch APIs to bypass restrictions. Verify with permitted synthetic fixtures. |
| Clipboard disclosure | Copy only on a configured action. Publish only finalized formats. Test [Windows history and sync exclusions](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats). Explain that other applications can still read content. Never erase a later clipboard owner's data. |
| Optional local history | No writes while disabled. If enabled use per-user permissions, explicit age/count/byte limits, visible location, clear and individual deletion. Prune on use, disclose that expiry cannot run while closed, and offer removal when disabling. Verify full disk, stale previews and failed deletion. |
| Exports and temporary files | Prefer direct in-memory conversion. For staging use exclusive creation, restrictive access, safe local directories, checked destination identity and same-volume publication where supported. Reject traversal, device names, network paths, unsafe reparse redirects and unintended overwrites. Clean partial files on cancellation and recover known leftovers after interruption. Never assume a synced folder is private. |
| Untrusted images or settings | Validate structure, dimensions, offsets, stride, frame count, decompressed bytes, metadata and arithmetic before use. Bound allocations, retries, queues and CPU time. Fuzz malformed and oversized inputs. Do not silently execute external handlers. |
| Native calls and unsafe Rust | Check return codes, lengths, handles, COM and thread affinity, aliasing, callback cancellation and allocator pairing. Ensure errors and panics cannot unwind into foreign code. Test partial initialization and teardown races. |
| IPC, only if justified | Avoid sensitive command lines. Use a fixed executable path, bounded versioned messages, timeouts, local-only peers and a restrictive logon/session ACL. Validate peer and action. Deny arbitrary code, paths and inherited handles. Test spoofing, replay, malformed data and stale peers. [Named pipe defaults](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights) are too broad. |
| Supply chain and installer | Review locked direct and transitive versions, build scripts, native DLL search paths, optional features, provenance, asset licenses and vulnerabilities. Verify artifact integrity, publisher and expected architecture. Test a read-only portable location, standard-user install, repair, interruption and removal. Protect signing keys outside the repository. |

## Irreversible redaction

Treat a mark as editable until the user commits a redacted output. Blur, pixelation and covering an editable original are unsafe for concealment. Conservatively replace all masked source samples and alpha before resampling or filtering could spread hidden values. Flatten into fresh storage. Strip layers, alternate frames, undo, hidden channels, thumbnails, text, paths and unapproved metadata. Apply the same rule to every export, clipboard format and stored preview. Warn about earlier copies and offer a way to discard the original.

Use two fixtures differing only under the mask. Verify identical released pixels, including transparent regions and boundaries after transforms. Inspect all streams and metadata for either secret. A failed check blocks a redaction claim. Automated detection can miss sensitive data. Require human review of coverage.

## Optional updates

The updater is the sole application network exception. Checks must have their own disable control, work independently of core launch and avoid identifiers or user content. With checking disabled, initiate no background update requests. An installation always requires explicit confirmation for the identified version.

Evaluate a pinned trust root, signed versioned metadata, expiry, key rotation and rollback defenses against [TUF 1.0.37](https://theupdateframework.github.io/specification/latest/). Bind version, architecture, expected publisher, length and digest to authenticated metadata. HTTPS alone cannot authenticate a compromised repository. Verify the staged bytes and publisher again before execution, defend against file substitution, and reject unsigned, stale, replayed, revoked, mismatched or unverifiable data. Avoid implicit network activity in certificate checks outside authorized updating.

Retain a verified last-known-good recovery path for failed installs while rejecting arbitrary downgrades offered by the network. Test key rollover, clock skew, rollback, cancellation, corrupt payload, power loss and loss of connectivity. If verification fails, preserve the current working application. Distribution and trust technology remain [open decisions](adr/README.md).
