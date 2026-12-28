#!/usr/bin/env bash
# Build the reviewed x86-64 Type 2 loader. Work in a private local directory.
# Inputs and download sources are described in docs/APPIMAGE.md.
set -euo pipefail
umask 077
cd "$1"
sha256sum --strict -c - <<'HASHES'
e90a7685e1e11cd422bbc9cc0032c975ef9ca998e3c3708050c1c5134286f618  runtime.c
3d62a1eaa49c62569927a668d1c62d4b6ebf94a14db9b39ef99ea3d14cd79ab2  data_sections.ld
db0238c5981dabbd80ee09ae15387f390091668ca060a7bc38047912491443d3  squashfuse-0.5.2.tar.gz
cfa8460d23b5143d14bb336b3008784df72a5e9fc32057ec1dc85beadca9aecb  libfuse3-dev_3.14.0-5build1_amd64.deb
HASHES
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
dpkg-deb -x libfuse3-dev_3.14.0-5build1_amd64.deb "$work/headers"
mkdir "$work/squashfuse"
tar xzf squashfuse-0.5.2.tar.gz --strip-components=1 -C "$work/squashfuse"
# Fixed Linux x86-64 configuration. The package uses zstd, no LZO support.
cat >"$work/squashfuse/config.h" <<'CONFIG'
#pragma once
#define FUSE_USE_VERSION 32
#define HAVE_ASM_BYTEORDER_H 1
#define HAVE_DECL_FUSE_ADD_DIRENT 0
#define HAVE_DECL_FUSE_ADD_DIRENTRY 1
#define HAVE_DECL_FUSE_CMDLINE_HELP 1
#define HAVE_DECL_FUSE_DAEMONIZE 1
#define HAVE_DECL_FUSE_SESSION_REMOVE_CHAN 0
#define HAVE_ENDIAN_H 1
#define HAVE_LINUX_TYPES_LE16 1
#define HAVE_STDINT_H 1
#define HAVE_SYS_SYSMACROS_H 1
#define HAVE_ZSTD_H 1
#define HAVE_ZLIB_H 1
#define HAVE_UNISTD_H 1
#define HAVE_LIBPTHREAD 1
#define PACKAGE "squashfuse"
#define PACKAGE_NAME "squashfuse"
#define PACKAGE_STRING "squashfuse 0.5.2"
#define PACKAGE_VERSION "0.5.2"
#define VERSION "0.5.2"
CONFIG
(cd "$work/squashfuse"; SED=sed sh gen_swap.sh squashfs_fs.h)
# Drop upstream's static marker and describe actual dynamic linkage in help.
sed '1,/INSERT AFTER .interp;/d' data_sections.ld > "$work/loader.ld"
sed '
    /^int main(int argc/i\
static void kirizen_pin(const char *path, int flags, int slot) {\
    int fd = open(path, O_RDONLY | flags);\
    if (fd < 0 || dup2(fd, slot) != slot) exit(EXIT_FAILURE);\
    if (fd != slot) close(fd);\
}\
static void kirizen_launch(const char *root) {\
    kirizen_pin("/proc/self/exe", 0, 6);\
    kirizen_pin(root, O_DIRECTORY | O_NOFOLLOW, 7);\
    if (setenv("KIRIZEN_APPIMAGE_PINNED", "1", 1)) exit(EXIT_FAILURE);\
}
    /execv(apprun_path, new_argv);/i\            kirizen_launch(prefix);
    /execv(filename, real_argv);/i\        kirizen_launch(mount_dir); close(1023);
    s/child_argv\[3\] = dir;/child_argv[3] = appimage_path;/
    /char argv0_path\[PATH_MAX\];/a\    if (getenv("TARGET_APPIMAGE") || !argv[0] || strlen(argv[0]) >= PATH_MAX) exit(EXIT_FAILURE);
    /fullpath\[len\] =/i\        if ((size_t)len > sizeof(fullpath)-8) exit(EXIT_FAILURE);
    /strcpy(portable_home_dir, basepath);/i\    if (strlen(basepath) > sizeof(portable_config_dir)-8) exit(EXIT_FAILURE);
    /if (!extract_appimage(appimage_path, "squashfs-root/i\        if (mkdir("squashfs-root", 0700) != 0) exit(EXIT_FAILURE);
    /strcat(strcat(prefixed_path_to_extract/i\                if (strlen(prefix) + strlen(trv.path) >= sizeof(prefixed_path_to_extract)) exit(EXIT_FAILURE);
    s/^                            fwrite(buf, 1, bytes_at_a_time, f);/                            if (fwrite(buf, 1, bytes_at_a_time, f) != bytes_at_a_time) exit(EXIT_FAILURE);/
    s/^                        fflush(f);/                        if (fflush(f)) exit(EXIT_FAILURE);/
    s/^                        fclose(f);/                        if (fclose(f)) exit(EXIT_FAILURE);/
    s/strcpy(temp_base, getenv("TMPDIR"));/if (TMPDIR[0] != 47 || strlen(TMPDIR) >= sizeof(temp_base)) exit(EXIT_FAILURE); else strcpy(temp_base, TMPDIR);/
    s/new_argv\[argc\];/new_argv[argc+1];/
    /char\* hexlified_digest = NULL;/,/free(hexlified_digest);/c\
        char *prefix = malloc(strlen(temp_base) + sizeof("/kirizen-XXXXXX"));\
        if (!prefix) exit(EXIT_FAILURE);\
        strcpy(prefix, temp_base);\
        strcat(prefix, "/kirizen-XXXXXX");\
        if (!mkdtemp(prefix)) exit(EXIT_FAILURE);
    s/fread(buffer, length, sizeof(char), f);/if (!buffer || fread(buffer, 1, length, f) != length) { free(buffer); fclose(f); return NULL; }/
    s/^        read(keepalive_pipe\[0\], .c, 1);/        if (read(keepalive_pipe[0], \&c, 1) < 0) return 1;/
    /fullpath\[length\] =/i\        if ((size_t)length >= sizeof(fullpath)) exit(EXIT_FAILURE);
    s/sprintf(portable_dir, "%s.%s", fullpath, name);/if (snprintf(portable_dir, sizeof(portable_dir), "%s.%s", fullpath, name) >= (int)sizeof(portable_dir)) exit(EXIT_FAILURE);/
    /\* musl libc, licensed/,+1d; s/This executable contains code from/This executable uses libraries and code from/' runtime.c > "$work/runtime.c"
(
    cd "$work"
    cc -Werror -std=gnu11 -Os -D_FILE_OFFSET_BITS=64 -DGIT_COMMIT='"fedfad51acc2860b2916a1eef32ba4a500ff31ef-kirizen-dynamic"' \
        -I. -Isquashfuse -Iheaders/usr/include/fuse3 -fPIE -pie -ffunction-sections \
        -fdata-sections -fstack-protector-strong -Wl,--gc-sections,-z,relro,-z,now -T loader.ld \
        runtime.c squashfuse/{swap,cache,table,dir,file,fs,decompress,xattr,hash,stack,traverse,util,nonstd-pread,nonstd-stat,cache_mt,fuseprivate,nonstd-makedev,nonstd-enoattr,stat,ll,ll_inode,nonstd-daemon}.c \
        -pthread -l:libfuse3.so.3 -lzstd -lz -o runtime
    strip --strip-unneeded runtime
    printf 'AI\002' | dd of=runtime bs=1 count=3 seek=8 conv=notrunc status=none
    readelf -d runtime | grep NEEDED
    ./runtime --appimage-version
)
install -m 755 "$work/runtime" runtime-kirizen
{ echo 'AppImage type2-runtime (MIT), Copyright (c) 2004-23 probonopd'
  echo 'https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef'
  echo 'Squashfuse 0.5.2 https://github.com/vasi/squashfuse/tree/0.5.2'
  head -33 runtime.c; cat "$work/squashfuse/LICENSE"; } >runtime-notices.txt
sha256sum runtime-kirizen runtime-notices.txt
