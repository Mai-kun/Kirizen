// One local XCB connection per explicitly requested root frame. No shared Xlib
// error handler, persistent polling or surviving shared-memory segment.
#include "kz.h"
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/uio.h>
#include <xcb/xcb.h>
#include <xcb/xcbext.h>
#include <X11/extensions/randrproto.h>
#include <X11/extensions/xfixesproto.h>

static xcb_extension_t randr = { RANDR_NAME, 0 };
static xcb_extension_t fixes = { XFIXES_NAME, 0 };

// The build baseline has XCB core and the public X.Org protocol headers,
// without libxcb-randr-dev or libxcb-xfixes-dev. Only fixed-size requests
// divisible by four use this helper. XCB owns the two preceding iovecs.
static void *reply(xcb_connection_t *c, xcb_extension_t *ext, uint8_t opcode,
                   void *request, size_t size) {
    const xcb_protocol_request_t desc = { 1, ext, opcode, 0 };
    struct iovec vec[3] = { [2] = { request, size } };
    unsigned seq = xcb_send_request(c, XCB_REQUEST_CHECKED, vec + 2, &desc);
    return seq ? xcb_wait_for_reply(c, seq, NULL) : NULL;
}

static xcb_connection_t *local_root(xcb_screen_t **screen) {
    const char *display = getenv("DISPLAY");
    const char *session = getenv("XDG_SESSION_TYPE");
    const char *wl = getenv("WAYLAND_DISPLAY");
    if (!display || (wl && *wl) || getenv("WAYLAND_SOCKET") ||
        (session && !strcasecmp(session, "wayland"))) return NULL;
    if (!strncmp(display, "unix/", 5)) display += 5;
    else if (!strncmp(display, "unix", 4)) display += 4;
    if (*display != ':') return NULL;
    size_t n = strspn(display + 1, "0123456789");
    const char *end = display + 1 + n;
    if (!n || n > 5) return NULL;
    if (*end == '.') {
        size_t digits = strspn(++end, "0123456789");
        if (!digits || digits > 3) return NULL;
        end += digits;
    }
    if (*end) return NULL;

    // Explicit unix/ transport prevents TCP fallback, even for a local name.
    char name[16] = "unix/";
    memcpy(name + 5, display, (size_t)(end - display) + 1);
    int number = 0;
    xcb_connection_t *c = xcb_connect(name, &number);
    if (!c) return NULL;
    if (!xcb_connection_has_error(c)) {
        xcb_screen_iterator_t it = xcb_setup_roots_iterator(xcb_get_setup(c));
        while (it.rem && number-- > 0) xcb_screen_next(&it);
        xcb_query_extension_reply_t *r = xcb_query_extension_reply(
            c, xcb_query_extension(c, 8, "XWAYLAND"), NULL);
        int native = r && !r->present;
        free(r);
        if (native && it.rem) {
            *screen = it.data;
            return c;
        }
    }
    xcb_disconnect(c);
    return NULL;
}

int x11_available(void) {
    xcb_screen_t *s;
    xcb_connection_t *c = local_root(&s);
    if (!c) return 0;
    xcb_disconnect(c);
    return 1;
}

// Frame-local identity for previous-region and recording invalidation. It is
// never a security token. Include output IDs, positions and change timestamp.
static uint64_t mix(uint64_t id, uint32_t v) {
    return (id ^ v) * UINT64_C(1099511628211);
}

