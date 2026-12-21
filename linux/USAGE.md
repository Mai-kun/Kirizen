# Kirizen 0.1.0 for Linux x86-64

**Private, unsigned experimental build.** Native desktop qualification is pending. Use a trusted local folder and an ordinary desktop account. Both formats use host libraries and services. See [dependencies](DEPENDENCIES.md). Keep sensitive content out of view during capture.

## Launch

Extract the native archive and keep `kirizen` and `kirizen-recorder` together. From that directory, run `./kirizen --settings`. For the AppImage, make the file executable and use its path in place of `./kirizen`. If FUSE mounting is unavailable, try `--appimage-extract-and-run` before the application arguments or use the native archive.

| Command | Action |
| --- | --- |
| `./kirizen --diagnose` | Inspect available facilities. Actual permissions and runtime support can differ. |
| `./kirizen` | Request a screenshot. Drag to select. Escape cancels. Enter uses the configured action. |
| `./kirizen --open` | Choose a PNG to edit. |
| `./kirizen --history` | Browse local history. Storage is off by default. |
| `./kirizen --listen` | Start the optional listener. The default capture binding is Ctrl+Shift+F8. |
| `./kirizen --quit` | Ask the listener to exit. Ctrl+Shift+F9 requests the same when registered. |
| `./kirizen --record` | Open recording controls. Review sources, cursor, audio and destination before starting. |

Use Ctrl+S to save, Ctrl+C to copy and Ctrl+E to edit a selection. P samples a color, F toggles freeform and O opens offline OCR. Wayland capture and shortcuts depend on desktop authorization. The compositor may choose or restrict the available sources and shortcuts. Clipboard data may become unavailable after exit.

Use A for all available pixels or M and W for X11 monitor and visible-window suggestions. Arrows move a rectangle, Shift+arrows adjust edges, Z toggles magnification. R reuses a rectangular selection within an X11 listener session if geometry still matches. S adds manually scrolled X11 views inside one unobscured target. In the editor use F6 for canvas focus, Ctrl+0 for Fit, Ctrl+1 for actual size, Ctrl+Z/Y for history and Ctrl+R to rotate.

A portal may leave a file outside Kirizen history. A clipboard offer has a visible owner. Paste before dismissing it. Other applications can retain copies. Recorder controls can appear in the recording. Keep them outside the chosen area when possible. Choose MP4 or GIF, set the frame rate, output size and cursor per format, and use Apply (Ctrl+S) to retain preferences. MP4 also has a target bitrate and independent source gains. Check Audio before each attempt. A remembered microphone still requires consent for that attempt. Select an available device or explicitly disable a missing source. Use Escape to cancel the countdown before recording.

The default pause/resume and stop bindings are Ctrl+Shift+F10 and Ctrl+Shift+F11. The controls show whether the shortcuts are global. When registration fails, use the offered focused-panel fallback or cancel. With a compositor grant the actual keys can differ. The indicator stays visible throughout recording. FPS is a request. Failed recordings can leave sensitive Kirizen.incomplete files next to the destination.

History can retain originals before edits or redaction. Turning history off leaves past entries in place. Delete them separately. Preferences and enabled history use the account's XDG directories. Moving or removing the package leaves this data intact. Disable optional login integration from the native package before moving it. Close other windows and finish active recordings separately.

The archive's SHA-256 list checks integrity when obtained from a trusted source. It provides no publisher authentication. No public redistribution is authorized.

## First setup

Open Settings to review preferences, skip or revisit setup. Update checks use /usr/bin/curl and contact GitHub only manually or when opening Settings with either automatic policy saved. Installation remains disabled pending trusted publisher verification. There is no update daemon. Clipboard persistence and privacy depend on the session and manager. Kirizen history is independent and off by default.
