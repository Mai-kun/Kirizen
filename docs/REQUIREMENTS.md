# Product requirements

This is the product baseline. IDs remain stable when wording changes. Proposed and future scope in the [roadmap](ROADMAP.md) requires separate implementation authorization. Research cannot change this baseline.

## Approved

| ID | Owner requirement | Observable check |
| --- | --- | --- |
| ID-01 | Kirizen is a free, open-source native desktop application under [MIT](../LICENSE). Use `kirizen` for the repository, `kirizen.exe` for the main executable and `kirizen-` for Rust package names when multiple packages are justified. | Inspect release names, source and notices. |
| PL-01 | Windows 10 and 11, x86-64 first. Offer a portable executable and installer. Ordinary use requires no elevation. | Run both distributions under a standard account on each supported build. |
| PERF-01 | Performance has highest engineering priority. Respect the [targets and measurement boundaries](PERFORMANCE.md). | Supply release measurements, uncertainty and regressions for affected paths. |
| RUN-01 | Mode A provides a minimal resident event-driven listener and configurable global shortcuts. No continuous idle capture. Investigate Snipping Tool shortcuts and explain conflicts. | Exercise registration, conflict, remap, capture, cancel, cleanup and quit. |
| RUN-02 | Mode B runs on demand. After requested work ends and windows close, all Kirizen processes exit. | Verify externally, including workers and error cases. |
| CAP-01 | Capture a region, window, monitor or full desktop. Handle multiple monitors and mixed DPI. | Compare selected pixels to known targets across monitor edges. |
| IMG-01 | Annotate and edit images, export files and interoperate with the clipboard. | Reopen and paste results in independent applications. |
| FLOW-01 | Offer configurable post-capture actions including copy, save and open editor. Local screenshot history must be optional. | Verify independent actions, combinations, failures and disabled history. |
| UX-01 | Custom minimalist Japanese-inspired visual identity, light/dark/system themes, configurable accent, independent animation and sound settings, keyboard navigation, accessibility and reduced motion. | Run [interaction checks](DESIGN.md) in both languages and all three theme modes. |
| UX-02 | Responsive input without artificial waits. Animations never delay readiness or capture completion. | Compare the first usable frame and completion with effects on and off. |
| LANG-01 | English and Russian user interfaces. English source, engineering documentation and commit messages. | Check resource completeness, layout and repository changes. |
| PRIV-01 | All core functions work offline. Process images, OCR and recordings locally. Honor protected content, session isolation and OS security boundaries. | Block networking, inspect attempted connections and test denied sources. |
| NET-01 | Optional updates are the only application networking exception. Checks can be independently disabled. Verify authenticity and integrity before installing. Every installation requires explicit user confirmation. | Exercise disabled, offline, canceled, tampered, stale and authorized cases under the [threat model](SECURITY.md). |
| GOAL-01 | Reach Windows Snipping Tool parity as an intermediate milestone and pursue ShareX breadth within the offline policy. | Maintain an agreed, versioned comparison with exclusions and gaps. |

## Approved direction, deferred delivery

FUT-01 covers local OCR, advanced desktop productivity and screen recording. FUT-02 covers ARM64 and Linux. These directions do not approve specific backends, formats, combinations or schedules.

## Proposed capabilities

The [feature sequence](ROADMAP.md) breaks goals into candidates such as freeform selection, destructive redaction of output pixels, scrolling capture, pins, automation and audio sources. Approval of a workflow does not imply approval of every tool in it. Mode C is a research question only, conditional on measured benefit and owner review.

## Excluded

EX-01 excludes cloud processing, accounts, telemetry, analytics, automatic crash uploads, remote configuration, upload services, network-dependent productivity features, required connectivity and runtime downloads of UI assets. No substitute online path when a local component is unavailable. Neither updates nor integrations may transmit captures, OCR text, recordings or usage data.

## Open requirements

- Minimum Windows builds, supported editions, servicing policy, and behavior on remote, mixed HDR and unsupported displays.
- Versioned Snipping Tool comparison, including hardware-specific functionality and deferred multimedia. Document unavailable shortcut replacements as platform limitations.
- Defaults and limits for history retention, post-capture order, export collision handling, update scheduling and language fallback.
- Final logo, slogan, typeface, accent palette and screen layouts require owner review. Technical choices remain in the [decision backlog](adr/README.md).