static int topology(xcb_connection_t *c, xcb_screen_t *s, Frame *f) {
    xcb_get_geometry_reply_t *g = xcb_get_geometry_reply(
        c, xcb_get_geometry(c, s->root), NULL);
    if (!g) return 0;
    f->w = g->width;
    f->h = g->height;
    free(g);
    if (!f->w || !f->h || f->w > 16384 || f->h > 16384 ||
        (size_t)f->w * f->h > (32u << 20)) return 0;
    uint64_t id = mix(mix(s->root, f->w), f->h);
    for (const char *p = getenv("DISPLAY"); p && *p; ++p) id = mix(id, (unsigned char)*p);
    f->topology = id;
    const xcb_query_extension_reply_t *rr = xcb_get_extension_data(c, &randr);
    if (!rr) return 0;
    if (!rr->present) return 1; // Root-only capture, no monitor suggestions.
    xRRQueryVersionReq ver = { .majorVersion = 1, .minorVersion = 5 };
    xRRQueryVersionReply *v = reply(c, &randr, X_RRQueryVersion, &ver, sizeof(ver));
    if (!v) return 0;
    int capable = v->majorVersion > 1 || (v->majorVersion == 1 && v->minorVersion >= 5);
    free(v);
    if (!capable) return 1;
    xRRGetMonitorsReq req = { .window = s->root, .get_active = 1 };
    xRRGetMonitorsReply *r = reply(c, &randr, X_RRGetMonitors, &req, sizeof(req));
    if (!r) return 0;
    int valid = r->nmonitors && r->nmonitors <= 64 && r->noutputs <= 1024 &&
                r->length == r->nmonitors * (sizeof(xRRMonitorInfo) / 4) + r->noutputs;
    id = mix(id, r->timestamp);
    const unsigned char *p = (void *)(r + 1);
    size_t bytes = (size_t)r->length * 4;
    for (uint32_t i = 0; valid && i < r->nmonitors; ++i) {
        xRRMonitorInfo m;
        if (bytes < sizeof(m)) { valid = 0; break; }
        memcpy(&m, p, sizeof(m));
        size_t used = sizeof(m) + (size_t)m.noutput * 4;
        // RandR uses root coordinates, not offsets from the primary. Negative
        // monitor extents outside the readable root cannot be captured fully.
        if (used > bytes || !m.width || !m.height || m.x < 0 || m.y < 0 ||
            m.x + m.width > f->w || m.y + m.height > f->h) {
            valid = 0;
            break;
        }
        f->monitors[f->nm++] = (Box){ m.x, m.y, m.width, m.height };
        for (size_t j = 0; j < used; ++j) id = mix(id, p[j]);
        p += used;
        bytes -= used;
    }
    free(r);
    f->topology = id;
    return valid && !bytes;
}

// The server stacks root children bottom first, including WM reparenting
// frames. These are visible-region hints, never isolated window pixels.
static void windows(xcb_connection_t *c, xcb_window_t root, Frame *f) {
    xcb_query_tree_reply_t *tree = xcb_query_tree_reply(c, xcb_query_tree(c, root), NULL);
    if (!tree) return;
    int count = xcb_query_tree_children_length(tree);
    xcb_window_t *ids = xcb_query_tree_children(tree);
    if (count > 512) { ids += count - 512; count = 512; }
    xcb_get_window_attributes_cookie_t attrs[512];
    xcb_get_geometry_cookie_t sizes[512];
    for (int i = 0; i < count; ++i) {
        attrs[i] = xcb_get_window_attributes(c, ids[i]);
        sizes[i] = xcb_get_geometry(c, ids[i]);
    }
    for (int i = count - 1; i >= 0; --i) {
        xcb_get_window_attributes_reply_t *a = xcb_get_window_attributes_reply(c, attrs[i], NULL);
        xcb_get_geometry_reply_t *g = xcb_get_geometry_reply(c, sizes[i], NULL);
        if (g && a && a->_class == XCB_WINDOW_CLASS_INPUT_OUTPUT &&
            a->map_state == XCB_MAP_STATE_VIEWABLE && g->root == root) {
            int x = g->x < 0 ? 0 : g->x;
            int y = g->y < 0 ? 0 : g->y;
            int r = g->x + g->width + 2 * g->border_width;
            int b = g->y + g->height + 2 * g->border_width;
            if (r > f->w) r = f->w;
            if (b > f->h) b = f->h;
            if (r > x && b > y) { f->ids[f->nw]=ids[i]; f->windows[f->nw++] = (Box){ x, y, r-x, b-y }; }
        }
        // Windows can vanish between QueryTree and either checked request.
        free(a);
        free(g);
    }
    free(tree);
}

