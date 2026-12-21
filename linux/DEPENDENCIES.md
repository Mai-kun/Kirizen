# Experimental x86-64 Linux runtime

The experimental public tar archive contains the screenshot and editing program. **It requires GTK 3 and host desktop libraries. It does not require FFmpeg, PipeWire or PulseAudio.** The recorder remains available in a full source build only. No system libraries, external OCR models or encoder programs are distributed in the tarball. Use an ordinary account in a trusted local UTF-8 desktop session.

## Diagnose startup

1. Verify the release archive before extraction. Choose a fresh local folder you own and preserve executable permissions.
2. From the extracted directory run `./check-runtime.sh`. The helper asks the host x86-64 glibc loader to list the required libraries. It reports missing files and incompatible versions even when GTK cannot start. Resolve dependencies through your distribution. Never place arbitrary shared libraries next to a downloaded executable. The recorder's absence and missing optional update tools do not fail this check.
3. Use `./kirizen --diagnose` for session capabilities. A resolved library does not establish that its drivers, models or desktop grants work. The prior WSL2 Ubuntu 24.04 build referenced GLIBC_2.39. No supported minimum distribution is established.

| Scope | Requirements and choices |
| --- | --- |
| Application | 64-bit little-endian glibc Linux, GTK 3, GDK, Cairo, Pango, ATK, GdkPixbuf with PNG, GLib/GIO including Unix FD passing, XCB core and the GCC runtime. The development environment used GTK 3.24 and GLib 2.80. |
| Desktop | Local X11 root with 24-bit TrueColor and 32-bit pixel storage, RandR 1.5 for monitor suggestions, XFixes for cursor capture. On Wayland use a local session bus and the [Screenshot](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html) v2 interactive chooser. The portal may leave an image file outside Kirizen history. No XWayland root fallback. |
| Files | procfs, an existing local directory and same-filesystem hard links. Use a private, trusted directory with no symlink ancestors. Staging and publication can fail on network, FAT or unusual virtual filesystems. |
| Optional integrations | [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) portal for Wayland listener, Ayatana AppIndicator 3 and status notifier watcher for tray, XDG autostart only after confirmation from a stable native installation. Offline OCR requires /usr/bin/tesseract with eng or rus data. No model download. |
| Optional updates | Release checks and downloads use `/usr/bin/curl` with HTTPS and trusted CA certificates. Installing a verified native update uses `/usr/bin/xz`. Keep the package in a user-owned, writable local folder with no shared write access. Links, protected files and system-managed locations may prevent installation. Screenshot workflows operate offline without these tools. |

## Full source builds only

Run `./kirizen-recorder --diagnose` from the directory containing both programs. When present, the recorder is checked separately by `./check-runtime.sh`. A missing recorder dependency can fail that check while screenshots remain usable.

The recorder links the host FFmpeg 6 ABI including libavcodec 60, libavformat 60, libavutil 58 and libswscale 7, plus libpulse 0 and libpipewire-0.3. MP4 requests the software libx264 encoder and native AAC when audio is enabled. GIF needs the GIF encoder. Audio needs a local Pulse-compatible server with the selected source. Wayland requires the [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) portal and PipeWire with mappable RGB buffers.

## Experimental AppImage

The AppImage uses the same still-image program. Its [type 2 runtime](https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef) includes squashfuse 0.5.2 and requires host libfuse3.so.3, libzstd.so.1, libz.so.1 and libc.so.6 even for extraction. See usr/share/doc/kirizen/RUNTIME.txt in the image. FUSE mounting and desktop launch require separate qualification. If using a trusted local build, make it executable and pass `--appimage-extract-and-run --check-runtime` to run diagnostics using temporary storage. Use the native archive for a stable login path. AppImage replacement is manual.

AppRun keeps the temporary tree available for Settings, History and listener descendants by waiting for an anonymous pipe to close. Each launched Kirizen tool inherits the write end. Normal exits close it automatically. These three AppImage launch routes can retain the runtime and up to two blocked shell processes in addition to the application. Closing Settings after launching the listener can leave the initiating shell waiting until you quit the listener and close its children. Direct capture and recording launch without this extra shell wait. Killing AppRun, forcing unmount or deleting the extracted directory can still interrupt launched tools. Native users should close all Kirizen processes and disable any opt-in login entry before moving the folder.

## License review

The Kirizen source is MIT. Keep LICENSE and THIRD_PARTY_NOTICES.txt with the executables. GTK, GLib, Pango, ATK, GdkPixbuf, Cairo, XCB and optional Ayatana components are host libraries with their own terms. Tesseract, curl and xz run separately when needed. The public native archive excludes the AppImage runtime, whose provenance and linked components require separate clearance.

The full recorder dynamically links the host multimedia ABI. [FFmpeg's license checklist](https://ffmpeg.org/legal.html) describes build-dependent GPL implications including libx264. Keeping a component on the host does not settle combined-work obligations. This is why the public archive omits the recorder. No approval is implied for H.264 or AAC patent use.
