#!/bin/sh
# For a trusted local Kirizen distribution only. Check both tools separately.
set -eu
case "$0" in
    */*) here=${0%/*} ;;
    *) here=. ;;
esac
cd -P -- "$here"
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in
    ru*) missing="Файл отсутствует или недоступен для запуска"
         stills="В этой сборке нет программы записи."
         codec="Для записи нужен /usr/bin/ffmpeg. MP4 требует вывод fd. Для GIF подходит и pipe."
         update="Установка обновлений через настройки недоступна"
         advice="Проверьте системные библиотеки в DEPENDENCIES.md. Для снимков экрана видеокодеки не нужны." ;;
    *)   missing="Missing or not executable"
         stills="This installation does not include the recorder."
         codec="Recording needs /usr/bin/ffmpeg. MP4 requires fd output. GIF can also use pipe output."
         update="Installing updates through Settings unavailable"
         advice="Check host libraries in DEPENDENCIES.md. Screenshots do not require recording codecs." ;;
esac
loader=/lib64/ld-linux-x86-64.so.2
if [ ! -x "$loader" ]; then
    printf '%s: %s\n%s\n' "$missing" "$loader" "$advice" >&2
    exit 1
fi
failed=0
if [ -x ./kirizen-recorder ] && [ ! -x /usr/bin/ffmpeg ]; then
    printf '%s\n' "$codec" >&2
fi
for target in kirizen kirizen-recorder; do
    if [ "$target" = kirizen-recorder ] && [ ! -e "./$target" ] && [ ! -L "./$target" ]; then
        printf '%s\n' "$stills"
        continue
    fi
    if [ ! -f "./$target" ] || [ ! -x "./$target" ] || [ -L "./$target" ]; then
        printf '%s: %s\n' "$missing" "$target" >&2
        failed=1
    elif "$loader" --list "./$target" >/dev/null; then
        printf '%s ELF OK\n' "$target"
    else
        # Preserve the loader's actual SONAME or version error on stderr.
        printf '%s ELF ERROR\n' "$target" >&2
        failed=1
    fi
done
for tool in /usr/bin/curl /usr/bin/xz; do
    if [ ! -f "$tool" ] || [ ! -x "$tool" ]; then
        printf '%s: %s (%s)\n' "$missing" "$tool" "$update" >&2
    fi
done
if [ "$failed" -ne 0 ]; then
    printf '%s\n' "$advice" >&2
    exit 1
fi