static int format_ok(const xcb_setup_t *setup, xcb_screen_t *s) {
    if (s->root_depth != 24 || setup->image_byte_order != XCB_IMAGE_ORDER_LSB_FIRST) return 0;
    int bgrx = 0;
    for (xcb_format_iterator_t i = xcb_setup_pixmap_formats_iterator(setup);
         i.rem; xcb_format_next(&i)) {
        if (i.data->depth == 24 && i.data->bits_per_pixel == 32 &&
            i.data->scanline_pad == 32) bgrx = 1;
    }
    for (xcb_depth_iterator_t d = xcb_screen_allowed_depths_iterator(s); d.rem; xcb_depth_next(&d)) {
        if (d.data->depth != 24) continue;
        for (xcb_visualtype_iterator_t i = xcb_depth_visuals_iterator(d.data);
             i.rem; xcb_visualtype_next(&i)) {
            const xcb_visualtype_t *v = i.data;
            if (v->visual_id == s->root_visual) {
                return bgrx && v->_class == XCB_VISUAL_CLASS_TRUE_COLOR &&
                       v->red_mask == 0xff0000 && v->green_mask == 0x00ff00 && v->blue_mask == 0x0000ff;
            }
        }
    }
    return 0;
}

static int add_pointer(xcb_connection_t *c, Frame *f) {
    const xcb_query_extension_reply_t *ext = xcb_get_extension_data(c, &fixes);
    if (!ext || !ext->present) return 0;
    xXFixesQueryVersionReq ver = { .majorVersion = 1 };
    xXFixesQueryVersionReply *v = reply(c, &fixes, X_XFixesQueryVersion, &ver, sizeof(ver));
    if (!v) return 0;
    int supported = v->majorVersion >= 1;
    free(v);
    if (!supported) return 0;
    xXFixesGetCursorImageReq req = {0};
    xXFixesGetCursorImageReply *r = reply(c, &fixes, X_XFixesGetCursorImage, &req, sizeof(req));
    if (!r) return 0;
    int valid = r->width <= 1024 && r->height <= 1024 &&
                r->length == (uint32_t)r->width * r->height;
    const uint32_t *pixels = (void *)(r + 1);
    for (int j = 0; valid && j < r->height; ++j) {
        int y = r->y - r->yhot + j;
        if (y < 0 || y >= f->h) continue;
        for (int i = 0; i < r->width; ++i) {
            int x = r->x - r->xhot + i;
            if (x < 0 || x >= f->w) continue;
            uint32_t p = pixels[j * r->width + i]; // premultiplied ARGB
            unsigned char *dst = f->data + 4 * (y * f->w + x);
            for (int k = 0; k < 3; ++k) {
                unsigned ch = ((p >> (k*8)) & 255) + (dst[k] * (255 - (p >> 24)) + 127) / 255;
                dst[k] = (unsigned char)(ch > 255 ? 255 : ch);
            }
        }
    }
    free(r);
    return valid;
}

int x11_grab(Frame *out, int cursor) {
    if (!out) return -1;
    xcb_screen_t *s;
    xcb_connection_t *c = local_root(&s);
    if (!c) return -1;
    Frame before = {0}, after = {0};
    int result = -1;
    if (!format_ok(xcb_get_setup(c), s) || !topology(c, s, &before)) goto done;
    windows(c, s->root, &before);
    xcb_get_image_reply_t *img = xcb_get_image_reply(c,
        xcb_get_image(c, XCB_IMAGE_FORMAT_Z_PIXMAP, s->root, 0, 0,
                      before.w, before.h, UINT32_MAX), NULL);
    if (!img) goto done;
    size_t bytes = (size_t)before.w * before.h * 4;
    if (img->depth != 24 || img->visual != s->root_visual || img->length != bytes / 4) {
        free(img);
        goto done;
    }
    // Reuse XCB's malloc-owned reply as the BGRX buffer. Elide a second full
    // allocation. The spare X byte has no alpha semantics.
    before.bytes = bytes;
    before.data = memmove(img, xcb_get_image_data(img), bytes);
    if ((cursor && !add_pointer(c, &before)) || !topology(c, s, &after) ||
        before.w != after.w || before.h != after.h || before.topology != after.topology ||
        xcb_connection_has_error(c)) {
        free(before.data);
        goto done;
    }
    *out = before;
    result = 0;
done:
    xcb_disconnect(c);
    return result;
}
