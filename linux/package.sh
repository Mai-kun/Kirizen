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
base=kirizen-0.1.1-experimental-linux-x86_64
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
    python3 -B packaging/notices.py > "$native/THIRD_PARTY_NOTICES.txt"
    # Carry the host library license texts and retain dynamic replacement.
    for license in LGPL-2.1 LGPL-3 GPL-3; do
        cat "/usr/share/common-licenses/$license" >> "$native/THIRD_PARTY_NOTICES.txt"
    done
fi
XZ_OPT=-T1 tar --sort=name --owner=0 --group=0 --numeric-owner \
    -C "$work" -cJf "$out/$base.tar.xz" "$base"
(cd "$out" && sha256sum "$base.tar.xz" > SHA256SUMS)

# Append SquashFS without patching the ELF.
if [[ ${APPIMAGE_RUNTIME:-} != /* || ! -f $APPIMAGE_RUNTIME ]] || ! command -v mksquashfs >/dev/null; then
    echo "Native archive only. Supply APPIMAGE_RUNTIME and squashfs-tools." >&2
    exit 3
fi
app=$work/Kirizen.AppDir
(umask 022; mkdir -p "$app/usr/bin" "$app/usr/share/doc/kirizen")
install -m 755 "${programs[@]}" "$native/check-runtime.sh" "$app/usr/bin/"
install -m 644 "$native/LICENSE" "$native/THIRD_PARTY_NOTICES.txt" \
    "$native/USAGE.md" "$native/DEPENDENCIES.md" "$app/usr/share/doc/kirizen/"
runtime_docs=$(dirname "$APPIMAGE_RUNTIME")/runtime-notices.txt
if [[ ${KIRIZEN_STILLS:-} == 1 ]]; then
    echo "1efca4fa194d9fc5c346eed8875d8e9bc67aa1f15834b36d2720f7c3b9bf326a  $APPIMAGE_RUNTIME" | sha256sum --strict -c -
    echo "034d68be8a67c228d6e870ecba433b02bae72c786846315497b7e297c9866375  $runtime_docs" | sha256sum --strict -c -
fi
install -m 644 "$runtime_docs" "$app/usr/share/doc/kirizen/RUNTIME.txt"
install -m 755 linux/AppRun "$app/"
install -m 644 linux/io.github.kirizen.Kirizen.desktop linux/kirizen.svg "$app/"
echo 'X-AppImage-Version=0.1.1-experimental' >> "$app/io.github.kirizen.Kirizen.desktop"
cp "$app/kirizen.svg" "$app/.DirIcon"
mksquashfs "$app" "$work/stills.sqfs" -noappend -processors 2 -all-root -no-xattrs -comp zstd
cat "$APPIMAGE_RUNTIME" "$work/stills.sqfs" > "$work/$base.AppImage"
install -m 755 "$work/$base.AppImage" "$out/"
(cd "$out" && sha256sum "$base.AppImage" >> SHA256SUMS)
