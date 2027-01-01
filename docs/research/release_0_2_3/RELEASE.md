# Kirizen v0.2.3 · Stable

## Restore Windows hotkeys

After stopping the listener with **Ctrl+Alt+F9**, open **Settings → General** and choose **Start listener**. If Settings is already open, you can stay there. Use **Restart listener** to reload saved shortcuts or **Retry** after correcting a startup error. The status shows whether the listener responded. These actions leave your sign-in, tray and shortcut preferences unchanged.

- Fixed **Apply** sometimes ignoring an explicit request to enable background mode after the listener stopped.
- **Hotkeys** refreshes automatically. Windows Snipping Tool often reserves **Win+Shift+S**. Optional fallback interception may help.

**Updating** · In v0.2.2, check **Settings → About** on Stable or Early access. Back up your settings and files first. Portable supports verified updates. Installed copies require verified manual Setup. Close Kirizen and stop the listener before running Setup in the same folder with the same permissions. Windows executables lack Authenticode signatures. Both Linux downloads remain experimental.

## Восстановление горячих клавиш в Windows

После остановки фонового режима сочетанием **Ctrl+Alt+F9** откройте **Настройки → Общие** и нажмите **Запустить**. Если окно уже открыто, закрывать его не нужно. Кнопка **Перезапустить** загружает сохранённые сочетания. После устранения ошибки нажмите **Повторить**. Статус показывает, ответил ли фоновый процесс. Настройки автозапуска, значка в трее и сочетаний клавиш сохраняются.

- Исправлена ошибка, из-за которой кнопка **Применить** иногда не включала фоновый режим после его остановки.
- Статус горячих клавиш обновляется автоматически. **Win+Shift+S** часто занимают «Ножницы» Windows. Может помочь дополнительный режим перехвата.

**Обновление** · В v0.2.2 проверьте обновления в разделе «О программе» на стабильном канале или канале раннего доступа. Сначала сохраните резервную копию настроек и файлов. Переносная версия поддерживает проверяемые обновления. Для установленной версии закройте Kirizen, остановите фоновый режим и вручную запустите проверенный установщик с прежними правами в той же папке. У файлов Windows нет подписи Authenticode. Оба пакета Linux остаются экспериментальными.
