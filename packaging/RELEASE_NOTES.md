**Windows Portable v0.1.1 can update in Settings. Setup and Linux users should upgrade manually once.**
**Windows Portable v0.1.1 можно обновить в настройках. Для установщика и Linux нужен один ручной переход.**

| Download · Скачать | Platform · Платформа |
|---|---|
| [Setup · Установщик](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-windows-x64-setup.exe) | Windows 11 x64 |
| [Portable ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-windows-x64-portable.zip) | Windows 11 x64 |
| [Native archive · Архив](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-experimental-linux-x86_64-full.tar.xz) | Experimental Linux x86-64 |
| [AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.6/kirizen-0.1.6-experimental-linux-x86_64.AppImage) | Experimental Linux x86-64 |

## English · Early access

Kirizen 0.1.6 adds a capture action panel, clearer editor and export controls, history thumbnails and an accent picker. Windows users can opt in to Win+Shift+S interception after reviewing the warning. Fresh profiles allow local Windows clipboard history and keep cloud sync and Kirizen history off. Existing choices are preserved. Kirizen leaves Windows settings alone. CopyQ may skip cloud-denied images in automatic history.

Both Linux formats now include the experimental recorder. Recording needs compatible host services and an external FFmpeg installation. Read the [Linux requirements](https://github.com/Mai-kun/Kirizen/blob/v0.1.6/linux/DEPENDENCIES.md) first.

### Upgrade safely

Save your work, stop the listener and close other Kirizen windows. Back up your profile and history. Keep the same installation type.

- **Windows Portable v0.1.1** can use Check for updates in Settings. Close Settings to apply. For manual upgrades, extract into a fresh folder and copy your own `settings.ini`, `recorder.ini` and `Kirizen-History-v1` if present. Keep the original folder.
- **Installed v0.1.1** needs one manual Setup upgrade in the existing per-user location. Leave the user profile in place. **v0.1.0** users should follow the manual portable steps.
- **Linux** users should extract the full archive into a new directory or put the new AppImage in a writable location and mark it executable. Keep your XDG data. The old native client cannot discover the full archive. No bridge archive is published.
- **Private v0.1.6** users should verify the public files manually. The updater skips equal versions.

The approved packages retain their original bytes. This notice supersedes the bundled guides’ evaluation labels, test catalog references and Linux bridge instructions. Use only this release’s production-signed catalog. [Verification and migration](https://github.com/Mai-kun/Kirizen/blob/v0.1.6/docs/DISTRIBUTION.md). Windows binaries lack Authenticode. Respect OS warnings.

**Limits.** The minimal Windows listener passed the 1 MiB target. Interactive activation missed 50 ms and the 16.7 ms stretch goal. A 30-second 1080p60 test decoded 1,799 distinct images in 1,800 frames. Native Linux desktops, physical audio devices, HDR and mixed DPI remain incompletely qualified. Test noncritical content before relying on recording.

## Русский · Ранний доступ

В Kirizen 0.1.6 появились панель действий при захвате, обновлённые инструменты редактора и экспорта, миниатюры в истории и выбор цвета акцента. В Windows перехват Win+Shift+S включается отдельно после предупреждения. В новых профилях разрешена локальная история буфера Windows. Облачная синхронизация и история Kirizen по умолчанию выключены. Выбранные ранее параметры сохраняются. Kirizen не меняет системные настройки. CopyQ может пропускать изображения с запретом облачной синхронизации.

В обе сборки для Linux включена экспериментальная запись экрана. Нужны совместимые системные службы и отдельно установленный FFmpeg. См. [зависимости Linux](https://github.com/Mai-kun/Kirizen/blob/v0.1.6/linux/DEPENDENCIES.md).

### Как обновиться

Сохраните работу, остановите обработчик горячих клавиш и закройте остальные окна Kirizen. Сделайте резервную копию профиля и истории. Сохраните прежний тип установки.

- **Windows Portable v0.1.1** можно обновить через проверку обновлений в настройках. Для применения закройте настройки. При ручном переходе распакуйте ZIP в новую папку. Скопируйте свои `settings.ini`, `recorder.ini` и папку `Kirizen-History-v1`, если они есть. Сохраните исходную папку.
- **Установленная v0.1.1** требует однократного ручного запуска установщика поверх прежней установки для текущего пользователя. Сохраните профиль. Для **v0.1.0** используйте ручной способ для Portable.
- **Linux**. Распакуйте полный архив в новый каталог или поместите AppImage в доступную для записи папку и разрешите запуск файла. Сохраните данные XDG. Старая версия из архива не обнаружит новый формат автоматически. Промежуточный архив не выпускается.
- **Закрытая сборка v0.1.6**. Проверьте публичные файлы вручную. Обновление на ту же версию не предлагается.

Байты проверенных пакетов сохранены. Эти указания заменяют упоминания закрытой сборки, тестового каталога и промежуточного архива Linux во вложенных руководствах. Используйте только каталог этого выпуска с производственной подписью. [Проверка и переход](https://github.com/Mai-kun/Kirizen/blob/v0.1.6/docs/DISTRIBUTION.md). У файлов Windows нет подписи Authenticode. Учитывайте предупреждения ОС.

**Ограничения.** Минимальный обработчик горячих клавиш Windows уложился в 1 МиБ. Цели отклика 50 и 16,7 мс пока не достигнуты. В 30-секундной записи 1080p60 различались 1 799 кадров из 1 800. Проверки нативных рабочих столов Linux, физических аудиоустройств, HDR и смешанного масштабирования ещё не завершены. Перед важной записью сделайте пробную.
