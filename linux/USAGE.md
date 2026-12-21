# Kirizen 0.1.1 for Linux x86-64

**Experimental.** Both public Linux packages include screenshot capture, editing and related tools. They omit the screen recorder, so FFmpeg and audio services are unnecessary. Native desktop qualification is pending. Keep sensitive content out of view during capture.

## Launch

[Verify the download](https://github.com/Mai-kun/Kirizen/blob/v0.1.1/docs/DISTRIBUTION.md#trust) and run it as an ordinary user. Both formats need [host libraries](DEPENDENCIES.md). The message about recording being unavailable is expected.

- **AppImage** · Run `chmod +x kirizen-0.1.1-experimental-linux-x86_64.AppImage`, then `./kirizen-0.1.1-experimental-linux-x86_64.AppImage --settings`. For the commands below, use that executable path in place of `./kirizen`. Pass `--check-runtime` to check libraries. If your system cannot mount the image, try the native archive.
- **Native archive** · Extract `kirizen-0.1.1-experimental-linux-x86_64.tar.xz` into a fresh local folder you own. Keep the files together. From the extracted directory, run `./check-runtime.sh` and then `./kirizen --settings`.

Open Settings to review, skip or revisit first setup. Command-line capture works without completing setup.

| Command | Action |
| --- | --- |
| `./kirizen --diagnose` | Inspect available facilities. Actual permissions and runtime support can differ. |
| `./kirizen` | Request a screenshot. Drag to select. Escape cancels. Enter uses the configured action. |
| `./kirizen --open` | Choose a PNG to edit. |
| `./kirizen --history` | Browse local history. Storage is off by default. |
| `./kirizen --listen` | Start the optional listener. The default capture binding is Ctrl+Shift+F8. |
| `./kirizen --quit` | Ask the listener to exit. Ctrl+Shift+F9 requests the same when registered. |

Use Ctrl+S to save, Ctrl+C to copy and Ctrl+E to edit a selection. P samples a color, F toggles freeform and O opens offline OCR. Wayland capture and shortcuts depend on desktop authorization. The compositor may choose or restrict the available sources and shortcuts. Clipboard data may become unavailable after exit.

Use A for all available pixels or M and W for X11 monitor and visible-window suggestions. Arrows move a rectangle, Shift+arrows adjust edges, Z toggles magnification. R reuses a rectangular selection within an X11 listener session if geometry still matches. S adds manually scrolled X11 views inside one unobscured target. In the editor use F6 for canvas focus, Ctrl+0 for Fit, Ctrl+1 for actual size, Ctrl+Z/Y for history and Ctrl+R to rotate.

## Privacy and storage

A portal may leave a file outside Kirizen history. A clipboard offer has a visible owner. Paste before dismissing it. Other applications can retain copies. Clipboard persistence and privacy depend on the session and manager.

Kirizen history is independent and off by default. It can retain originals before edits or redaction. Turning history off leaves past entries in place. Delete them separately. Preferences and enabled history use the account's XDG directories. Moving or removing the package leaves this data intact. Disable optional login integration before moving the folder.

## Updates

**Moving from public v0.1.0 requires one manual download.** Its updater skips 0.1.1 because the number was previously reserved for private builds. Close Kirizen and stop the listener. Keep your old folder and extract the verified archive into a new location. Leave your XDG preferences and history in place. Keep private development builds separate.

Manual checking is the default. Automatic checks run when Settings opens. For the native archive you can confirm each installation or opt in to unattended updates without further prompts. Change the policy in Settings at any time. AppImage updates require manual replacement. Close Kirizen and stop its listener before switching to a verified new AppImage. There is no update daemon.

GitHub release checks use `/usr/bin/curl`. Native archive updates also need `/usr/bin/xz` and a private writable installation. Finish any work, exit the listener and close Settings to let a pending installation proceed. If interrupted, extract a fresh verified archive into a new folder. Keep the previous folder until you have recovered any files stored there. A SHA-256 list checks integrity against a trusted reference. Kirizen authenticates update metadata with a separate publisher key.

## Full source builds only

The optional recorder requires a matching `kirizen-recorder` next to `kirizen` in a full build. Installing a codec alone cannot add recording to the public archive. Keep locally built programs separate from the public installation.

Use `./kirizen --record` to open recording controls. Keep the controls outside the chosen area when possible. Choose MP4 or GIF, set the frame rate, output size and cursor per format, and use Apply (Ctrl+S) to retain preferences. MP4 also has a target bitrate and independent source gains. Check Audio before each attempt. A remembered microphone still requires consent for that attempt. Select an available device or explicitly disable a missing source. Use Escape to cancel the countdown.

The default pause/resume and stop bindings are Ctrl+Shift+F10 and Ctrl+Shift+F11. The controls show whether the shortcuts are global. When registration fails, use the focused-panel fallback or cancel. With a compositor grant the actual keys can differ. The indicator stays visible throughout recording. FPS is a request. Failed recordings can leave sensitive Kirizen.incomplete files next to the destination.
