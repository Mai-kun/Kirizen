#!/usr/bin/env bash
# From the repository root, after building both Linux programs.
# bash linux/package.sh /path/to/bin /fresh/absolute/output
set -euo pipefail
umask 077
if [[ $# != 2 || $2 != /* || ! -d $1 ]]; then
    echo "Expected a binary directory and a fresh absolute output directory" >&2
    exit 2
fi
bin=$1
out=$2
base=kirizen-0.1.0-experimental-linux-x86_64
[[ $(uname -m) == x86_64 && $(uname -s) == Linux ]]
programs=("$bin/kirizen")
if [[ ${KIRIZEN_STILLS:-} != 1 ]]; then programs+=("$bin/kirizen-recorder"); fi
for exe in "${programs[@]}"; do
    [[ -f $exe && ! -L $exe && -x $exe ]]
done
mkdir -- "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
native=$work/$base
mkdir -m 755 "$native"
install -m 755 "${programs[@]}" linux/check-runtime.sh "$native/"
python3 -B packaging/binary_privacy.py "${programs[@]}"
install -m 644 LICENSE THIRD_PARTY_NOTICES.txt linux/USAGE.md linux/DEPENDENCIES.md "$native/"
if [[ ${KIRIZEN_STILLS:-} == 1 ]]; then
    # Carry the host library license texts and retain dynamic replacement.
    for license in LGPL-2.1 LGPL-3 GPL-3; do
        cat "/usr/share/common-licenses/$license" >> "$native/THIRD_PARTY_NOTICES.txt"
    done
fi
XZ_OPT=-T1 tar --sort=name --owner=0 --group=0 --numeric-owner \
    -C "$work" -cJf "$out/$base.tar.xz" "$base"
(cd "$out" && sha256sum "$base.tar.xz" > SHA256SUMS)

if [[ ${KIRIZEN_STILLS:-} == 1 ]]; then exit 0; fi
# The tools and runtime must be pre-provisioned, offline and reviewed.
# Only the runtime is embedded. Keep native packaging useful if absent.
if [[ ${APPIMAGETOOL:-} != /* || ${APPIMAGE_RUNTIME:-} != /* ||
      ! -x $APPIMAGETOOL || ! -f $APPIMAGE_RUNTIME ]]; then
    echo "Native archive only. Supply absolute APPIMAGETOOL and APPIMAGE_RUNTIME paths." >&2
    exit 3
fi
app=$work/Kirizen.AppDir
(umask 022; mkdir -p "$app/usr/bin" "$app/usr/share/doc/kirizen")
install -m 755 "$native/kirizen" "$native/kirizen-recorder" "$native/check-runtime.sh" "$app/usr/bin/"
install -m 644 "$native/LICENSE" "$native/THIRD_PARTY_NOTICES.txt" \
    "$native/USAGE.md" "$native/DEPENDENCIES.md" "$app/usr/share/doc/kirizen/"
install -m 755 linux/AppRun "$app/"
install -m 644 linux/io.github.kirizen.Kirizen.desktop linux/kirizen.svg "$app/"
(
    cd "$work"
    ARCH=x86_64 VERSION=0.1.0-experimental "$APPIMAGETOOL" --appimage-extract-and-run \
        --runtime-file "$APPIMAGE_RUNTIME" --no-appstream \
        --mksquashfs-opt=-processors --mksquashfs-opt=2 \
        "$app" "$base.AppImage"
    chmod 755 "$base.AppImage"
    install -m 755 "$base.AppImage" "$out/"
)
(cd "$out" && sha256sum "$base.AppImage" >> SHA256SUMS)
