# Kirizen 0.2.1 · Early access

This update builds on [v0.2.0](https://github.com/Mai-kun/Kirizen/releases/tag/v0.2.0). It is deliberately a prerelease so earlier Portable clients can find it.

## What changed

- **Smoother cursor recording.** Kirizen now recovers from short scheduling overruns on the tested Desktop Duplication path. A 30-minute 1080p run with the cursor enabled averaged **59.75 distinct frames per second**. The previously reproduced workload ran at about 47 FPS. The new result excludes 444 repeated frames. Display cadence, resolution and encoding load still matter.
- **Update channels.** New Windows profiles start on Stable. Upgrades from v0.1.7 and v0.2.0 retain discovery through Early access, which includes both stable releases and prereleases. Change channels in **Settings → About**. Switching channels does not downgrade Kirizen.
- **Background checks during interactive launch.** New Windows profiles check asynchronously and show a native notification for an eligible verified update. Manual-only preferences stay manual. Listener-only startup stays silent. Click the notification to review the offer. Choose Update to download and verify the package or Later to dismiss it.
- **Clearer Win+Shift+S controls.** Leave Windows in control, request ordinary registration or permit fallback interception. The fallback can receive sensitive keyboard input. Kirizen checks only the shortcut and its modifiers and does not log or send keystrokes. Windows can silently remove interception. Apply shows the saved preference separately from the active method. The 12-second test reports whether Kirizen received an activation.
- **Resizable Settings.** Resize, maximize or restore the window. Each copy remembers its placement. Scroll through a page while Apply and Close stay visible. Settings can identify an older listener running from another installation.

## Upgrade safely

Back up settings, history and saved media before upgrading. Finish editing and recording, close the windows and stop the listener with **Ctrl+Alt+F9**. Keep the previous package and profile together for rollback.

- **Installed Windows 11 x64** · [Download manual Setup](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.1/kirizen-0.2.1-windows-x64-manual-setup.exe). Run it in the same folder with the same account and rights. Older installed clients may show no update. In v0.2.1, Update saves a verified installer for you to launch manually. If interrupted, preserve the installation folder and rerun the same verified Setup. An in-place downgrade is unsupported.
- **Windows Portable** · [Download ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.1/kirizen-0.2.1-windows-x64-portable.zip) or check for updates in About. Eligible verified portable updates apply after Settings closes. For a manual migration, extract to a fresh folder and copy your profile. Run only one listener at a time.
- **Experimental Linux x86-64** · [AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.1/kirizen-0.2.1-experimental-linux-x86_64.AppImage) · [Full TAR.XZ](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.1/kirizen-0.2.1-experimental-linux-x86_64-full.tar.xz). The new Windows Settings, shortcut and notification features are Windows-specific. [Linux dependencies](https://github.com/Mai-kun/Kirizen/blob/v0.2.1/linux/DEPENDENCIES.md).

## Verification and limits

[Verification instructions](https://github.com/Mai-kun/Kirizen/blob/v0.2.1/docs/DISTRIBUTION.md#trust) · [Checksums](https://github.com/Mai-kun/Kirizen/releases/download/v0.2.1/SHA256SUMS.txt). The Ed25519 signature authenticates the update catalog. Windows executables lack Authenticode signatures. These release notes supersede preliminary labels in the bundled guides.

Sustained 60 distinct FPS is not guaranteed. Physical microphone and combined real-device audio remain unqualified. Physical Win+Shift+S activation was not confirmed on this build. Mixed-DPI hardware coverage is limited. Physical power loss and switching privilege levels during maintenance remain outside the verified recovery path. Linux testing used WSL and virtual displays.

## Для пользователей Windows

В получасовом тесте записи 1080p с курсором удалось получить в среднем 59,75 уникального кадра в секунду. Окно настроек теперь меняет размер и запоминает положение. В разделе «Горячие клавиши» отдельно показаны сохранённый выбор, действующий способ и результат проверки Win+Shift+S.

В разделе «О программе» доступны стабильный канал и ранний доступ. В новых профилях включена фоновая проверка при обычном запуске. Прежний выбор ручной проверки сохраняется. Переносная версия может предложить обновление в приложении. Для установленной версии сохраните резервную копию данных, закройте Kirizen и запустите проверенный установщик вручную с прежними правами.
