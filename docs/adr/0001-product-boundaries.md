# 0001 · Product and runtime boundaries

- Status — Accepted. Platform scope **Superseded** by [ADR 0002](0002-platform-strategy.md). All other boundaries remain in force.
- Date — 2026-12-16

## Context

The owner commissioned a performance-first native capture utility named Kirizen. Screenshots can contain confidential material. Users need both instant access and control over idle resource use.

## Decision drivers

Responsiveness, local control, accessibility, ordinary-user operation and verifiable resource lifetimes.

## Considered alternatives

A resident-only design would prevent complete exit between requests. On-demand launch alone cannot supply an application-owned persistent registration. A network-backed workflow would lose functionality offline.

## Decision

Adopt the [owner requirements](../REQUIREMENTS.md) as the product boundary, including MIT distribution, Windows x86-64 first, both required modes, local processing, optional verified updates as the sole networking exception, English and Russian UI, and the [performance objectives](../PERFORMANCE.md).

## Rationale

The two modes let users choose how to activate capture. Keeping core work offline limits exposure and removes connectivity from the critical path.

## Evidence

Owner's Phase 0 brief, sections 1, 2, 7 through 10 and 12, transcribed in the linked baseline. Acceptance records direction only. There are no benchmark results.

## Consequences

Test both lifecycles and all required distributions with the network blocked. Verify the entire process set through shutdown. Check dependency behavior and redistribution terms.

## Known limitations

Shortcut availability depends on the OS. The support floor, technology stack, parity details and feasibility of timing and memory targets remain open.

## Revisit conditions

Revisit on an explicit change of owner direction or conflicting platform evidence. A measured shortfall requires review before any relaxation.

## Related documents

[Architecture](../ARCHITECTURE.md) · [Decision backlog](README.md) · [Security](../SECURITY.md)
