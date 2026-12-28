#!/usr/bin/env bash
# Lead-only managed integration test. Inputs are a trusted private package
# extraction and the prebuilt release Rust library. No desktop or real files.
set -euo pipefail
umask 077
tools=$(realpath "$1")
lib=$(realpath "$2")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
[[ -x $tools/usr/bin/tesseract && $tools =~ ^/[a-zA-Z0-9._/-]+$ ]]
cat > "$work/engine" <<EOF
#!/bin/sh
export LD_LIBRARY_PATH="$tools/usr/lib/x86_64-linux-gnu"
export TESSDATA_PREFIX="$tools/usr/share/tesseract-ocr/5/tessdata"
exec "$tools/usr/bin/tesseract" "\$@"
EOF
chmod 700 "$work/engine"
# Only redirect the executable in a throwaway test translation unit.
grep -Fxq '#define ENGINE "/usr/bin/tesseract"' linux/ocr.c
sed "s|^#define ENGINE .*|#define ENGINE \"$work/engine\"|" linux/ocr.c > "$work/test.c"
cat >> "$work/test.c" <<'EOF'

int russian;
int main(void) {
    const char *langs[]={"eng","rus"};
    const char *labels[]={"Screen capture","Привет мир"};
    for (int i=0;i<2;++i) {
        g_assert_true(ocr_available(langs[i]));
        cairo_surface_t *s=cairo_image_surface_create(CAIRO_FORMAT_RGB24,720,150);
        cairo_t *cr=cairo_create(s);
        cairo_set_source_rgb(cr,1,1,1);
        cairo_paint(cr);
        cairo_set_source_rgb(cr,0,0,0);
        cairo_select_font_face(cr,"DejaVu Sans",CAIRO_FONT_SLANT_NORMAL,CAIRO_FONT_WEIGHT_NORMAL);
        cairo_set_font_size(cr,62);
        cairo_move_to(cr,35,98);
        cairo_show_text(cr,labels[i]);
        cairo_surface_flush(s);
        g_assert_cmpint(cairo_status(cr),==,CAIRO_STATUS_SUCCESS);
        Doc *doc=doc_crop(cairo_image_surface_get_data(s),720*150*4,720,150,
                          (Box){0,0,720,150},NULL,0);
        g_assert_nonnull(doc);
        cairo_destroy(cr);
        cairo_surface_destroy(s);
        int cancelled=0;
        g_autofree char *text=execute(doc,langs[i],NULL,&cancelled);
        doc_drop(doc);
        g_assert_nonnull(text);
        g_assert_cmpstr(g_strstrip(text),==,labels[i]);
        g_print("Offline %s exact text OK\n",langs[i]);
    }
    return 0;
}
EOF
cc -std=gnu11 -O2 -Wall -Wextra -Werror -Ilinux -ffunction-sections -Wl,--gc-sections \
    "$work/test.c" "$lib" $(pkg-config --cflags --libs gtk+-3.0 gio-unix-2.0) \
    -lm -ldl -lpthread -o "$work/check"
"$work/check"
