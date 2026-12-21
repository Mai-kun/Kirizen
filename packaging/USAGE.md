# Kirizen for Windows 11 x64 · 0.1.0 early access

Use [GitHub Releases](https://github.com/Mai-kun/Kirizen/releases) to find available packages and instructions for verifying your download. Windows executables have no Authenticode signature. Respect Windows security warnings. Use a trusted source for the initial download.

Extract the portable ZIP into a new, private local folder where you can write files. Keep the four programs and the empty kirizen.portable marker together. Keep earlier private builds separate. Run kirizen-settings.exe for optional first setup. Portable preferences live alongside the programs. Keep recorder.ini private because it can identify audio devices.

## What to run

- **kirizen.exe** freezes all visible supported SDR screens. Drag, then Enter for the configured action (initially Copy), Ctrl+S to save a PNG or Escape to cancel. O recognizes selected text locally with installed Windows languages. Use `kirizen.exe --open C:\Images\FILE.png` for the editor.
- **kirizen-settings.exe** changes English/Russian, appearance, capture actions and hotkeys. Windows clipboard history and cloud sync are separate requests, both off initially. Third-party managers may retain copies. History and files offers local history, off by default. Enabling history retains originals even after redaction or cancellation. Disabling storage leaves existing items intact. Treat recordings and clipboard data as sensitive.
- **kirizen-listener.exe** optionally registers Ctrl+Alt+F8 for capture and Ctrl+Alt+F9 to quit. No startup registration unless explicitly enabled. Disable startup in Settings before uninstalling.
- **kirizen-recorder.exe** records a visible region, monitor or supported desktop to a new local file. A selected playback endpoint and gain are remembered locally. Microphone starts off for every request. Select it each time even if marked Preferred. Signal shows recent sound and Silent means packets arrived without a signal. Quiet or silent audio may be saved with a warning. A missing stream or two seconds without packets can withhold the destination, even during idle playback. GIF is silent. Check the source indicators before relying on a recording. Ctrl+Alt+F10 pauses or resumes. Ctrl+Alt+F11 stops. Wait for finalization. A failure can leave a sensitive incomplete file. Recovery is uncertain. Requested rates depend on the machine. Cursor exclusion can fail safely. Use harmless content and get consent before recording.

Requires Windows components including the x64 Visual C++ runtime, Media Foundation to launch the recorder (including GIF) and a compatible display driver. No elevated privileges, network connection or always-on helper is required for ordinary use. Do not use for critical recording until audio and performance have been verified on your device.

## Updates and recovery

Open **About** in Kirizen Settings. Manual checking is the default. Automatic checks run when you reopen Settings and ask for approval before downloading and installing. Unattended updates require explicit opt-in and allow Kirizen to download and install without further prompts. To disable automatic updates, select manual mode and save. Checks and downloads use the system curl client.

In-app installation requires a compatible, writable portable installation. Kirizen verifies the release manifest's Ed25519 signature with the embedded public key and checks the package's SHA-256. A checksum alone cannot verify the publisher. Installer-based copies require manual upgrades. Do not add a portable marker to an installed copy.

Finish captures, edits, exports and recordings, close other Kirizen windows and stop the listener before closing Settings to apply an update. If installation fails, check folder permissions and retry when Kirizen is idle. After an interruption check the installed version. If files may be incomplete, keep the old directory, extract a fresh verified ZIP to a new private folder and transfer only your settings, history and personal files. Retain the previous copy until you have recovered your data.
