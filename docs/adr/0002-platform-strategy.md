# 0002 · Platform strategy and distribution

- Status — Accepted
- Date — 2026-12-16
- Supersedes the platform scope of [0001](0001-product-boundaries.md) and the original PL-01 and Linux portion of FUT-02.

## Context

The owner revised the platform baseline after Phase 0. Windows user sessions and Linux desktops can grant different access to capture sources, shortcut registration, clipboard ownership and window placement.

## Decision drivers

Responsive interaction, offline operation, practical parity, user control, broad Linux coverage and a manageable validation sequence.

## Considered alternatives

The earlier scope included Windows 10 and treated Linux as a future possibility. Implementing both platforms immediately would require two sets of integration tests before validating the core workflow. Designing exclusively around Win32 would embed assumptions about capture and input that may fail on Wayland.

## Decision

Target Windows 11 only on Windows and Linux under Wayland and X11, initially on x86-64. Validate Windows functionality first. Consider Linux constraints in decisions now and defer Linux production backends until the port is authorized. Require Windows portable executable and installer, and Linux AppImage and native executable. Defer ARM64 and Flatpak.

## Rationale

The order concentrates early measurement on the first implementation. Accounting for capability differences now lets future work reuse image and workflow logic without assuming that every desktop exposes the same data or permissions.

## Evidence

Owner's Phase 0.1 decisions, sections 3 and 11, reflected in [PL-01 through PL-04](../REQUIREMENTS.md). [Windows 11](../research/WINDOWS_11_REVISION.md) and [Linux](../research/LINUX_PLATFORM.md) research informs validation. No product measurements support a technology choice yet.

## Consequences

Remove Windows 10 release gates. Test Windows 11 builds and both Linux session types separately. Track parity gaps and user-visible permission costs. Keep offline, security and performance requirements intact. No common framework, crate layout, backend, OS build or distribution baseline is accepted here.

## Known limitations

Support varies by desktop service, compositor, distribution and version. Exact test coverage, installation paths and the Windows 11 minimum remain open.

## Revisit conditions

Revisit with owner approval if platform priorities change or capability and performance evidence calls the sequence into question.

## Related documents

[Architecture](../ARCHITECTURE.md) · [Roadmap](../ROADMAP.md) · [Decision backlog](README.md)
