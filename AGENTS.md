# Working on Kirizen

Build a fast native screenshot and productivity tool. Protect correctness, privacy and accessibility while optimizing user-visible latency and idle cost. Phase 13.1 retains a single sanitized development history. Keep old Git storage, local checkpoints, backups, revision maps and pre-scrub archives permanently outside publication. Verify all refs, reflogs, objects and release images before any tag or push. Never mirror-push. See [the audit](docs/research/PHASE_13_1_HISTORY.md). Phase 13.2 publishes only independently cleared assets from main. Preserve immutable release tags, DPAPI custody outside Git and the pinned public verifier. See [ADR 0013](docs/adr/0013-signed-delivery.md). Never sign a rehearsal with production keys. Keep Inno and AppImage gated separately. Preserve the [0.1.1 baseline](docs/research/release_0_1_1/VERIFICATION.md) and never reuse a prior host-test consent. Preserve historical private packages, MSI sources and evidence. Public GitHub publication requires privacy, licensing, authenticity and integrity clearance. Keep installation disabled on unqualified update routes. Windows remains primary. Native Linux qualification remains deferred. Use the same single managed build slot for WSL and Windows. Controlled low-level playback and isolated loopback are authorized. Automated recording uses only controlled synthetic inputs. Never sample a personal microphone or ambient audio. Preserve prior evidence. Use synthetic fixtures. Never replace a personal clipboard, change persistent integration or retain personal pixels during automated work.

For Windows integration keep ordinary and optional Print Screen registrations independent. Never overwrite Explorer settings or inject screenshot shortcuts on a personal desktop. Preserve OS associations. See [shortcut decisions](docs/WINDOWS_SHORTCUTS.md).

## Permanent coordination

Read and apply [SKILL.md](SKILL.md). The main agent alone orchestrates, owns shared interfaces and integration, and executes **all** builds, formatting, tests, verification, benchmarks, profiling, dependency setup and packaging. This applies even to lightweight checks, wrappers and indirect execution. Subagents may only inspect existing source and evidence, reason, edit assigned files and request checks. No onward delegation. Mark submissions execution-unverified until the main agent checks them. For substantial tasks map dependencies, set exclusive ownership, delegate independent work to actual specialists in dynamic waves (up to 20 when useful and supported), and integrate throughout. Report actual concurrency and any violations.

## Autonomous QA

Engineering owns functional checks, including native workflows, shortcuts, persistence, lifecycle and independent output decoding. Never substitute compilation, a successful API call or file existence for a verified result. Keep the capability matrix current. Reserve owner involvement for subjective review, consequential decisions, sensitive consent, unavoidable hardware coverage and final acceptance.

## Before editing

1. Read [README](README.md), [requirements](docs/REQUIREMENTS.md), [architecture](docs/ARCHITECTURE.md) and [ADRs](docs/adr/README.md), in order.
2. Check [performance](docs/PERFORMANCE.md), [security](docs/SECURITY.md), [testing](docs/TESTING.md) and the [current phase](docs/ROADMAP.md). Read [design](docs/DESIGN.md), relevant research and [contributing](docs/CONTRIBUTING.md) for the change.
3. Inspect Git status and surrounding files. Preserve unrelated work. Never use destructive Git operations without explicit approval. Stage only owned changes.
4. Follow the coordination workflow above. Assign a single writer per file and agree on interfaces before dependent edits.

## Engineering rules

- Validate Windows 11 first. Account for Linux Wayland and X11 capabilities now, including permissions and packaging. Keep compositor permissions and desktop capabilities explicit. Avoid speculative portability layers and require evidence before choosing shared or platform-specific technology.
- Prefer the smallest implementation meeting verified needs. Avoid speculative abstractions. Justify dependencies against a smaller alternative, including load cost, transitive footprint, maintenance, security and license.
- Measure before optimizing. Benchmark affected paths in release builds under the performance contract. Preserve comparable raw data. Never silently weaken a requirement or substitute a convenient metric.
- Minimize unsafe Rust. Document safety invariants at every unsafe block and public unsafe contract, including ownership, validity, threading and cleanup. Exercise failure paths.
- Reproduce defects before fixing where feasible. Add regression tests and run relevant unit, integration, manual and performance checks. Compilation alone never establishes success.
- Keep source, docs and Conventional Commits in English. Update English and Russian UI resources together and verify keyboard, scaling and accessibility behavior.
- Update the canonical document with each change. Record consequential decisions and evidence in ADRs. Report actual checks, assumptions, blockers, limitations and remaining risks. Never invent results.

## Local Windows resources

From the project directory run every heavy build and compilation-triggering test or package through
`%LOCALAPPDATA%/BuildMgr/buildmgr.exe run --agent codex PROGRAM ARG...`.
This includes Cargo build/check/test/clippy, Flutter builds/tests, Android Gradle, CMake builds, Ninja, MSBuild, native compilers and linkers. Run setup separately. Never nest managers. Delegates never run the launcher.

Use Balanced by default. Insert `--profile performance` before PROGRAM only on an explicit maximum-throughput request, with at most eight Cargo or native workers. The main agent is the only build owner. Keep one compilation outstanding, reuse incremental outputs and share results. Benchmark separately on a quiet machine with no competing builds.

When the FIFO is busy, add `--queue-timeout 3600` before PROGRAM on the first request. Let the launcher handle admission. Inspect the owner and logs only to diagnose a blocker. Never automatically retry timeouts or cancel others. Distinguish printed queue wait, resource admission and managed runtime including children. Label estimates and unknowns.

Leave Git, edits, inspection, routine shells, IDEs, language servers including rust-analyzer, development servers and remote commands outside BuildMgr. Run prebuilt benchmarks, desktop measurements, lightweight tests and workflow drivers directly. Manage compilation and heavy stress tests separately. Do not change global Rust, Cargo or OS settings without approval.
