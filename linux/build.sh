#!/usr/bin/env bash
# Run from the repository root. Link a private Rust static library into the two
# native programs, leaving multimedia entirely out of the screenshot binary.
set -euo pipefail
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
# Keep local paths out of Rust panic locations in distributed binaries.
flags=()
if [[ -n ${CARGO_ENCODED_RUSTFLAGS:-} ]]; then
    IFS=$'\x1f' read -r -a flags <<< "$CARGO_ENCODED_RUSTFLAGS"
elif [[ -n ${RUSTFLAGS:-} ]]; then
    read -r -a flags <<< "$RUSTFLAGS"
fi
flags+=("--remap-path-prefix=$HOME=/build/profile" "--remap-path-prefix=$PWD=/build/kirizen"
        "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/build/cargo")
export CARGO_ENCODED_RUSTFLAGS
CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; printf '%s' "${flags[*]}")
out=${CARGO_TARGET_DIR:-target}/release
mkdir -p "$out"
if [[ ${1:-} == gate ]]; then
    cargo fmt --all -- --check
    cargo clippy --locked --release --lib -- -D warnings
    cargo test --locked --release --lib
fi
cargo rustc --release --locked --lib --crate-type staticlib
common=(linux/{main,common,settings,x11,portal,select}.c)
flags=(-std=gnu11 -O2 -Wall -Wextra -Werror -fstack-protector-strong -D_FORTIFY_SOURCE=2 -Wl,-z,relro,-z,now,--strip-debug -fPIE -pie)
base=(gtk+-3.0 gio-unix-2.0 xcb)
media=(libpipewire-0.3 libpulse)
for mode in KZ_LISTENER KZ_RECORDER; do
    defines=(-D"$mode")
    if [[ $mode == KZ_LISTENER ]]; then
        if [[ ${KIRIZEN_STILLS:-0} == 1 ]]; then
            defines+=(-DKZ_STILLS_ONLY)
        fi
        files=(linux/{actions,editor,history,listener,ocr}.c)
        name=kirizen
        deps=("${base[@]}")
    else
        files=(linux/{audio,engine,encode,pipe,record_ui,listener}.c)
        name=kirizen-recorder
        deps=("${base[@]}" "${media[@]}")
    fi
    echo "Linking $name"
    cc "${flags[@]}" "${defines[@]}" "${common[@]}" "${files[@]}" "$out/libkirizen.a" \
       $(pkg-config --cflags --libs "${deps[@]}") -lpthread -lm -ldl -o "$out/$name"
done
linked=$(readelf -d "$out/kirizen-recorder")
if grep -E 'NEEDED.*lib(avcodec|avformat|avutil|swscale|x264)\.' <<< "$linked"; then
    echo "Unexpected direct codec linkage in the recorder" >&2
    exit 1
fi
if [[ ${1:-} == gate ]]; then
    cc "${flags[@]}" -DKZ_AUDIO_TEST linux/audio.c $(pkg-config --cflags --libs libpulse) -o "$out/mixer-test"
    "$out/mixer-test"
    # Only the unshipped independent readers link to the development ABI.
    readers=(libavformat libavcodec libavutil libswscale)
    test_flags=(-DKZ_MEDIA_TEST)
    if [[ -n ${KIRIZEN_TEST_FFMPEG:-} ]]; then
        [[ $KIRIZEN_TEST_FFMPEG =~ ^/[a-zA-Z0-9._/-]+$ && -x $KIRIZEN_TEST_FFMPEG ]]
        test_flags+=("-DKZ_TEST_FFMPEG=\"$KIRIZEN_TEST_FFMPEG\"")
    fi
    cc "${flags[@]}" "${test_flags[@]}" linux/media_test.c linux/encode.c \
       $(pkg-config --cflags --libs glib-2.0 "${readers[@]}") -lm -o "$out/media-test"
    "$out/media-test"
    cc "${flags[@]}" linux/pipe_test.c $(pkg-config --cflags --libs libpipewire-0.3) -o "$out/pipe-test"
    "$out/pipe-test"
    cc "${flags[@]}" -DKZ_RECORDER linux/{prefs_test,settings,common,portal,x11,listener}.c \
       "$out/libkirizen.a" $(pkg-config --cflags --libs "${base[@]}") -lpthread -lm -ldl -o "$out/prefs-test"
    "$out/prefs-test"
    cc "${flags[@]}" "${test_flags[@]}" -DKZ_RECORDER linux/{worker_test,settings,common,portal,x11,engine,encode,pipe,audio,listener}.c \
       "$out/libkirizen.a" $(pkg-config --cflags --libs "${base[@]}" "${media[@]}" "${readers[@]}") -lpthread -lm -ldl -Wl,--wrap=audio_start,--wrap=audio_pull -o "$out/worker-test"
    if [[ -n ${KIRIZEN_TEST_FFMPEG:-} ]]; then
        # Keep the private path and test readers outside both package inputs.
        # Smoke tests resolve the recorder and worker-test beside kirizen.
        mkdir -p "$out/fixture-ui"
        cp "$out/kirizen" "$out/worker-test" "$out/fixture-ui/"
        cc "${flags[@]}" "${test_flags[@]}" -DKZ_RECORDER "${common[@]}" \
           linux/{audio,engine,encode,pipe,record_ui,listener}.c "$out/libkirizen.a" \
           $(pkg-config --cflags --libs "${base[@]}" "${media[@]}") -lpthread -lm -ldl \
           -o "$out/fixture-ui/kirizen-recorder"
    fi
fi
