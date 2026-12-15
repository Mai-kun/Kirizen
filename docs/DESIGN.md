# Interaction design brief

Design direction for UX-01, UX-02 and LANG-01. These are interaction proposals to test. Final layouts, logo, slogan, font family, colors and accent palette need owner review.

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
6. **Tray.** In resident operation expose capture, settings, shortcuts and an unambiguous exit. Provide keyboard equivalents. On-demand use must not leave a tray process. Restore prior focus when appropriate after dismissal.

## Access and rendering checks

- Provide logical tab order, visible focus, keyboard access to handles and tools, clear confirmation and escape routes. Expose meaningful names, roles, state, dimensions and actions to UI Automation. Avoid flooding Narrator as the pointer moves. Test without a mouse.
- Keep image coordinates in physical pixels and UI measurements in per-window logical units. Recompute sizes on DPI changes. Move across negative coordinates, seams and unequal scale factors without changing selected pixels. Reposition floating tools within available bounds.
- Translate whole messages, shortcuts, errors, help and accessible names together. Check English and Russian plurals, Cyrillic filenames, key layouts, font fallback and text expansion. Never fetch assets at runtime.
- Make transitions interruptible and input independent of visual completion. Respect OS reduced motion and user disablement. Replace motion with immediate state changes. Sound is independently controlled and asynchronous. Skip unnecessary initialization of disabled effects.
- Invalidate only changed areas or frames. Stop scheduling when static, hidden or finished. Verify the first click and cancellation during transitions, capture completion with sound unavailable, and zero ongoing presents at rest.

[Rendering research](research/UI_RENDERING.md) covers implementation candidates. [Testing](TESTING.md) defines how to evaluate them.
