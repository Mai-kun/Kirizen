| Download · Скачать | Platform · Платформа |
| --- | --- |
| [Windows installer · Установщик](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.1/kirizen-0.1.1-windows-x64-setup.exe) | **Recommended · Рекомендуется** · Windows 11 x64 |
| [Windows Portable · ZIP](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.1/kirizen-0.1.1-windows-x64-portable.zip) | Windows 11 x64 |
| [Linux AppImage](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.1/kirizen-0.1.1-experimental-linux-x86_64.AppImage) | x86-64 · Experimental · Экспериментальная версия |
| [Linux native · tar.xz](https://github.com/Mai-kun/Kirizen/releases/download/v0.1.1/kirizen-0.1.1-experimental-linux-x86_64.tar.xz) | x86-64 · Experimental · Экспериментальная версия |

### Install

- **Windows** — Run Setup for your account or extract the ZIP into a new private folder. Open Kirizen Settings. Windows executables have no Authenticode signature. Respect SmartScreen and your system's security policy.
- **Linux** — Make the AppImage executable with `chmod +x` and launch it with `--settings`, or extract the archive and run `./check-runtime.sh` then `./kirizen --settings`. Both need [host libraries](https://github.com/Mai-kun/Kirizen/blob/v0.1.1/linux/DEPENDENCIES.md) and include screenshot and editing tools only. The AppImage also needs libfuse3. Use the archive if mounting fails.
- **Updating from 0.1.0** — Download manually once. The older updater reserves this version number for a former private build. Close all Kirizen windows and the listener. Keep your previous folder for rollback. For Windows Portable copy your settings.ini, recorder.ini and history folder into the new portable folder. Linux keeps XDG data separately. Keep historical private builds separate.

### Установка

- **Windows** — Запустите установщик для текущего пользователя или распакуйте ZIP в новую личную папку. Откройте настройки Kirizen. У программ нет подписи Authenticode. Соблюдайте предупреждения SmartScreen и требования безопасности вашей системы.
- **Linux** — Разрешите запуск AppImage командой `chmod +x` и откройте файл с параметром `--settings`. Для архива распакуйте файлы, запустите `./check-runtime.sh`, затем `./kirizen --settings`. Обе сборки требуют системных библиотек и содержат только инструменты для снимков экрана и редактирования. Для AppImage нужна libfuse3. Если образ не монтируется, используйте архив.
- **Переход с 0.1.0** — Один раз скачайте обновление вручную. В старой версии этот номер зарезервирован для частной сборки. Закройте Kirizen и завершите работу фонового процесса. Сохраните прежнюю папку для отката. Для Windows Portable перенесите свои settings.ini, recorder.ini и папку истории в новую папку. В Linux данные XDG хранятся отдельно. Не заменяйте старые частные сборки.

### Early access · Ранний доступ

Windows recording can stall with Auto. Try software encoding. Audio, multi-monitor cursor exclusion and reserved shortcuts depend on the system. The activation latency goals remain open. Linux desktop qualification is pending. See [limitations and setup](https://github.com/Mai-kun/Kirizen/blob/v0.1.1/README.md) · [Инструкции и ограничения](https://github.com/Mai-kun/Kirizen/blob/v0.1.1/README.ru.md).

### Verification · Проверка

[Verification instructions](https://github.com/Mai-kun/Kirizen/blob/v0.1.1/docs/DISTRIBUTION.md#trust) · **update.json** and **update.json.sig** authenticate all four packages using the pinned Ed25519 key. **SHA256SUMS.txt** checks file integrity. **release-metadata.zip** contains the public key, dependency inventory and notices. Setup and AppImage upgrades are manual. Automatic installation is off by default.
