# Interaction design brief

## First launch

Open Settings for a skippable walkthrough. Reuse native controls and the existing scalable focus and accent treatment. Keep capture shortcuts independent. Show separate local storage and system clipboard explanations. Offer optional onboarding from General, a short tour, back navigation and a final summary. Preserve stored settings on dismissal. Explicitly label the current installation limit in both languages and require consent before saving unattended preference. [Release evidence](research/phase_13/MATRIX.md).

Design direction for UX-01, UX-02 and LANG-01. These are interaction proposals to test. Final layouts, logo, slogan, font family, colors and accent palette need owner review.

The [current controls](../README.md#capture-on-windows-11) are provisional. The initial Win32 overlay places a three-line hint on each monitor and shifts it away from a selection near the top. Show dimensions in source pixels. The fixed-size strip is composed offscreen before upload and moves only to an unobstructed edge. Its size, contrast and one-pixel selection edge still need wider accessibility and scaling review. A new drag replaces the selection. Settings use a native sidebar, scaled controls and a short optional active-section transition. High contrast takes precedence over user colors. Resize handles remain a proposal. Shift+arrows adjust the lower and right edges. F enables a white-matte freeform preview. Z toggles an offset pixel lens for rectangular selection. See [capture controls](../README.md#capture-on-windows-11).

## Clarity and balance

Express Japanese-inspired minimalism through measured spacing, alignment, legible hierarchy and useful empty space. The captured content carries the visual weight. Keep the primary action discoverable and secondary tools within reach. Avoid decorative motifs, low-contrast labels and hidden actions that trade usability for sparseness.

| Token family | Behavior to validate |
| --- | --- |
| Surface, text, muted, border, focus, selection, error | Semantic roles for light and dark themes. System mode tracks changes. Respect contrast themes and independently test configurable accents on arbitrary source pixels. Use outline, shape or text alongside color. |
| Type and icons | Distinguish labels, body, headings and numeric readout. Test Cyrillic coverage, scalable text, stable digit widths and local fallback. Consistent optical weight and simple silhouettes. Pair unfamiliar icons with names, tooltips and accessible actions. |
| Spacing and targets | Use a short logical spacing scale for related controls, groups and surfaces. Keep hit regions larger than fine visual marks. Allow longer translations, large text and keyboard focus rings. |
| Feedback | Specify normal, hover, pressed, selected, focused, disabled, busy and error states independently. Preserve context after errors. Reserve emphasis for the active tool and consequential actions. |

## From trigger to output

1. **Capture.** Show an accurate frozen scene without a blank transition. Indicate the active source and selection even over bright or patterned content. Enable pointer and keyboard selection immediately. Keep Escape predictable and cancellation free of output side effects.
2. **Precision.** Give corners and edges distinct resize handles with forgiving hit areas. Support moving and resizing by one physical pixel, with coordinates and size. Test a magnifier sampling actual source pixels, offset or flipped near edges so it never hides the target. An optional snap must allow manual override.
3. **Contextual annotation.** Keep tools close to the selection, reposition away from the working area and exclude chrome from the output. Preserve selection when changing tools. Make copy, save, open editor and undo discoverable. Explain partial success and retry only unfinished actions.
4. **Full editor.** Protect the work area as zoom changes. Show active tool and pending edits, separate view zoom from export size and make undo scope explicit. Distinguish redaction from cosmetic obscuring. For sensitive work offer an edit-first route before any copy or save.
5. **Settings.** Group activation, output, privacy, language and appearance by task. Explain shortcut conflicts, history location and effects of disabling storage. Show independent sound, motion and update-check controls. A preview must not publish a capture.
6. **Tray.** Where a tray is available in resident operation expose capture, settings, shortcuts and an unambiguous exit. Provide keyboard equivalents. On-demand use must not leave a tray process. Restore prior focus when appropriate after dismissal.

## One identity across desktops

Keep the same hierarchy, action names, keyboard routes and selection feedback on Windows 11 and Linux. Respect native decoration, window controls, focus and placement conventions. Use the desktop's theme and motion preferences where exposed. If system signals are missing, retain a readable fallback and explicit theme and motion controls. Test local font substitution, Cyrillic coverage, text metrics and wrapping before committing to typography.

- **Permission and source choice.** Identify the source being requested. Let the OS or portal own its permission dialog, indicators and focus. Never imitate a prompt. Resume only on grant, explain denial and make cancel return without hidden capture or saving. Keep the dialog in user-visible timing.
- **Selection.** On Windows 11 and X11 test available placement and focus behavior separately. Under Wayland, where a compositor cannot offer desktop-wide placement or exact source coordinates, test a keyboard-accessible crop of the granted image in a normal window. Display dimensions in source pixels. Avoid promising that a scaled stream maps one-to-one to panel pixels.
- **Scaling.** At fractional scale, transform the pointer once into source coordinates. Keep the selection anchored to image pixels as UI scale changes. Check one-pixel nudges, handle contrast and drag precision at output seams, on rotated images and when moving between displays.
- **Discovery.** Expose resident settings and quit through a keyboard-reachable application route even without a tray host. Distinguish desktop-configured launchers from unavailable global bindings. Explain temporary clipboard ownership before closing when paste may expire.

## Access and rendering checks

- Provide logical tab order, visible focus, keyboard access to handles and tools, clear confirmation and escape routes. Expose meaningful names, roles, state, dimensions and actions through Windows UI Automation or Linux AT-SPI where available. Avoid flooding Narrator or Orca as the pointer moves. Test without a mouse.
- Keep image coordinates in physical pixels and UI measurements in per-window logical units. Recompute sizes on DPI changes. Move across negative coordinates, seams and unequal scale factors without changing selected pixels. Reposition floating tools within available bounds.
- Translate whole messages, shortcuts, errors, help and accessible names together. Check English and Russian plurals, Cyrillic filenames, key layouts, font fallback and text expansion. Never fetch assets at runtime.
- Make transitions interruptible and input independent of visual completion. Respect OS reduced motion and user disablement. Replace motion with immediate state changes. Sound is independently controlled and asynchronous. Skip unnecessary initialization of disabled effects.
- Invalidate only changed areas or frames. Stop scheduling when static, hidden or finished. Verify the first click and cancellation during transitions, capture completion with sound unavailable, and zero ongoing presents at rest.

[Windows rendering](research/UI_RENDERING.md) and [cross-platform UI research](research/CROSS_PLATFORM_UI.md) cover implementation candidates. [Testing](TESTING.md) defines how to evaluate them.

## Implemented still-image editor

The left rail groups drawing tools, shapes and document operations. The top row keeps undo, redo, clockwise rotation, view controls and explicit outputs in stable positions. The second row changes with the active tool. Hex input, pixel dimensions and opacity use native fields. Tool names accompany original GDI line icons drawn in [toolbar.rs](../src/editor/toolbar.rs). Buttons use hover, active, focus and disabled styling. The window follows the theme and accent with system high-contrast overrides. The editor adds no animation. Optional system sound runs after output. Validate contrast, text expansion and reachability on small logical desktops before generalizing the 96 DPI results.

The canvas repaints on demand from document pixels. A drag is a preview until released. Escape abandons a pending gesture or requests close. Text uses a single-line Unicode field and the upper left placement point. The highlighter applies opacity once per covered pixel per stroke. Eraser restores source pixels mapped through existing transforms. Crop endpoints include the final pixel. Resize samples the nearest pixel center. Rotation advances clockwise by a quarter turn. Zoom and pan affect only the view.

[Keyboard controls](../README.md#edit-an-image) leave ordinary text editing in fields. Ctrl+S can finish a keyboard mark and save. Imported documents start clean, new captures start unsaved. A star in the title tracks unsaved work. Only a successful file save records a saved revision. Closing a dirty document asks before discarding it. Editing, hiding or erasing an annotation is never a secure redaction workflow.

## Phase 6 components

The Windows settings sidebar separates Files from Capture. The latter controls intent and location. Files contains naming, JPEG quality and storage consent. Section headings use a larger weight and size than field labels. Use Segoe UI and DPI-scaled logical units. Neutral backdrop, contrasting raised fields and a quieter secondary text color keep ink distinct from chrome. An accent bar identifies navigation. The primary action uses solid accent, the secondary action an outline. Use modest rounded silhouettes, compact rows and solid keyboard outlines even on selected controls. Native combo boxes retain their list, keyboard, Escape and focus behavior. Kirizen paints their face and items. Switches retain checkbox semantics. Standard text editing, selection, OS menus, common dialogs and scrolling remain native. System high contrast overrides custom colors. Reduced motion is independent of audio.

The editor groups original line glyphs under Draw, Shapes and Image. A 3-column rail, localized active-tool name, hover tips, seven palette dots, exact hex entry, contextual steppers and an explicit color dialog leave space for the document. Compact undo and redo controls share the output row. At 96 DPI, the canvas starts at (196,112) with a 32-pixel status strip. The status shows dimensions, view mode, percentage and undo storage. Hover and press change control surfaces, focus uses an outline, active tools use the accent, disabled actions recede. Transparency appears over checks. The checkerboard never enters the output.

Fit reserves a 16-pixel margin per side, follows client and DPI changes, and centers the image even during live sizing. Actual size uses one physical pixel per image pixel. Manual zoom anchors at the pointer or view center. Center shifts accumulate correctly during successive single-pixel resizes. View changes never append commands. Ignore empty layouts and repaint from the current committed pixels. The minimum client is 900 × 550 logical units. Keyboard review, assistive technology and larger DPI combinations remain distinct acceptance tasks. See the [synthetic editor](research/phase_6/ui/editor-dark.png) and [settings](research/phase_6/ui/settings-light.png).

## Native artwork and media controls

Render control artwork at final physical size. Integer GDI LineTo strokes, RoundRect curves and ellipse edges showed visible stair steps. The small original icon paths remain in logical units. The shared smooth module computes signed-distance coverage for the edge and inward stroke on bounded, temporary 32-bit DIBs. GdiAlphaBlend composites premultiplied BGRA over the local surface. Keep text in final-size native fonts, independent of geometry buffers. No scaled bitmap icons. Limit one temporary surface to 8 MiB. On allocation failure that primitive may be missing. Do not initialize any UI renderer during plain capture.

Prefer this for a handful of controls over adding Direct2D device-target recovery, DirectWrite layout integration or a GDI+ lifetime. Revisit for complex artwork, measured CPU cost or text shaping gaps. Preserve native keyboard, combo list and checkbox behavior, system high contrast and reduced motion. Show keyboard focus with a contrasting rounded inset stroke. Pressed surfaces, active accents and subdued disabled text remain distinguishable. Use the system palette for high contrast. Keep OS shell, menu and picker chrome native.

Expose History and files directly in navigation and History on the tray. OCR presents selectable text, separate selected and full-text commands and language buttons on a resizable themed surface. The recording form groups source, format, endpoint, volume, pointer, countdown and hotkeys. During capture it collapses into an always-on-top indicator with elapsed time and explicit controls. UI timers are limited to active operation. See the [native review](research/PHASE_7_REPORT.md) for DPI coverage and component exceptions.

## Candidate interaction corrections

F6 reveals the center of the image after a pan, or the pending keyboard mark’s endpoint. Keep the current scale and avoid changing the document on focus alone. The recording strip shows explicit off states for both audio sources. Live text distinguishes recent packets with signal, silence and missing data over a half-second interval. Pause hides stale levels. List order disambiguates duplicate endpoint names only for the current enumeration. Remember devices by exact identity and require a fresh microphone choice for each start. Preserve text and explicit error messages in both languages. Continue testing focus, clipping, reading order and scale with the [accessibility review](research/phase_8/ACCESSIBILITY.md).

## Experimental GTK desktop

Use GTK 3 controls with native labels and focus traversal, symbolic theme icons, Pango text and Cairo canvas drawing. Kirizen applies six-pixel corner radii, a two-pixel solid accent focus indicator on common controls, contrast-selected action text and a selected-tab underline. Defer to detected HighContrast themes. Follow the preferred dark variant where available. Application labels use English or Russian. Toolkit dialogs and icon availability depend on the host. Motion and output beep are independent preferences.

Fit responds to canvas allocation. Manual zoom and actual size preserve their distinct scale rules. Resizing reuses the committed preview. F6 focuses the canvas. A separate visible clipboard window explains ownership. Recording controls remain visible and may enter the frame. See [Linux controls](../linux/USAGE.md). Native fractional scaling, high contrast, screen readers and final visual quality still require desktop review.

## Recording interaction on Linux

The GTK recorder separates source and format, sound, and timing and shortcuts. Apply persists a profile without starting a capture. Changing format swaps rate, duration, output height and cursor preferences. GIF disables audio. A remembered input is distinct from the unchecked session permission. Starting requires an explicit file and source. Escape cancels the optional countdown. The recording panel shows active time, skipped slots, source signal status and the scope of the shortcuts. Keep it outside the selected area when possible. Full-screen capture can include the panel. Controls remain visible during finalization.

F6 exposes the editor canvas with a localized accessible name and keyboard instructions. Leaving the canvas cancels an unfinished gesture. Alt and system combinations remain available to the toolkit. Native scaling and assistive technology remain unqualified.
