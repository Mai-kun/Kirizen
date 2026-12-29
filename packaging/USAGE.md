# Kirizen for Windows 11 x64 · 0.1.7 private evaluation

Verify the SHA-256 against the review manifest. This private build has no production update offer. Windows executables have no Authenticode signature. Respect Windows security warnings.

- **Installer** · Run `kirizen-0.1.7-windows-x64-setup.exe`. To upgrade v0.1.6, quit Kirizen and its listener, back up your profile and run Setup once with the same scope and folder. Setup replaces its old shortcuts with **Kirizen** in Start and optionally on the desktop. It leaves edited shortcuts alone. Preferences and optional history live in `%LOCALAPPDATA%\Kirizen`. Use Windows Installed apps for removal.
- **Portable** · Extract the ZIP into a new, private local folder where you can write files. Keep the four programs and the empty `kirizen.portable` marker together. Open `kirizen.exe` in Explorer for Home and choose **Settings** for optional setup. Preferences live alongside the programs. Keep `recorder.ini` private because it can identify audio devices.

**Moving from public v0.1.0 requires one manual download.** Its updater skips version 0.1.1 because the number was previously reserved for private builds. To keep using Portable, save your work, disable startup for the old location if enabled, quit the listener and close Kirizen. Extract the new ZIP separately. Before starting it, copy only your own `settings.ini`, `recorder.ini` and optional `Kirizen-History-v1` folder into the new folder. Keep the original until you have recovered your data. Re-enable startup from the new location if desired. Setup uses a separate profile and does not import portable data. Keep historical private 0.1.1 and 0.1.2 copies separate from public builds.

## Home

Open **Kirizen** in Start or double-click the portable **kirizen.exe** in Windows Explorer. **Settings** opens the optional first-run setup or the preferences. **Updates** opens About. Start or stop the listener for this session without changing sign-in. Change the shortcut and sign-in preferences in Settings. Closing Home leaves an enabled listener running. A registration conflict appears after a failed start. Resolve it in Settings or release the shortcut and try again.

В меню «Пуск» выберите **Kirizen**. В переносной версии откройте **kirizen.exe** в Проводнике. На главной странице доступны **Настройки**, **Обновления**, снимки экрана, запись, редактор и история. Кнопки **Запустить** и **Остановить** управляют фоновым режимом до конца сеанса. Автозапуск настраивается отдельно. Для перехода с установленной версии 0.1.6 закройте Kirizen и фоновый процесс, сохраните копию профиля и один раз запустите установщик в прежнюю папку с той же областью установки.

## Direct commands

- **kirizen.exe --home** always opens Home. **--region** starts selection, as does a no-argument invocation from scripts. Drag, then Enter for the configured action (initially Copy), Ctrl+S to save a PNG or Escape to cancel. **Capture all screens** or **--fullscreen** applies that action immediately to all visible supported SDR screens after any configured delay. **--window** prompts for one window. Use `kirizen.exe --open C:\Images\FILE.png` for the editor or `kirizen.exe --history` for history.
- **kirizen-settings.exe** changes English/Russian, appearance, capture actions and hotkeys. Use General → Take screenshot, Capture → Open PNG, History and files → Open history or Screen recorder. Capture can show action buttons after selection. Appearance offers color swatches, a picker and HEX entry. Setup and Privacy let new profiles allow Win+V (on) and cloud sync (off) independently. Upgrades keep previous choices. Windows controls retention. Kirizen leaves system settings unchanged. CopyQ 17 normally skips images marked against cloud sync. Paste directly or save PNG to stay local. Third-party managers may retain copies. History and files offers local history, off by default. Enabling history retains originals even after redaction or cancellation. Disabling storage leaves existing items intact. Treat recordings and clipboard data as sensitive.
- **kirizen-listener.exe** optionally registers Ctrl+Alt+F8 for capture and Ctrl+Alt+F9 to quit. No startup registration unless explicitly enabled. Disable startup in Settings before uninstalling.
- **kirizen-recorder.exe** records a visible region, monitor or supported desktop to a new local file. A selected playback endpoint and gain are remembered locally. Microphone starts off for every request. Select it each time even if marked Preferred. Signal shows recent sound and Silent means packets arrived without a signal. Quiet or silent audio may be saved with a warning. A missing stream or two seconds without packets can withhold the destination, even during idle playback. GIF is silent. Check the source indicators before relying on a recording. Ctrl+Alt+F10 pauses or resumes. Ctrl+Alt+F11 stops. Wait for finalization. A failure can leave a sensitive incomplete file. Recovery is uncertain. Requested rates depend on the machine. Cursor exclusion can fail safely. Use harmless content and get consent before recording.

Requires Windows components including the x64 Visual C++ runtime, Media Foundation to launch the recorder (including GIF) and a compatible display driver. No elevated privileges, network connection or always-on helper is required for ordinary use. Do not use for critical recording until audio and performance have been verified on your device.

## Additional controls in this evaluation

Capture settings offer separate window capture and HDR monitor capture. Select a visible window, confirm its title and inspect the editor before sharing. W in an ordinary screenshot still selects visible bounds. HDR monitor capture converts to SDR for editing. Neither option removes Windows protection.

In Hotkeys, Print Screen and Win+Shift+S are separate experimental opt-ins. If Windows refuses Win+Shift+S, the listener can receive general keyboard events. It retains only chord state, never typed text. Windows can silently disable interception. Apply again to re-arm, or restore shortcuts and apply to stop the listener. OS snipping settings remain yours to change. Check with harmless content before relying on suppression.

## Updates and recovery

Open **About** in Kirizen Settings. Manual checking is the default. Automatic checks run when you reopen Settings and ask for approval before downloading and installing. Unattended updates require explicit opt-in and allow Kirizen to download and install without further prompts. To disable automatic updates, select manual mode and save. Checks and downloads use the system curl client.

In-app installation requires a compatible writable portable or per-user installation. Kirizen verifies the release manifest's Ed25519 signature with the embedded public key and checks the package's SHA-256. A checksum alone cannot verify the publisher. For a machine-wide installation or repair, close Kirizen, then run the verified new installer with the same scope and directory. Do not add a portable marker to an installed copy.

Finish captures, edits, exports and recordings, close other Kirizen windows and stop the listener before closing Settings to apply an update. If installation fails, check folder permissions and free space.

After an interruption, close Setup and reopen **Kirizen Settings** from the original installation. Kirizen resumes the pending update before opening your profile. Direct Setup refuses to replace an installation while recovery is pending. Keep the hidden transaction file in place. If recovery still fails, preserve the original folder and profile. To keep working, extract the verified portable ZIP to a separate private folder.
