# Snipping Tool and ShareX · Windows comparison 3

Extend [still-image comparison 2](../phase_6/PARITY.md) on the same task boundaries. The prior Snipping Tool 11.2609.15.0 inventory on build 26300 is a historical reference. No new reference benchmark or claim about the latest third-party releases. ShareX denotes requested local tasks only. See the [Phase 7 results](../PHASE_7_REPORT.md) for what ran on this host.

## Snipping Tool task coverage

| Task | Kirizen route | Evidence boundary and gap |
| --- | --- | --- |
| Still-image rectangle, one monitor and all | Drag, M, A | Visible SDR on a supported topology. Original activation objectives missed. |
| Window and freeform | W visible bounds, freehand contour | No hidden content reconstruction. Transparent PNG and opaque copy fallback retain their existing contract. |
| Delayed capture, editing and text | Existing delay, editor and offline OCR | OCR result supports resizing, selecting and copying text. No automatic extraction of sensitive fields. |
| Start, pause, resume, stop | Recorder region picker and compact controls | Elapsed media time excludes pauses. Separate console, one request. Measure dropped slots and decoded samples separately. |
| Recording audio | Playback and mic endpoint choices with gains | Synthetic AAC timing is a media-path test only. Independent physical source and device-loss checks still required. |
| Appearance and accessibility | Rounded controls, vector geometry, keyboard focus, light and dark client themes | Native display-scale coverage and assistive technology remain limited. |

## ShareX-inspired local workflows

| Task | Implementation | Limitation or exclusion |
| --- | --- | --- |
| History | Explicit settings and tray entry, retention, browse, edit, copy, export, delete and clear | Disabled by default. Local originals can survive redaction. No clipboard import. |
| Color, scrolling, annotations and file naming | Existing sampler, user-driven vertical joins, marks, UTC templates | No universal automated scrolling or scripting. Recording names start with sequence 001 and require a new explicit destination. |
| MP4 and GIF | Standalone visible-region, output or supported desktop recorder. H.264 and optional AAC, bounded silent GIF | No isolated windows. No arbitrary encoder arguments. No guaranteed hardware acceleration, sustained 60 FPS or transparent GIF. |
| Sharing and automation | User-selected local file or explicit clipboard operation where supported | Remote upload, telemetry, account integration and arbitrary command execution are excluded. |

Both the still-image and overall comparisons remain partial. Do not equate feature presence with reference speed, media fidelity or device compatibility.
