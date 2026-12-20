# 0009 · Private Windows candidate

**Proposed** for the Phase 8 implementation. This record leaves product support and public release approval open.

## Decision

Keep the four native executables and the existing process boundaries. Stage exactly the locked x64 builds, MIT license, dependency notices and instructions. The portable ZIP adds an empty marker for adjacent preferences. Use Windows Installer database tables, makecab and the Windows Installer COM API already present on the workstation. Installation targets the current user. Avoid executable installer custom actions, installed services and automatic startup. Use separate opt-in within Settings for sign-in startup. See [distribution](../DISTRIBUTION.md) for user data, upgrade and rollback.

Publish a local artifact inventory and SHA-256 digest file. Keep the candidate unsigned, private and network-independent. No updater runs. Introducing an updater depends on an authorized trust root, a verified release channel, recovery design and tests. Keep media support in the installed OS. Do not copy codecs or DLLs from the development machine.

## Alternatives and costs

A ZIP alone cannot register conventional uninstall and Start menu actions. A second packaging toolchain would add distribution and maintenance obligations. Using system MSI facilities instead makes component stability, install sequencing and repair semantics our responsibility. Table inspection and exact payload expansion catch packaging mistakes. Only native lifecycle tests on a disposable standard-user account can qualify installation.

The release process targets repeatable inputs. ZIP timestamps, package codes and native compiler results can change bytes. Same-version MSI builds share a product code. Distribute only distinct, monotonically increasing installed versions after qualification.

## Revisit

Reassess the tooling after installation, locked-process and rollback testing. Require support-matrix evidence, multimedia rights review, controlled signing and verified delivery before public distribution. A future Linux release needs its own packaging and trust decisions.

## Phase 8.1 amendment · Proposed

Create the manifest once in a fresh directory. Review payload and document digests against build inputs and retain the reference separately. Verification consumes the trusted copy, rejects aliases, checks exact membership and never refreshes checksums. Compare distributed bytes to the same reference even after repacking or relocation. Do not infer signing, update authority or a successful MSI transaction from matching digests. Require the [offline guest gate](../../packaging/LIFECYCLE.md) before installation claims.

The [0.1.2 hardening record](../research/FINAL_HARDENING_REPORT.md) keeps the 0.1.1 artifacts separate for rollback and upgrade testing. Review digests against independently retained references. Signing, release metadata and automatic update installation remain disabled pending owner-approved trust and recovery policy.
