#!/usr/bin/env bash
# Private build only. Execute the local product after comparing payloads.
set -euo pipefail
umask 077
bin=$(realpath "$1")
out=$(realpath "$2")
base=kirizen-0.1.1-experimental-linux-x86_64
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
(cd "$out" && sha256sum --strict -c SHA256SUMS)
tar -C "$tmp" -xJf "$out/$base.tar.xz"
app=$out/$base.AppImage
(cd "$tmp" && "$app" --appimage-extract >/dev/null)
native="$tmp/$base"
image="$tmp/squashfs-root"
for f in kirizen kirizen-recorder; do
    cmp "$bin/$f" "$native/$f"
    cmp "$bin/$f" "$image/usr/bin/$f"
    sha256sum "$bin/$f"
done
for f in LICENSE THIRD_PARTY_NOTICES.txt linux/DEPENDENCIES.md linux/USAGE.md; do
    name=$(basename "$f")
    cmp "$f" "$native/$name"
    cmp "$f" "$image/usr/share/doc/kirizen/$name"
done
for f in AppRun kirizen.svg; do
    cmp "linux/$f" "$image/$f"
done
desktop=io.github.kirizen.Kirizen.desktop
# appimagetool appends VERSION to the launcher inside the image.
{ cat "linux/$desktop"; echo 'X-AppImage-Version=0.1.1-experimental'; } | cmp - "$image/$desktop"
echo "Both binary pairs, documents, licenses and AppDir entry assets match"
env=(env -i HOME="$tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="$tmp" PULSE_SERVER="unix:$tmp/none")
"${env[@]}" "$native/kirizen" --diagnose
"${env[@]}" "$native/kirizen-recorder" --diagnose
"${env[@]}" "$app" --appimage-extract-and-run --diagnose
rc=0
"${env[@]}" "$native/kirizen" --capture || rc=$?
[[ $rc == 1 ]]
echo "headless capture refused"
