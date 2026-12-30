#!/usr/bin/env bash
# Lead-only qualification. Execute the local product after comparing payloads.
set -euo pipefail
umask 077
bin=$(realpath "$1")
out=$(realpath "$2")
base=kirizen-0.2.0-experimental-linux-x86_64
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
archives=("$base")
if [[ ${KIRIZEN_STILLS:-} != 1 ]]; then archives+=("$base-full"); fi
# Verify every expected digest and the updater's exact tar contract before
# extracting anything. No archive or checksum entry selects a local path.
python3 -IB - "$out" "${archives[@]}" <<'PY'
from pathlib import Path
import sys

sys.path.insert(0, str(Path("packaging").resolve()))
import manifest132 as release

directory = Path(sys.argv[1])
stems = sys.argv[2:]
names = [stem + ".tar.xz" for stem in stems] + [stems[0] + ".AppImage"]
release.candidate.check_directory(directory, [*names, "SHA256SUMS"])
sums = []
for name in names:
    data = release.read(directory / name, release.MAX_FILE)
    sums.append(f"{release.sha(data)}  {name}\n")
    if name.endswith(".tar.xz"):
        stem = name.removesuffix(".tar.xz")
        release.native(data, stem, stills=stem == stems[0])
if release.read(directory / "SHA256SUMS", 4096) != "".join(sums).encode():
    raise SystemExit("Package checksums differ")
PY
for stem in "${archives[@]}"; do
    tar -C "$tmp" -xJf "$out/$stem.tar.xz"
done
app=$out/$base.AppImage
cmp -n "$(stat -c %s "$APPIMAGE_RUNTIME")" "$APPIMAGE_RUNTIME" "$app"
(cd "$tmp" && "$app" --appimage-extract >/dev/null)
bridge="$tmp/$base"
native="$bridge"
if [[ ${KIRIZEN_STILLS:-} != 1 ]]; then
    native="$tmp/$base-full"
    for f in LICENSE THIRD_PARTY_NOTICES.txt USAGE.md DEPENDENCIES.md check-runtime.sh kirizen; do
        cmp "$bridge/$f" "$native/$f"
    done
fi
image="$tmp/squashfs-root"
for folder in "$native" "$image/usr/bin"; do
    cmp linux/check-runtime.sh "$folder/check-runtime.sh"
done
programs=(kirizen)
notices=THIRD_PARTY_NOTICES.txt
if [[ ${KIRIZEN_STILLS:-} == 1 ]]; then
    [[ ! -e $native/kirizen-recorder && ! -e $image/usr/bin/kirizen-recorder ]]
else
    programs+=(kirizen-recorder)
fi
{
    notices=$tmp/THIRD_PARTY_NOTICES.txt
    python3 -B packaging/notices.py > "$notices"
    for license in LGPL-2.1 LGPL-3 GPL-3; do
        cat "/usr/share/common-licenses/$license" >> "$notices"
    done
}
cmp "$(dirname "$APPIMAGE_RUNTIME")/runtime-notices.txt" "$image/usr/share/doc/kirizen/RUNTIME.txt"
for f in "${programs[@]}"; do
    cmp "$bin/$f" "$native/$f"
    cmp "$bin/$f" "$image/usr/bin/$f"
    sha256sum "$bin/$f"
done
for f in LICENSE "$notices" linux/DEPENDENCIES.md linux/USAGE.md; do
    name=$(basename "$f")
    cmp "$f" "$native/$name"
    cmp "$f" "$image/usr/share/doc/kirizen/$name"
done
for f in AppRun kirizen.svg; do
    cmp "linux/$f" "$image/$f"
done
desktop=io.github.kirizen.Kirizen.desktop
cmp linux/kirizen.svg "$image/.DirIcon"
{ cat "linux/$desktop"; echo 'X-AppImage-Version=0.2.0-experimental'; } | cmp - "$image/$desktop"
echo "Program files, documents, licenses and AppDir entry assets match"
env=(env -i HOME="$tmp" PATH=/usr/bin:/bin LANG=C.UTF-8 XDG_RUNTIME_DIR="$tmp" PULSE_SERVER="unix:$tmp/none")
if [[ $native != "$bridge" ]]; then
    "${env[@]}" "$bridge/check-runtime.sh" > "$tmp/migration"
    grep -Fq 'This installation does not include the recorder.' "$tmp/migration"
    "${env[@]}" "$bridge/kirizen" --diagnose
    echo "Migration launcher and shared files match the full archive"
fi
"${env[@]}" "$native/check-runtime.sh"
"${env[@]}" "$app" --appimage-extract-and-run --check-runtime
# Controlled missing-binary fixture. No change to either distribution.
mkdir "$tmp/partial"
cp "$native/check-runtime.sh" "$tmp/partial/"
if "${env[@]}" "$tmp/partial/check-runtime.sh" >"$tmp/missing" 2>&1; then exit 1; fi
grep -Fq 'Missing or not executable: kirizen' "$tmp/missing"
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
if [[ -x $native/kirizen-recorder ]]; then "${env[@]}" "$native/kirizen-recorder" --diagnose; fi
"${env[@]}" "$app" --appimage-extract-and-run --diagnose
rc=0
"${env[@]}" "$native/kirizen" --capture || rc=$?
[[ $rc == 1 ]]
echo "headless capture refused"
