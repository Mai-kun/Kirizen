# Development roadmap

This sequence is revisable. [Requirements](REQUIREMENTS.md) determine scope. Implementation requires separate authorization. Each exit requires reviewed deliverables, actual test evidence, stated gaps and a decision to proceed. Preserve [performance objectives](PERFORMANCE.md) throughout. A missed objective requires analysis and owner review before any weakening.

## Stage gates

| Phase and objective | Depends on | Deliverable and exit gate | Performance and security evidence |
| --- | --- | --- | --- |
| 0 · Foundation and technical research | Owner brief and local inspection | Canonical docs, sources, decision backlog, inventory, experiment plan and sanitized review archive. Verify links, scope and repository state. Stop for owner review. | Separate targets from evidence. Check privacy policy, archive contents and secrets. |
| 1 · Minimal prototypes and performance validation | Explicit authorization and Phase 0 review | Execute [P1-A through F](TESTING.md). Provide raw evidence, shortlists and ADR proposals. Identify blockers before production work. | Validate actual visible readiness, idle costs and exit. Exercise denied sources, offline behavior and resource cleanup. |
| 2 · Capture core and image pipeline | Validated capture and representation decisions | Deliver approved source acquisition, coordinate and color handling, clipboard and export. Known fixtures round-trip and failures release resources. | Measure first valid frame, copy count, conversion, output latency and peak bytes. Test bounds, masking, paths and paste after exit. |
| 3 · Capture overlay and Windows integration | Phase 2 pixels and validated presentation and lifecycle choices | Expose selection, cancellation, supported shortcuts and both required modes. Check multi-monitor, mixed DPI, keyboard and conflict behavior. | Repeat end-to-end and idle trials across both modes. Verify no capture at rest, no residual Mode B process and safe session loss. |
| 4 · Annotation and editor | Accurate selection and output | Deliver a reviewed tool subset, contextual editing and full editor. Verify undo, output fidelity, keyboard navigation and both languages. | Track drag pacing, undo memory and cleanup. Exercise malformed files and redaction tests if offered. |
| 5 · Windows Snipping Tool parity assessment | Phases 2–4 and agreed reference versions | Compare offline still-image tasks and close agreed gaps. Record each result, explicit policy exclusions and remaining OCR or media work. Keep overall parity open until every agreed task passes. | Compare task latency on identical fixtures. Audit defaults, accessibility, clipboard exposure and optional storage. |
| 6 · Advanced ShareX-inspired offline functionality | Stable output and editor, approved priorities | Deliver selected local tools. Demonstrate each workflow independently with no network. Recheck OCR parity if included. | Measure on-demand load, accuracy, peak memory and idle isolation. Verify model provenance, retention and deletion. |
| 7 · Screen recording and multimedia | Validated capture, approved media and consent design | Produce playable local recordings. Test timing, cancellation, interruption and audio sync. Revisit outstanding parity items and publish remaining gaps. | Report drops, drift, sustained CPU/GPU, disk and memory. Verify indicators, permissions, codec rights and safe finalization. |
| 8 · Production readiness and release engineering | Reviewed feature scope and resolved release blockers | Validate portable executable, installer, upgrade and removal on the support matrix. Verify translations, accessibility, notices, reproducible inputs and recovery. | Re-run release baselines and blocked-network suite. Audit dependencies, signatures, update consent, tamper rejection and rollback. |
| Future · Linux | Separate owner scope and desktop-specific research | Validate compositor authorization, capture, shortcuts and packaging on named desktops before promising support. | Repeat latency, idle and privacy tests including refusal. |
| Future · ARM64 | Hardware, native dependencies and owner scope | Verify native builds, installer and feature equivalence on target hardware. | Remeasure memory and activation. Check ABI safety, signing and architecture-specific updates. |

## Proposed feature order

Start with frequent, short workflows. Defer expensive engines, sensitive persistence and difficult correctness cases until prerequisites exist. The table orders candidates within each area. The approved outcomes remain binding even where details need review.

| Area | First value | Follow-up | Higher cost or risk |
| --- | --- | --- | --- |
| Capture | Rectangular region, window, active monitor, all monitors | Repeat previous region after topology validation, user-requested delayed capture, cursor inclusion, magnifier and automatic window boundary detection with manual override | Freeform region needs precise masks. Scrolling capture needs seam validation, bounded memory and cancellation. |
| Editing and annotation | Contextual editing, pen, highlighter, eraser, crop, undo and redo | Arrows, lines, shapes, text, numbered markers, resize and non-destructive editing within a bounded session | Blur and pixelation are cosmetic. Irreversible redaction needs independent verification of every output. |
| Productivity | Configurable post-capture actions, automatic file naming | Optional local history with retention controls, color picker, screen ruler and pinned screenshots | Local OCR and QR-code tools require accuracy and parser tests. CLI and local automation require explicit permissions and bounded commands. |
| Recording | Region recording with local MP4 export candidate | Window recording, monitor recording, pause and resume, configurable quality and frame rate | System audio, microphone audio, hardware encoding and GIF export need consent, synchronization, fallback and resource tests. |

Use the [product comparison](research/PRODUCT_AND_QUALITY.md) to freeze an owner-reviewed parity checklist by Windows and app version. Exclude upload, online lookup, link shortening and all network-dependent productivity features. No external service may substitute for local processing.
