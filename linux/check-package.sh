#!/usr/bin/env bash
# Private build only. Execute the local product after comparing payloads.
set -euo pipefail
umask 077
bin=$(realpath "$1")
out=$(realpath "$2")
base=kirizen-0.1.0-experimental-linux-x86_64
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
(cd "$out" && sha256sum --strict -c SHA256SUMS)
tar -C "$tmp" -xJf "$out/$base.tar.xz"
app=$out/$base.AppImage
(cd "$tmp" && "$app" --appimage-extract >/dev/null)
native="$tmp/$base"
image="$tmp/squashfs-root"
for folder in "$native" "$image/usr/bin"; do
    cmp linux/check-runtime.sh "$folder/check-runtime.sh"
done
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
{ cat "linux/$desktop"; echo 'X-AppImage-Version=0.1.0-experimental'; } | cmp - "$image/$desktop"
echo "Both binary pairs, documents, licenses and AppDir entry assets match"
env=(env -i HOME="$tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="$tmp" PULSE_SERVER="unix:$tmp/none")
"${env[@]}" "$native/check-runtime.sh"
"${env[@]}" "$app" --appimage-extract-and-run --check-runtime
# Controlled missing-binary fixture. No change to either distribution.
mkdir "$tmp/partial"
cp "$native/check-runtime.sh" "$tmp/partial/"
if "${env[@]}" "$tmp/partial/check-runtime.sh" >"$tmp/missing" 2>&1; then exit 1; fi
grep -Fq 'Missing or not executable: kirizen-recorder' "$tmp/missing"
echo "Missing component reported"
rc=0
"${env[@]}" timeout 20 "$image/AppRun" --history || rc=$?
[[ $rc == 1 ]]
echo "AppRun returned the headless child failure status"
# Isolate the shell protocol from GTK. A simulated child retains only
# descriptor 4 for one second after its launcher has returned status 17.
lease="$tmp/test AppDir"
mkdir -p "$lease/usr/bin"
cp "$image/AppRun" "$lease/"
cat >"$lease/usr/bin/kirizen" <<'SH'
#!/bin/sh
set -eu
[ "$KIRIZEN_APPIMAGE_LEASE" = 1 ] && [ -p /proc/self/fd/4 ] || exit 2
(sleep 1 && touch "$HOME/completed") >/dev/null 2>&1 &
exit 17
SH
chmod 755 "$lease/usr/bin/kirizen"
rc=0
"${env[@]}" timeout 20 "$lease/AppRun" --listen || rc=$?
[[ $rc == 17 && -f $tmp/completed ]]
echo "AppRun held simulated child lease and preserved launcher status"
"${env[@]}" "$native/kirizen" --diagnose
"${env[@]}" "$native/kirizen-recorder" --diagnose
"${env[@]}" "$app" --appimage-extract-and-run --diagnose
rc=0
"${env[@]}" "$native/kirizen" --capture || rc=$?
[[ $rc == 1 ]]
echo "headless capture refused"
