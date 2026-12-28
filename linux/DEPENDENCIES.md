# Experimental x86-64 Linux runtime

The experimental native archive and AppImage use GTK 3 and host desktop libraries. **Screenshots do not require FFmpeg, PipeWire or PulseAudio.** Full builds include a separate recording program. The published v0.1.1 packages remain still-image builds. No system libraries, external OCR models or encoder programs are distributed in the native archive. Use an ordinary account in a trusted local UTF-8 desktop session.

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

## Recording in full builds

Run `./kirizen-recorder --diagnose` from the directory containing both programs. When present, the recorder is checked separately by `./check-runtime.sh`. A missing recorder dependency can fail that check while screenshots remain usable.

The recorder links host libpulse.so.0 and libpipewire-0.3.so.0. Audio needs a local Pulse-compatible server with the selected source. Wayland requires the [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) portal and PipeWire with mappable RGB buffers.

Install the distribution's FFmpeg command at `/usr/bin/ffmpeg` before recording. Check `/usr/bin/ffmpeg -protocols` for pipe input and [seekable fd output](https://ffmpeg.org/ffmpeg-protocols.html#fd). MP4 requires fd output, the scale filter, libx264 and the MP4 muxer. If fd appears only under Input or is absent, upgrade the host package for MP4. Silent GIF supports pipe output on those systems. Both formats need Matroska input, raw BGR0 decoding and pixel conversion. Sound also needs PCM decoding, sample conversion and AAC encoding. Kirizen does not install codecs, search PATH or download a fallback.

On opening Record or running `./kirizen-recorder --diagnose`, the recorder tests actual 16 × 16 encodes in anonymous memory with the production options for silent MP4, MP4 with synthetic silent stereo and GIF. A missing muxer, filter or incompatible option disables the affected route. A successful probe checks software compatibility only. Sustained performance, source access and permissions at the final destination still depend on the session. Reopen Record after changing the host package.

The [recorder adapter](encode.c) sends an uncompressed [Matroska stream](https://www.rfc-editor.org/rfc/rfc9559.html) through a private local socket. Timestamped blocks carry selected pixels and optional mixed stereo samples. Skipped video slots retain their time. FFmpeg receives a fixed command with bounded numeric settings and writes to the already-open regular stage via its stdout descriptor. No user paths, portal handles, network URLs, shell or inherited report settings reach the command. Encoding limits are 512 MiB for GIF and 32 GiB for MP4, subject to lower host limits. A blocked send times out after four seconds and finalization after twelve seconds. The worker reaps the child before deciding whether to publish. Kernel I/O recovery can still delay teardown. A failed stage can contain sensitive data.

## Experimental AppImage

The AppImage uses the same program selection as the matching native archive. Its [type 2 runtime](https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef) includes squashfuse 0.5.2 and requires host libfuse3.so.3, libzstd.so.1, libz.so.1 and libc.so.6 even for extraction. See usr/share/doc/kirizen/RUNTIME.txt in the image. FUSE mounting and desktop launch require separate qualification. If using a trusted local build, make it executable and pass `--appimage-extract-and-run --check-runtime` to run diagnostics using temporary storage. Use the native archive for a stable login path.

AppRun keeps the temporary tree available for Settings, History and listener descendants by waiting for an anonymous pipe to close. Each launched Kirizen tool inherits the write end. Normal exits close it automatically. These three AppImage launch routes can retain the runtime and up to two blocked shell processes in addition to the application. Closing Settings after launching the listener can leave the initiating shell waiting until you quit the listener and close its children. Direct capture and recording launch without this extra shell wait. Killing AppRun, forcing unmount or deleting the extracted directory can still interrupt launched tools. Native users should close all Kirizen processes and disable any opt-in login entry before moving the folder.

## License review

The Kirizen source is MIT. Keep LICENSE and THIRD_PARTY_NOTICES.txt with the executables. GTK, GLib, Pango, ATK, GdkPixbuf, Cairo, XCB and optional Ayatana components are host libraries with their own terms. Tesseract, curl and xz run separately when needed. The public native archive excludes the AppImage runtime, whose provenance and linked components require separate clearance.

### Recorder distribution decision

| Component | Boundary and distribution obligations |
| --- | --- |
| Kirizen | Preserve the MIT notice and source. Both Linux packages ship the same independent recorder client in full builds. Its only media interchange with FFmpeg is a standard stream and encoded file, without shared structures or callbacks. |
| PipeWire and PulseAudio | Keep the host libraries dynamically replaceable. Preserve the [PipeWire MIT terms](https://gitlab.freedesktop.org/pipewire/pipewire/-/blob/master/COPYING) and [PulseAudio licensing information](https://gitlab.freedesktop.org/pulseaudio/pulseaudio/-/blob/master/LICENSE), including LGPL terms for libpulse. Include the relevant notices, library license texts and build instructions. Permit debugging of modified libraries. |
| FFmpeg, libavformat, libavcodec, libavutil and libswscale | FFmpeg is independently installed by the host. The released client neither links nor ships those libraries. Only the private test readers link the development ABI. Keep them out of both packages. [FFmpeg's licensing guide](https://ffmpeg.org/legal.html) describes LGPL-2.1-or-later defaults, optional GPL code and the implications of particular builds. |
| H.264, AAC and GIF | The host CLI owns the codecs. [x264 requires a GPL-enabled FFmpeg build](https://ffmpeg.org/general.html#x264). Selecting native AAC or GIF in the same process does not remove that build's obligations. No x264, external AAC codec or FFmpeg executable travels in the packages. Codec patent rights depend separately on jurisdiction and use. |

This design removes direct linkage to a potentially GPL-enabled host library and supplies no copy of that external program. The distinction depends on the independent interface and actual package contents. Do not treat a process boundary alone as a copyright determination. Inspect ELF dependencies and archive entries for every release. Check both source and notices against the exact payload.

If distributing a GPL-enabled linked build or copying FFmpeg in future, identify the exact flags, every linked component and applicable GPL version. Exclude nonredistributable builds. Meet the corresponding license's requirements for the combined work where applicable. Supply license texts, notices, modifications and matching source including relevant build scripts alongside the binary, following the [GPL version 2 sections 2 and 3](https://spdx.org/licenses/GPL-2.0-only.html) or the applicable later version. Retain the MIT grant on original Kirizen sources. Simply dropping copied libraries while continuing to link a GPL build leaves this question open.

An alternative LGPL-oriented FFmpeg build would exclude GPL and nonfree code and therefore lose libx264. [OpenH264](https://ffmpeg.org/general.html#OpenH264) would require a distinct capability and quality test. [Cisco's binary terms](https://www.openh264.org/BINARY_LICENSE.txt) attach further conditions to its patent offer, including separate delivery, user control and attribution. Kirizen makes no such download. Hardware-specific encoders also require separate device, output and failure qualification before selection.
