# Threat model and privacy defaults

## Early-access exceptions and limits

[ADR 0012](adr/0012-early-access.md) supersedes previous blanket clipboard exclusion for image copies only on Windows and the earlier unconditional per-version confirmation rule. Strict defaults remain. See [ADR 0013](adr/0013-signed-delivery.md) for portable update trust and key recovery. Keep the original ancestry and the revision map offline. The [history amendment](research/PHASE_13_1_HISTORY.md) retains the development sequence in one sanitized branch. Inspect reachable and unreachable objects, reflogs, archive members and binary path strings separately. Never sign from an unattended local rehearsal. See the [privacy review](research/phase_13/PRIVACY.md).

[PRIV-01, NET-01 and EX-01](REQUIREMENTS.md) are binding. The [capture core](ARCHITECTURE.md#visible-sdr-library) operates only in memory. Callers must obtain explicit authorization for all visible displays before invoking capture. Honor OS masking. Black pixels alone establish neither protection nor denial. A failed request ends without fallback. Releasing memory makes no secure-erasure guarantee. The remaining safeguards are design and test criteria for later consumers.

## Explicit outputs

- Copy only the intended crop. By default Kirizen publishes the [Windows exclusion marker](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats#cloud-clipboard-and-clipboard-history-formats) before the image to request exclusion from clipboard history and device sync. Opt-in image copies use separate DWORD history and sync flags. Intersect snapshot and live permissions at copy time, failing private. Stop if marker publication fails. Other processes, clipboard managers and remote sessions may still access copied data. Do not clear the clipboard on exit or try to restore old content.
- Save only to an explicit absolute drive-local PNG in a trusted, existing directory. Reject UNC, device aliases, alternate streams, traversal, remote drives and reparse directories. Pin each directory without delete sharing while staging and publishing. Trust the drive mapping and directory permissions. Do not rely on these checks against a privileged adversary changing mounts. Synced or shared directories can expose the result.
- The staging file inherits the directory ACL and is opened without sharing. A pre-existing temporary name cannot be overwritten. Rename and failure cleanup target the same open handle. A crash or failed cleanup can leave a sensitive temporary file. No crash recovery, directory sweep, secure erasure or durability promise. Do not retry an uncertain clipboard handoff or create a file to compensate for a failed copy without an explicit request.

## Production activation

Direct launch, the configured shortcut and tray capture each authorize one visible full-desktop freeze for selection. Cancel on focus loss or topology invalidation. The worker holds its session-local instance guard through output. A pre-existing named object can cause denial of service. It grants no privileges. The listener trusts its own installation directory and starts only the regular, non-reparse sibling worker, recorder or settings UI by absolute path. The temporary menu reuses the listener image. Keep all four binaries in a directory under trusted control. Portable placement in a directory writable by unrelated users permits substitution.

Ctrl+C requests immediate transfer. Enter follows the configured action. Copy and save copies first. Canceling Save does not revoke a transfer. Subsequent clipboard access, sync, history suppression and persistence are outside Kirizen's control. Verify paste after exit only with a consenting owner or a suitable isolated session. Without a configured local folder, Ctrl+S loads the system dialog from System32 and requests [no recent-document link or probe file](https://learn.microsoft.com/en-us/windows/win32/api/commdlg/ns-commdlg-openfilenamew). Windows can remember shell navigation. The dialog does not enforce the exporter's destination policy. Use a trusted local folder and avoid synchronized locations. Canceling a dialog does not undo a previous failed clipboard operation.

## Preferences and Windows integration

- Trust the local user profile and binary directory. A writable portable settings directory can redirect future saves or change the Enter action. The UTF-8 preferences, interrupted stages and backups may contain a private path. Keep them out of source control and reports. The local exporter checks the directory again for every save.
- No path, command line or image travels in the [listener protocol](../src/integration.rs). Settings checks the endpoint PID and process image. Same-session messages are not proof of user identity. Another process at the same integrity level may spoof input or interrupt listening. Require explicit selection confirmation for output. No elevation.
- Never infer consent to logon startup from a file or IPC command. Require a separate confirmed Settings change or the explicit startup task during fresh per-user setup to create the quoted Run entry. Per-user uninstall checks an exact match. Check identity before modifying or removing it. Avoid startup from removable or untrusted installations. No registry writes on the owner’s profile. The optional startup test requires a disposable guest. Other editors of the Run key can race access.
- Success notices contain no pixels, clipboard text or paths. The optional system chime respects Windows sound configuration. Windows services, shell dialogs and third-party applications have privacy behavior outside Kirizen's control.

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

## Linux session and storage boundaries

Apply the same privacy policy to AppImage and native executable. Neither format alone establishes isolation. Test as a regular user with networking blocked.

- **Permissions.** Follow the [portal security model](https://flatpak.github.io/xdg-desktop-portal/docs/security-model.html). Request the narrowest source, honor refusal and revocation, release descriptors and close requests and streams on every exit. Avoid retaining restore tokens by default. Never use Xwayland or direct capture to evade a denial. Treat an X11 session as a different trust environment. Explicit user intent still governs acquisition.
- **Portal outputs.** A [Screenshot result](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) may reference a file created outside Kirizen. Validate a local URI and access rights before reading. Reject network locations and unexpected file types. Measure persistence after cancellation and exit. Disclose unavoidable external copies before use. Do not silently import them into history or delete files without ownership.
- **Storage.** Follow [XDG Base Directory](https://specifications.freedesktop.org/basedir/latest/) for settings, persistent user data and transient session objects. Disregard relative base paths. For optional history propose dedicated user-owned directories (0700) and private files (0600) from creation. Keep history out of shared caches. For sensitive staging use verified private directories, exclusive creation and no symlink following. Validate ownership and safe replacement. Fail safely on insecure permissions, missing runtime storage or full disk.
- **Clipboard.** An external manager may retain contents after exit. Explain exposure, publish only chosen formats, and test with and without a manager. If data cannot survive Mode B exit, report the limitation and offer a deliberate export. Do not start a persistent owner or create a history file to simulate transfer.
- **IPC.** For [D-Bus](https://dbus.freedesktop.org/doc/dbus-specification.html) correlate the actual sender, request path and session. Discard stale responses on restart. If a private [Unix socket](https://man7.org/linux/man-pages/man7/unix.7.html) is justified, use a protected runtime directory and validate peer credentials. Same-user identity alone cannot authorize arbitrary actions. Bound payloads and descriptor counts. Close unexpected descriptors.

## Irreversible redaction

Treat a mark as editable until the user commits a redacted output. Blur, pixelation and covering an editable original are unsafe for concealment. Conservatively replace all masked source samples and alpha before resampling or filtering could spread hidden values. Flatten into fresh storage. Strip layers, alternate frames, undo, hidden channels, thumbnails, text, paths and unapproved metadata. Apply the same rule to every export, clipboard format and stored preview. Warn about earlier copies and offer a way to discard the original.

Use two fixtures differing only under the mask. Verify identical released pixels, including transparent regions and boundaries after transforms. Inspect all streams and metadata for either secret. A failed check blocks a redaction claim. Automated detection can miss sensitive data. Require human review of coverage.

## Optional updates

The updater is the sole application network exception. Checks must have their own disable control, work independently of core launch and avoid identifiers or user content. With checking disabled, initiate no background update requests. Require per-version confirmation unless the user has explicitly opted in to unattended installation. Only the Windows portable and experimental Linux still-image package layouts have installation paths.

Evaluate a pinned trust root, signed versioned metadata, expiry, key rotation and rollback defenses against [TUF 1.0.37](https://theupdateframework.github.io/specification/latest/). Bind version, architecture, expected publisher, length and digest to authenticated metadata. HTTPS alone cannot authenticate a compromised repository. Verify the staged bytes and publisher again before execution, defend against file substitution, and reject unsigned, stale, replayed, revoked, mismatched or unverifiable data. Avoid implicit network activity in certificate checks outside authorized updating.

### Distribution-specific verification

| Artifact | Proposed trust and installation checks |
| --- | --- |
| Windows 11 portable or installer | Bind expected publisher to the release. Where using [WinVerifyTrust](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust), accept only zero for the intended action. Verify final files, avoid untrusted DLL locations, and test per-user upgrade and repair. |
| Linux AppImage | Verify signed release metadata and the complete file with an independently trusted verifier before execution. [Displaying an embedded AppImage signature](https://docs.appimage.org/packaging-guide/optional/signatures.html) cannot validate it. Test replacement of a user-owned image at a trusted path, interrupted replacement and rollback. |
| Linux native executable | Verify exact binary and any companion libraries and resources. Inspect ELF dependency and search paths, permissions and ownership. Limit replacement to a confirmed user-managed location. Do not overwrite system-managed files or request elevation for ordinary use. |

Audit bundled and host-provided components separately, including AppImage runtime, transitive libraries, codecs, fonts and local models. Record provenance, versions, notices and security maintenance responsibilities. Test offline verification, wrong architecture, signature failure and post-verification substitution for each delivery path. Installation and rollback mechanics may differ while the consent and authenticity requirements remain identical.

Retain a verified last-known-good recovery path for failed installs while rejecting arbitrary downgrades offered by the network. Test key rollover, clock skew, rollback, cancellation, corrupt payload, power loss and loss of connectivity. If verification fails, preserve the current working application. Distribution and trust technology remain [open decisions](adr/README.md).

## Explicit editing and capture suggestions

[Import](../src/input.rs) accepts an explicit local PNG on an ordinary drive. Pin parent directories, reject reparse points, offline and recall attributes and limit input to 96 MiB. Check the decoded layout before allocating. Reject animation and unsupported, truncated or malformed input reported by the decoder. Ignore profiles and text. Reduce 16-bit samples to the high byte and retain straight alpha where present. Saving can lose hidden color, precision and metadata. No automatic reopen, recent-image database, recovery image, clipboard relay or temporary screenshot transport. The file picker and OS can have their own activity records.

Treat window bounds and [repeat messages](../src/previous.rs) as untrusted hints. Check the installation peer before exchanging bounded coordinates. A window class, a PID or a topology hash cannot authenticate a message sender. Validate bounds against the current source, preview actual visible pixels and require confirmation. Clear repeat state with the listener. Delay, lens and window suggestions never relax source checks. Inspect occlusion before sharing.

Original pixels remain recoverable in the live document and history. Undo can reveal annotations or covered content. Neither freeform masking nor any drawing tool is certified redaction. Exports contain committed RGB or RGBA samples with no document log. Each worker releases its own objects on close. Memory caps do not secure swap, crash dumps, external readers or pasted data.

## Offline output boundaries

Redact has a single release path. Drag a rectangle in image space, cover a margin and confirm a **new PNG**. A fresh opaque raster substitutes black throughout the rectangle and composites the remainder on white. The writer receives only that buffer. It emits no document, masks, metadata or alternative frames. Undo any active blur or mosaic operations first because neighboring samples can disclose protected content. While the tool is active, ordinary output and OCR commands cannot publish the source. Switching tools resumes normal document access. Inspect the released file. No guarantee covers content outside the selected rectangle, earlier transformations or duplicates, the source, live undo, previous history entries, clipboard managers, swap, filesystem recovery or forensic deletion.

Local history defaults off. Enabling it explicitly authorizes saving original selections before editing or a possibly canceled output. The private directory beside preferences inherits filesystem permissions, including in portable mode. Avoid shared, portable or synced locations unless those exposures are intended. Disabling storage leaves entries readable. Use Open history to delete or clear. Pruning happens only on enabled use. Interrupted stages may require manual removal. The per-directory marker, file identity, reparse and single-link checks mitigate accidental deletion. They cannot establish confidentiality or integrity against someone with directory write access.

Only explicitly requested Windows OCR receives local image data. Recognized text stays in the worker until dismissed or explicitly copied. Color and text publication request the same OS exclusion as images. Visible scroll capture can include overlays and unrelated content that appears during acquisition. Keep the target unobstructed. Only scroll trusted material and review the result. Kirizen does not automate other applications, suppress consent or change security settings.

## Local recording consent

The console enumerates devices on demand. Only explicit start with a selected endpoint permits that source. Review device selection before subsequent recordings. A playback mix can contain other applications, conversations and notifications. The indicator requests capture exclusion. Do not rely on that request for secrecy. Other Kirizen windows are ordinary visible content. No isolated windows, automated microphone testing or automatic fallback across devices. A failure during recording can leave sensitive incomplete media. The controller does not scan for or upload files.

Use private, non-synced local folders with trusted writers. Pin directories, create an exclusive stage and finalize before a no-replace handle rename. GIF retains its handle. MP4 denies rename through finalization and retains a metadata handle across writer close. Before publication compare the live volume and 128-bit file identity to the exclusive handle used for rename. Reject unsupported identity, links and redirected files. This detects a replacement but cannot prevent in-place modification by a writer with access. Keep recorder.ini private. It can name endpoints and preselect playback. Each start consumes a fresh microphone choice. See the [privacy review](research/phase_8_1/PRIVACY.md). Disk exhaustion, crashes and failures can leave incomplete files even without a useful first frame. No forensic deletion promise. See [ADR 0008](adr/0008-recorder.md) for release review.

## Candidate safeguards

[Distribution](DISTRIBUTION.md) covers trusted installation locations, integrity checks, authenticity and recovery. Unsigned local packages require independent provenance. No private signing credentials or online updater ship. The [candidate security audit](research/phase_8/SECURITY_REVIEW.md) identifies current controls and remaining risks.

Never verify audio on personal streams. The dedicated loopback fixture excludes default render devices, rejects competing active sessions, checks each short PCM block for its low-level test tone and pins the same device across resume. Session snapshots cannot guarantee isolation. Run only on a controlled quiet endpoint. Keep endpoint identities and captured media out of shared evidence. Recording failures, including failed source checks and final name collisions, can leave sensitive incomplete stages. Treat them like successful recordings for access control purposes.

## Experimental Linux implementation limits

Use a trusted account, desktop session and local output directories. A local pathname can refer to a remote mount. X11 clients trust their server. Wayland capture requires portal authorization and never retries on the XWayland root. A portal can leave an original PNG even when application history is disabled. A clipboard manager or another consumer can retain data. No Windows-equivalent history exclusion is guaranteed. History, when explicitly enabled, may include pre-edit originals. Masked export protects only covered output pixels.

The C front ends and Rust ABI are one trust boundary. Keep geometry, lifetime and length checks on both sides. Selections, clipboard and document access stay on the UI thread. The recording thread uses exact requested source names and requires explicit microphone selection and confirmation. A local audio service may itself route devices remotely. Interrupted stages can remain sensitive. Publication via the open inode prevents replacing an existing target. Parent-directory changes and cleanup races require trusted storage. Never infer authenticity from hashes packaged beside unsigned artifacts. See the [review](research/phase_9_11/REVIEW.md) and [runtime and redistribution limits](../linux/DEPENDENCIES.md).

## Phase 12 boundaries

The Linux bridge borrows span-checked inputs and invalidates pixel views at mutation or destruction. Never hold those views across GTK reentry. A clipboard provider retains its own payload. File traversal pins local directory descriptors with no-follow opens. Creation and cleanup use a pinned parent. Publication uses the live stage descriptor and rejects existing destinations and extra hard links. Cleanup still has a check/unlink interval. Use private directories and cooperating writers. A nonempty failed recording may contain sensitive data. Portal-created files and clipboard-manager copies remain outside Kirizen history.

The recorder stores endpoint names, never consent. Pulse checks the requested source role, index and stereo mapping. Stop is sampled during setup and before uncork. A device operation already dispatched can complete before teardown. The panel warns about lost shortcut grants. Evidence and release trust limits are in the [security review](research/phase_12/REVIEW.md) and [distribution assessment](research/phase_12/DISTRIBUTION.md).
