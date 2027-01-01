# Kirizen 0.2.2 · Stable

Kirizen moves from early access to its first stable release. This maintenance update keeps the capture, editing and recording workflows from [v0.2.1](https://github.com/Mai-kun/Kirizen/releases/tag/v0.2.1). You can stay on Stable for regular releases or choose Early access to receive prereleases too.

## Updating on Windows 11 x64

Back up settings, history and saved media before upgrading. Finish recordings and edits, close other Kirizen windows and stop the listener with **Ctrl+Alt+F9**. Keep the backup until you have checked your files and shortcuts.

- **Portable v0.1.7 or v0.2.0** looks only for prereleases. Update to the [v0.2.1 bridge](https://github.com/Mai-kun/Kirizen/releases/tag/v0.2.1) first. Reopen Settings and check again for v0.2.2. If the bridge offer is unavailable, you can move your profile to a fresh, verified Portable extraction. Keep the old folder intact.
- **Portable v0.2.1** can find v0.2.2 directly on either channel in **Settings → About**. Choose **Update** to download and verify the package. Close Settings to apply the verified update.
- **Installed copies** require manual Setup. In v0.2.1, **Update** saves the verified installer to Downloads. Older installed copies may need a separate download. Close Kirizen and run Setup yourself with the same account, rights and installation folder. If interrupted, preserve the folder and rerun the same verified installer. To roll back, restore a pre-upgrade backup of the application and its matching profile. In-place downgrades are unsupported.

New Windows profiles use Stable. Profiles migrated from prerelease-only versions keep Early access. Explicit manual-only choices remain manual. Switching channels does not downgrade Kirizen. Automatic discovery can show a notification after an interactive capture. The check itself downloads no package.

The updater authenticates the manifest with the pinned Ed25519 public key and verifies the package hash. Windows programs lack Authenticode signatures. Use a trusted download source and follow Windows security prompts.

## Capture and recording

The lightweight Windows listener still starts a separate capture process on demand. Comparing alternative capture methods on a dual-monitor workstation showed no reliable reason to replace the current GDI snapshot. The published v0.2.1 baseline took a median **98.5 ms** from registered hotkey input to the first visible selection response over 24 warm trials. This includes observation time. The 50 ms target remains open.

Recording speed depends on desktop activity and encoding load. Sustained 60 distinct frames per second is not guaranteed. A synthetic recording missed one brief motion pulse. A controlled scheduling delay reproduced the effect, but the original stall remains unexplained. Short tests found more private memory retained after NVIDIA encoder shutdown than after software encoding. The cause of longer-run growth remains open. These observations establish neither a new regression nor an application memory leak.

Physical microphone and combined real-device audio remain unqualified. Mixed-DPI hardware coverage is limited. Physical Win+Shift+S delivery remains unconfirmed. Recovery testing excludes physical power loss and changes of privilege during maintenance.

## Experimental Linux x86-64

The AppImage and full TAR.XZ remain experimental. Recording requires compatible host FFmpeg and desktop permissions. Native X11 and Wayland coverage is incomplete. The Windows update-channel selector, notifications and Setup instructions above apply only to Windows.

## Обновление в Windows

Версия 0.2.2 открывает стабильный канал. В разделе «Настройки → О программе» можно выбрать стабильные выпуски или ранний доступ, который также включает предварительные версии. Ручная проверка сохранится, если вы выбрали её раньше.

Переносные версии 0.1.7 и 0.2.0 ищут только предварительные выпуски. Сначала обновитесь до 0.2.1, затем повторите проверку. Версия 0.2.1 видит стабильные выпуски в обоих каналах. Для установленной версии сделайте резервную копию данных, сохраните проверенный установщик, закройте Kirizen и запустите установщик вручную с прежними правами.
