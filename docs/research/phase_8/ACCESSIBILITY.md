# Settings and editor accessibility

Static review for [A6, E2 and E5](MATRIX.md). The [Phase 7 native controls](../phase_7/ui-final/visual.jsonl) cover Tab to Hints, opening a dropdown by pointer and keyboard, Escape and light and dark client renders. The [resize run](../phase_7/resize.jsonl) covers Fit, actual size and manual zoom. The earlier hardware coverage was 96 DPI. See the [candidate report](../PHASE_8_REPORT.md) for execution results on this build.

## Keyboard focus

[Settings](../../../src/bin/kirizen-settings.rs) routes Ctrl+Tab and Ctrl+Shift+Tab through seven sections, hides inactive controls and focuses the new section. The recorder is a separate Tab stop. Apply rebuilds translated controls and focuses Apply again. [System language](../../../src/locale.rs) selects Russian for a Russian Windows UI language and English otherwise. The catalog test covers keyed pairs. Inline labels and their fit still need inspection.

The [editor](../../../src/editor/mod.rs) delegates field editing and Tab to native controls. F6 previously chose the image center even when panning had moved it offscreen. Returning during a keyboard stroke could also move the crosshair away from the last point. F6 now reveals the pending endpoint or the image center using the [same panning rule as arrow keys](../../../src/editor/viewport.rs). The regression test covers viewport geometry.

For a native check, open a synthetic 4096 × 2048 PNG at actual size in a smaller window. Middle-drag until the center disappears. With a one-pixel Pen, press F6, Enter, Right, Tab, F6, Right, Enter. Expect the center to become visible and the second F6 to restore the endpoint. Decode a fresh PNG independently and compare with the original. Only x = 2048 through 2050 on row 1024 should change. Use a contrasting ink. Repeat with Escape before the second Enter and expect no changes.

## Open coverage

- Inspect UI Automation and Narrator output in both languages. The [toolbar](../../../src/editor/toolbar.rs) supplies native tool names but zoom buttons use only plus and minus signs. Active tool and fill use custom paint. Canvas coordinates and dimensions are painted text. Check announcements, focus return and whether the canvas outline can be mistaken for active focus after Tab.
- Move each window between differently scaled displays. Both handle DPI changes, but Settings has a fixed 746 × 504 logical client and the editor requests a 900 × 550 minimum. Check access to Apply, Save PNG and contextual fields on small work areas with larger text.
- Exercise both keyboard layouts, high contrast, system theme changes and reduced motion. The [palette and motion code](../../../src/theme.rs) queries system preferences. Native output, readability and independent sound behavior remain separate checks.
