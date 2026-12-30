# Kirizen 0.2.0 · Early access

This update builds on [v0.1.7](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.7).

| Download · Скачать | Platform · Платформа |
|---|---|
| [Setup · Установщик](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.0/kirizen-0.2.0-windows-x64-manual-setup.exe) | Windows 11 x64 · v0.2.0 |
| [Portable ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.0/kirizen-0.2.0-windows-x64-portable.zip) | Windows 11 x64 · v0.2.0 |
| [Native archive · Архив](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.0/kirizen-0.2.0-experimental-linux-x86_64-full.tar.xz) | Experimental Linux x86-64 · v0.2.0 |
| [AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.0/kirizen-0.2.0-experimental-linux-x86_64.AppImage) | Experimental Linux x86-64 · v0.2.0 |

**Windows upgrade** · Installed users should download Setup and run it manually with the same account, rights and installation path. Portable v0.1.7 can check for this early-access release under **Settings → About**. Back up your profile first. The redesigned capture overlay and editor share a faster selection and clipboard workflow.

## What changes on Windows 11 x64

- **Capture starts immediately.** Hide sensitive material across your displays before opening Kirizen. Press **1** for screenshots, **2** for recording, **Ctrl+,** for settings or **Esc** to cancel. Use `kirizen.exe --home` to open the old launcher.
- **Release to copy.** Choose **Ctrl+E** to edit before drawing, or press **Space** before dragging to fine-tune the selection with arrows and finish with **Enter**. **Ctrl+S** toggles automatic saving for Copy. Settings can remember your action and saving preference independently.
- **Reopen the original screenshot.** Click a Windows quick-copy notification to edit that image after replacing the clipboard. The temporary encrypted copy can expire early under storage pressure and lasts up to an hour. New profiles enable notifications. Explicit previous preferences carry over. Windows may suppress banners.
- **Record from the same toolbar.** Select a region or monitor, adjust the bounds and choose Start. MP4 supports optional sound. GIF is silent. The click-through outline marks the area. Drag the status to move the panel or click the double chevrons to collapse or expand it. Pause and Stop shortcuts remain available in compact mode.
- **Save, copy or both.** After a successful copy, paste the finished file into Explorer with **Ctrl+V**. A permanent save notification can select the file in Explorer. **T → Delivery and panel** controls copying, automatic saving, temporary storage and visibility. **Files and shortcuts** shows the destination, normally Videos\Kirizen, and filename template. If copying fails after finalization, use the warning path to recover the file.
- **Editor and desktop integration.** The editor has revised drawing controls and slider repainting. Windows dialogs and icons have been refreshed. Installed and portable windows use separate taskbar groups. Startup settings check which copy owns the sign-in entry.

## Packages

Windows 11 x64 users can run `kirizen-0.2.0-windows-x64-manual-setup.exe` or extract `kirizen-0.2.0-windows-x64-portable.zip`. For experimental Linux x86-64 choose `kirizen-0.2.0-experimental-linux-x86_64.AppImage` or `kirizen-0.2.0-experimental-linux-x86_64-full.tar.xz`. These notes supersede evaluation labels and earlier package names in the bundled guides. Use trusted downloads and verify the release checksums.

## Before upgrading from v0.1.7

Close all Kirizen windows and quit the listener with **Ctrl+Alt+F9**. If Setup reports a locked file, close the program using it before trying again. Setup stages the complete replacement before changing installed program files. If replacement is interrupted, Kirizen may display a recovery warning instead of opening. Keep the installation folder intact, close the warning and run the same verified Setup again. Never remove the pending update folder manually. The version displayed in Installed apps can still say 0.1.7 while some files have changed. Preserve the affected folder and your profile separately. Restore the pre-upgrade snapshot or rerun the same verified installer to repair the installation. Keep any unidentified temporary files until recovery is complete. An older installer refuses an in-place downgrade.

Keep an offline copy of the old package, profile, history and recordings. For installed copies, use manual Setup in the same scope and directory. Extract Portable separately and migrate a copy of your profile. Keep one listener active. Roll back with the pre-upgrade snapshot or untouched portable folder and original preferences. Earlier readers can reject new settings. Windows programs lack Authenticode signatures. Do not rely on an unsigned update offer.

Review **Capture** and **Recording** before use. Old screenshot Save and Both actions become Copy with auto-save. Ask and OCR completion choices become Copy, with OCR available on **O**. Older recorder profiles without a copy setting gain file copying while retaining permanent output. A fresh profile starts with permanent saving off, even if Videos\Kirizen already exists. Explicit settings from earlier previews survive migration.

Clipboard-only videos are ordinary local files under `%LOCALAPPDATA%\Kirizen\RecordingClipboard`. Paste them into permanent storage before changing the clipboard. Later use can reclaim inactive delivered files after 24 hours, or after 15 minutes under pressure. Manual cleanup can reclaim eligible copies sooner. Active references, uncertain delivery and permanent saves remain protected.

## Platforms and limits

- Windows package targets are manual Setup and Portable ZIP. The recorder requires Media Foundation even for GIF. Physical microphone coverage and mixed-DPI behavior remain unqualified. Protected content can appear masked. Verify output before relying on it.
- A short preview comparison on one machine measured about 47 FPS with cursor capture and 60 without. Capture paths and scheduling differed. These values do not predict performance on another desktop.
- Linux x86-64 targets remain experimental AppImage and native full tar.xz. The Windows toolbar, Windows notifications and Explorer integration described above are Windows-specific. Linux recording depends on compatible host FFmpeg and desktop permissions. Native Wayland and X11 graphical qualification remains open.

- Physical microphone and combined real-device audio remain unqualified. Test audio before recording important material. Mixed-DPI hardware coverage is limited.
- The recovery tests stopped Setup at eight replacement boundaries. Power loss during registry writes and a real disk-full event remain untested. Changing privilege levels between install and uninstall failed in a Sandbox trial. Keep the same installation scope and rights.
- Experimental Linux users need compatible desktop permissions and host FFmpeg for recording. This release offers the full native archive and AppImage. Users of older stills-only builds should migrate manually.

## Проверка и обновление

В Windows запуск Kirizen сразу открывает выделение области. Нажмите **1** для снимка или **2** для записи. Копирование и автосохранение настраиваются отдельно. Нажмите на уведомление, чтобы открыть исходный снимок. После записи вставьте MP4 или GIF в Проводник сочетанием **Ctrl+V**. Двойная стрелка на панели сворачивает и разворачивает её.

Перед обновлением сделайте резервную копию настроек и истории, закройте окна Kirizen и остановите фоновый режим сочетанием **Ctrl+Alt+F9**. Для установленной версии вручную запустите проверенный установщик с прежними правами в той же папке. Если обновление прервалось, сохраните папку целиком и запустите тот же установщик повторно. В переносной версии v0.1.7 доступна проверка обновлений в разделе «О программе».

Программы Windows без подписи Authenticode. На тестовой системе запись с курсором достигала около 47 кадров/с. Физический микрофон, совместная запись с реальных устройств, разные масштабы мониторов, отключение питания и смена прав при удалении полностью не проверены. Обе сборки Linux экспериментальные.

## Verify the downloads

Verify the detached Ed25519 signature on **update.json** with the independently pinned [public key](https://github.com/Mai-kun/Kirizen/blob/v0.2.0/src/release-1.der). Check the package name, size and digest against the signed manifest. **SHA256SUMS.txt** also covers the metadata ZIP, manifest and signature. [Verification instructions](https://github.com/Mai-kun/Kirizen/blob/v0.2.0/docs/DISTRIBUTION.md#trust)
