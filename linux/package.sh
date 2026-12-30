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
base=kirizen-0.2.0-experimental-linux-x86_64
[[ $(uname -m) == x86_64 && $(uname -s) == Linux ]]
programs=("$bin/kirizen")
if [[ ${KIRIZEN_STILLS:-} != 1 ]]; then programs+=("$bin/kirizen-recorder"); fi
for exe in "${programs[@]}"; do
    [[ -f $exe && ! -L $exe && -x $exe ]]
done
mkdir -- "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
# The 0.1.1 client accepts exactly the original six names under this stem.
# Ship the same launcher and documents in the migration and full archives.
native=$work/$base
mkdir -m 755 "$native"
install -m 755 "$bin/kirizen" linux/check-runtime.sh "$native/"
python3 -B packaging/binary_privacy.py "${programs[@]}"
install -m 644 LICENSE THIRD_PARTY_NOTICES.txt linux/USAGE.md linux/DEPENDENCIES.md "$native/"
{
    python3 -B packaging/notices.py > "$native/THIRD_PARTY_NOTICES.txt"
    # Carry the host library license texts and retain dynamic replacement.
    for license in LGPL-2.1 LGPL-3 GPL-3; do
        cat "/usr/share/common-licenses/$license" >> "$native/THIRD_PARTY_NOTICES.txt"
    done
}
pack_native() {
    XZ_OPT=-T1 tar --sort=name --owner=0 --group=0 --numeric-owner \
        -C "$work" -cJf "$out/$1.tar.xz" "$1"
    (cd "$out" && sha256sum "$1.tar.xz" >> SHA256SUMS)
}
pack_native "$base"
if [[ ${KIRIZEN_STILLS:-} != 1 ]]; then
    mkdir -m 755 "$work/$base-full"
    cp -p -- "$native"/* "$work/$base-full/"
    install -m 755 "$bin/kirizen-recorder" "$work/$base-full/"
    pack_native "$base-full"
fi

# Append SquashFS without patching the ELF.
if [[ ${APPIMAGE_RUNTIME:-} != /* || ! -f $APPIMAGE_RUNTIME ]] || ! command -v mksquashfs >/dev/null; then
    echo "Native packaging only. Supply APPIMAGE_RUNTIME and squashfs-tools." >&2
    exit 3
fi
app=$work/Kirizen.AppDir
(umask 022; mkdir -p "$app/usr/bin" "$app/usr/share/doc/kirizen")
install -m 755 "${programs[@]}" "$native/check-runtime.sh" "$app/usr/bin/"
install -m 644 "$native/LICENSE" "$native/THIRD_PARTY_NOTICES.txt" \
    "$native/USAGE.md" "$native/DEPENDENCIES.md" "$app/usr/share/doc/kirizen/"
runtime_docs=$(dirname "$APPIMAGE_RUNTIME")/runtime-notices.txt
{
    echo "04e08a3f8b279cf48ededb5773a99f1e578f7bcb4c3ffc48213a9c79a96e4ebf  $APPIMAGE_RUNTIME" | sha256sum --strict -c -
    echo "034d68be8a67c228d6e870ecba433b02bae72c786846315497b7e297c9866375  $runtime_docs" | sha256sum --strict -c -
}
install -m 644 "$runtime_docs" "$app/usr/share/doc/kirizen/RUNTIME.txt"
install -m 755 linux/AppRun "$app/"
install -m 644 linux/io.github.kirizen.Kirizen.desktop linux/kirizen.svg "$app/"
echo 'X-AppImage-Version=0.2.0-experimental' >> "$app/io.github.kirizen.Kirizen.desktop"
cp "$app/kirizen.svg" "$app/.DirIcon"
mksquashfs "$app" "$work/kirizen.sqfs" -noappend -processors 2 -all-root -no-xattrs -comp zstd
cat "$APPIMAGE_RUNTIME" "$work/kirizen.sqfs" > "$work/$base.AppImage"
install -m 755 "$work/$base.AppImage" "$out/"
(cd "$out" && sha256sum "$base.AppImage" >> SHA256SUMS)
