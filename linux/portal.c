// One private local D-Bus connection per operation. The recorder serializes
// portal_stream/alive/close and owns the returned PipeWire descriptor.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "kz.h"
#include <gio/gio.h>
#include <gio/gunixfdlist.h>
#include <gdk-pixbuf/gdk-pixbuf.h>
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define PORTAL "org.freedesktop.portal."
#define DESKTOP PORTAL "Desktop"
#define ROOT "/org/freedesktop/portal/desktop"
#define CAST PORTAL "ScreenCast"
#define SHOT PORTAL "Screenshot"
#define KEYS PORTAL "GlobalShortcuts"
#define DBUS "org.freedesktop.DBus"
#define DBUS_ROOT "/org/freedesktop/DBus"

typedef struct {
    GMainContext *context;
    GDBusConnection *bus;
    char *owner, *session;
    guint owner_watch, session_watch;
    gboolean lost;
    guint64 serial;
    const char *interface;
    const char *preferred, *secondary;
    void (*notify)(int);
    guint key_watch;
    gulong closed;
} Portal;

static Portal stream;

static void lost_signal(GDBusConnection *connection, const char *sender,
                        const char *path, const char *interface, const char *signal,
                        GVariant *values, gpointer data) {
    (void)connection; (void)sender; (void)path; (void)interface;
    (void)signal; (void)values;
    Portal *p = data;
    p->lost = TRUE;
    if (p->notify) p->notify(-1);
}

static void close_handle(Portal *p, const char *path, const char *interface) {
    g_autoptr(GVariant) ack = g_dbus_connection_call_sync(
        p->bus, p->owner, path, interface, "Close", NULL, G_VARIANT_TYPE_UNIT,
        G_DBUS_CALL_FLAGS_NONE, 1000, NULL, NULL);
}

static void release(Portal *p) {
    if (p->bus) {
        if (p->session && !p->lost)
            close_handle(p, p->session, PORTAL "Session");
        if (p->owner_watch)
            g_dbus_connection_signal_unsubscribe(p->bus, p->owner_watch);
        if (p->session_watch)
            g_dbus_connection_signal_unsubscribe(p->bus, p->session_watch);
        // Closing the dedicated peer also revokes a request/session whose
        // reply never arrived. Don't close a GTK-owned shared connection.
        g_dbus_connection_close_sync(p->bus, NULL, NULL);
        g_object_unref(p->bus);
    }
    if (p->context) {
        if (p->context != g_main_context_default())
            while (g_main_context_iteration(p->context, FALSE)) {}
        g_main_context_unref(p->context);
    }
    g_free(p->owner);
    g_free(p->session);
    *p = (Portal){0};
}

static guint property(Portal *p, const char *interface, const char *name) {
    g_autoptr(GVariant) result = g_dbus_connection_call_sync(
        p->bus, p->owner ? p->owner : DESKTOP, ROOT,
        DBUS ".Properties", "Get", g_variant_new("(ss)", interface, name),
        G_VARIANT_TYPE("(v)"), G_DBUS_CALL_FLAGS_NONE, 3000, NULL, NULL);
    if (!result) return 0;
    g_autoptr(GVariant) value = NULL;
    g_variant_get(result, "(v)", &value);
    return g_variant_is_of_type(value, G_VARIANT_TYPE_UINT32)
               ? g_variant_get_uint32(value) : 0;
}

typedef struct {
    GDBusConnection *bus;
    gboolean done;
} Connect;

static void connected(GObject *source, GAsyncResult *result, gpointer data) {
    (void)source;
    Connect *attempt = data;
    attempt->bus = g_dbus_connection_new_for_address_finish(result, NULL);
    attempt->done = TRUE;
}

static gboolean cancel_connect(gpointer data) {
    g_cancellable_cancel(data);
    return G_SOURCE_REMOVE;
}

static gboolean connect_bus(Portal *p) {
    // Avoid autolaunch and remote D-Bus transports. Accept the normal
    // per-user bus even if a desktop launcher omitted its address.
    const char *address = g_getenv("DBUS_SESSION_BUS_ADDRESS");
    g_autofree char *fallback = NULL;
    if (!address) {
        const char *dir = g_getenv("XDG_RUNTIME_DIR");
        if (!dir || !g_path_is_absolute(dir)) return FALSE;
        g_autofree char *escaped = g_dbus_address_escape_value(dir);
        address = fallback = g_strconcat("unix:path=", escaped, "/bus", NULL);
    }
    if (!g_str_has_prefix(address, "unix:") || strchr(address, ';')) return FALSE;
    p->context = !g_strcmp0(p->interface, KEYS) ?
        g_main_context_ref(g_main_context_default()) : g_main_context_new();
    g_autoptr(GCancellable) stop = g_cancellable_new();
    g_autoptr(GSource) timeout = g_timeout_source_new_seconds(3);
    g_source_set_callback(timeout, cancel_connect, stop, NULL);
    g_source_attach(timeout, p->context);
    Connect attempt = {0};
    g_main_context_push_thread_default(p->context);
    g_dbus_connection_new_for_address(address,
        G_DBUS_CONNECTION_FLAGS_AUTHENTICATION_CLIENT |
        G_DBUS_CONNECTION_FLAGS_MESSAGE_BUS_CONNECTION, NULL, stop, connected, &attempt);
    while (!attempt.done) g_main_context_iteration(p->context, TRUE);
    g_main_context_pop_thread_default(p->context);
    g_source_destroy(timeout);
    p->bus = attempt.bus;
    return p->bus != NULL;
}

int portal_version(const char *interface) {
    Portal p = {0};
    g_autofree char *name = g_strconcat(PORTAL, interface, NULL);
    guint version = connect_bus(&p) ? property(&p, name, "version") : 0;
    release(&p);
    return version <= G_MAXINT ? (int)version : 0;
}

static gboolean begin(Portal *p, const char *interface) {
    // Get activates an installed but dormant portal. Pin its unique owner
    // before consenting and recheck capabilities against that exact owner.
    p->interface = interface;
    guint minimum = !strcmp(interface, KEYS) ? 1 : 2;
    if (!connect_bus(p) || p->lost || property(p, interface, "version") < minimum) return FALSE;
    g_main_context_push_thread_default(p->context);
    p->owner_watch = g_dbus_connection_signal_subscribe(p->bus, DBUS, DBUS,
        "NameOwnerChanged", DBUS_ROOT, DESKTOP, G_DBUS_SIGNAL_FLAGS_NONE,
        lost_signal, p, NULL);
    g_main_context_pop_thread_default(p->context);
    g_autoptr(GVariant) reply = g_dbus_connection_call_sync(
        p->bus, DBUS, DBUS_ROOT, DBUS, "GetNameOwner", g_variant_new("(s)", DESKTOP),
        G_VARIANT_TYPE("(s)"), G_DBUS_CALL_FLAGS_NONE, 2000, NULL, NULL);
    if (!reply) return FALSE;
    g_variant_get(reply, "(s)", &p->owner);
    return g_dbus_is_unique_name(p->owner) && property(p, interface, "version") >= minimum;
}

static char *handle(Portal *p, const char *kind, GVariantBuilder *options) {
    g_autofree char *token = g_uuid_string_random();
    g_strdelimit(token, "-", '_');
    g_variant_builder_add(options, "{sv}", !strcmp(kind, "session") ?
        "session_handle_token" : "handle_token", g_variant_new_string(token));
    g_autofree char *sender = g_strdup(g_dbus_connection_get_unique_name(p->bus) + 1);
    g_strdelimit(sender, ".", '_');
    return g_strdup_printf(ROOT "/%s/%s/%s", kind, sender, token);
}

static void response(GDBusConnection *connection, const char *sender,
                     const char *path, const char *interface, const char *signal,
                     GVariant *values, gpointer data) {
    (void)connection; (void)sender; (void)path; (void)interface; (void)signal;
    GVariant **result = data;
    if (!*result && g_variant_is_of_type(values, G_VARIANT_TYPE("(ua{sv})")))
        *result = g_variant_ref(values);
}

static gboolean expire(gpointer data) {
    ((Portal *)data)->lost = TRUE;
    return G_SOURCE_REMOVE;
}

#ifdef KZ_RECORDER
#define PRIMARY_ID "pause"
#define SECONDARY_ID "stop"
#define PRIMARY_LABEL T("Pause or resume recording", "Пауза или продолжение записи")
#define SECONDARY_LABEL T("Stop recording", "Остановить запись")
#else
#define PRIMARY_ID "capture"
#define SECONDARY_ID "quit"
#define PRIMARY_LABEL T("Capture", "Снимок")
#define SECONDARY_LABEL T("Quit Kirizen listener", "Остановить Kirizen")
#endif

static void add_key(GVariantBuilder *keys, const char *id, const char *label, const char *trigger) {
    GVariantBuilder attrs;
    g_variant_builder_init(&attrs, G_VARIANT_TYPE_VARDICT);
    g_variant_builder_add(&attrs, "{sv}", "description", g_variant_new_string(label));
    g_variant_builder_add(&attrs, "{sv}", "preferred_trigger", g_variant_new_string(trigger));
    g_variant_builder_add(keys, "(sa{sv})", id, &attrs);
}

// Screenshot and screencast grants run on a private context. Key grants
// dispatch the default context so controls stay available during consent.
static int request(Portal *p, const char *method, GVariantBuilder *options,
                   GVariant **results) {
    g_autofree char *path = handle(p, "request", options);
    gboolean screenshot = !strcmp(method, "Screenshot");
    GVariant *args;
    if (screenshot) args = g_variant_new("(sa{sv})", "", options);
    else if (!strcmp(method, "CreateSession")) args = g_variant_new("(a{sv})", options);
    else if (!strcmp(method, "SelectSources") || !strcmp(method, "ListShortcuts"))
        args = g_variant_new("(oa{sv})", p->session, options);
    else if (!strcmp(method, "BindShortcuts")) {
        GVariantBuilder keys;
        g_variant_builder_init(&keys, G_VARIANT_TYPE("a(sa{sv})"));
        add_key(&keys, PRIMARY_ID, PRIMARY_LABEL, p->preferred);
        add_key(&keys, SECONDARY_ID, SECONDARY_LABEL, p->secondary);
        args = g_variant_new("(oa(sa{sv})sa{sv})", p->session, &keys, "", options);
    }
    else args = g_variant_new("(osa{sv})", p->session, "", options);

    g_autoptr(GVariant) result = NULL;
    g_main_context_push_thread_default(p->context);
    guint sub = g_dbus_connection_signal_subscribe(p->bus, p->owner,
        PORTAL "Request", "Response", path, NULL, G_DBUS_SIGNAL_FLAGS_NONE,
        response, &result, NULL);
    g_main_context_pop_thread_default(p->context);
    g_autoptr(GVariant) reply = g_dbus_connection_call_sync(p->bus, p->owner,
        ROOT, p->interface, method, args, G_VARIANT_TYPE("(o)"),
        G_DBUS_CALL_FLAGS_NONE, 5000, NULL, NULL);
    const char *returned = NULL;
    if (reply) g_variant_get(reply, "(&o)", &returned);
    if (!g_strcmp0(returned, path)) {
        g_autoptr(GSource) timeout = g_timeout_source_new_seconds(120);
        g_source_set_callback(timeout, expire, p, NULL);
        g_source_attach(timeout, p->context);
        while (!result && !p->lost && !g_dbus_connection_is_closed(p->bus))
            g_main_context_iteration(p->context, TRUE);
        g_source_destroy(timeout);
    }
    g_dbus_connection_signal_unsubscribe(p->bus, sub);
    if (!result || p->lost || g_dbus_connection_is_closed(p->bus)) {
        close_handle(p, path, PORTAL "Request");
        return -1;
    }
    guint status = 2;
    g_variant_get(result, "(u@a{sv})", &status, results);
    return status == 0 ? 0 : status == 1 ? 1 : -1;
}

// Only decode bounded 8-bit RGB(A) PNG data from this already-open file.
// Check the very same header bytes passed to the loader before it allocates.
static int decode(int fd, Frame *out) {
    struct stat st;
    if (fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_uid != geteuid() ||
        st.st_size < 33 || st.st_size > 64 * 1024 * 1024) return -1;
    unsigned char buf[16384];
    if (read(fd, buf, 33) != 33 ||
        memcmp(buf, "\211PNG\r\n\032\n\000\000\000\rIHDR", 16) ||
        buf[24] != 8 || (buf[25] != 2 && buf[25] != 6)) return -1;
    guint32 w, h;
    memcpy(&w, buf + 16, 4);
    memcpy(&h, buf + 20, 4);
    w = GUINT32_FROM_BE(w);
    h = GUINT32_FROM_BE(h);
    if (!w || !h || w > 16384 || h > 16384 || w * h > 16 * 1024 * 1024) return -1;
    g_autoptr(GdkPixbufLoader) loader = gdk_pixbuf_loader_new_with_type("png", NULL);
    if (!loader) return -1;
    gboolean ok = gdk_pixbuf_loader_write(loader, buf, 33, NULL);
    for (off_t left = st.st_size - 33; ok && left > 0;) {
        ssize_t n = read(fd, buf, MIN((size_t)left, sizeof buf));
        if (n < 0 && errno == EINTR) continue;
        ok = n > 0 && gdk_pixbuf_loader_write(loader, buf, n, NULL);
        if (ok) left -= n;
    }
    if (!gdk_pixbuf_loader_close(loader, NULL) || !ok) return -1;
    GdkPixbuf *pix = gdk_pixbuf_loader_get_pixbuf(loader);
    if (!pix || gdk_pixbuf_get_width(pix) != (int)w ||
        gdk_pixbuf_get_height(pix) != (int)h) return -1;
    int channels = gdk_pixbuf_get_n_channels(pix);
    if (channels != 3 && channels != 4) return -1;
    unsigned char *data = malloc((size_t)w * h * 4);
    if (!data) return -1;
    for (guint y = 0; y < h; ++y) {
        const unsigned char *src = gdk_pixbuf_read_pixels(pix) +
                                   (size_t)y * gdk_pixbuf_get_rowstride(pix);
        unsigned char *dst = data + y * w * 4;
        for (guint x = 0; x < w; ++x, src += channels, dst += 4) {
            // Flatten onto black. Never expose RGB hidden under zero alpha.
            guint alpha = channels == 4 ? src[3] : 255;
            for (int c = 0; c < 3; ++c) dst[c] = (src[2-c] * alpha + 127) / 255;
            dst[3] = 255;
        }
    }
    *out = (Frame){.w = (int)w, .h = (int)h, .data = data, .bytes = (size_t)w*h*4};
    return 0;
}

int portal_grab(Frame *out) {
    Portal p = {0};
    int rc = -1;
    if (begin(&p, SHOT)) {
        GVariantBuilder options;
        g_variant_builder_init(&options, G_VARIANT_TYPE_VARDICT);
        g_variant_builder_add(&options, "{sv}", "interactive", g_variant_new_boolean(TRUE));
        g_autoptr(GVariant) results = NULL;
        rc = request(&p, "Screenshot", &options, &results);
        if (!rc) {
            const char *uri = NULL;
            rc = -1;
            if (g_variant_lookup(results, "uri", "&s", &uri) &&
                g_str_has_prefix(uri, "file:///") && uri[8] != '/' && strlen(uri) <= 16384) {
                g_autofree char *name = g_filename_from_uri(uri, NULL, NULL);
                if (name && name[0] == '/' && name[1] != '/') {
                    int fd = open(name, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK | O_NOCTTY);
                    if (fd >= 0) {
                        rc = decode(fd, out);
                        close(fd);
                    }
                }
            }
        }
        // No unlink: the screenshot file belongs to the portal or user.
    }
    release(&p);
    return rc;
}

static int create_session(Portal *p) {
    GVariantBuilder options;
    g_variant_builder_init(&options, G_VARIANT_TYPE_VARDICT);
    p->session = handle(p, "session", &options);
    g_main_context_push_thread_default(p->context);
    p->session_watch = g_dbus_connection_signal_subscribe(p->bus, p->owner,
        PORTAL "Session", "Closed", p->session, NULL, G_DBUS_SIGNAL_FLAGS_NONE,
        lost_signal, p, NULL);
    g_main_context_pop_thread_default(p->context);
    g_autoptr(GVariant) created = NULL;
    const char *session = NULL;
    if (request(p, "CreateSession", &options, &created) ||
        !g_variant_lookup(created, "session_handle", "&s", &session) ||
        strcmp(session, p->session)) return -1;
    return 0;
}

static int open_stream(Portal *p, guint cursor, uint32_t *node) {
    if (!(property(p, CAST, "AvailableSourceTypes") & 1) ||
        !(property(p, CAST, "AvailableCursorModes") & cursor) || create_session(p)) return -1;
    GVariantBuilder options;
    g_autoptr(GVariant) selected = NULL, started = NULL;

    g_variant_builder_init(&options, G_VARIANT_TYPE_VARDICT);
    g_variant_builder_add(&options, "{sv}", "types", g_variant_new_uint32(1));
    g_variant_builder_add(&options, "{sv}", "multiple", g_variant_new_boolean(FALSE));
    g_variant_builder_add(&options, "{sv}", "cursor_mode", g_variant_new_uint32(cursor));
    if (request(p, "SelectSources", &options, &selected)) return -1;
    g_variant_builder_init(&options, G_VARIANT_TYPE_VARDICT);
    if (request(p, "Start", &options, &started)) return -1;
    g_autoptr(GVariant) streams = g_variant_lookup_value(started, "streams",
                                                        G_VARIANT_TYPE("a(ua{sv})"));
    if (!streams || g_variant_n_children(streams) != 1) return -1;
    g_autoptr(GVariant) attrs = NULL;
    g_variant_get_child(streams, 0, "(u@a{sv})", node, &attrs);
    guint type = 0;
    if (*node == G_MAXUINT32 || (g_variant_lookup(attrs, "source_type", "u", &type) &&
                                 type != 1)) return -1;
    g_variant_lookup(attrs, "pipewire-serial", "t", &p->serial);
    g_autoptr(GUnixFDList) fds = NULL;
    g_autoptr(GVariant) reply = g_dbus_connection_call_with_unix_fd_list_sync(
        p->bus, p->owner, ROOT, CAST, "OpenPipeWireRemote",
        g_variant_new("(oa{sv})", p->session, NULL), G_VARIANT_TYPE("(h)"),
        G_DBUS_CALL_FLAGS_NONE, 5000, NULL, &fds, NULL, NULL);
    if (!reply || !fds || g_unix_fd_list_get_length(fds) != 1) return -1;
    gint index;
    g_variant_get(reply, "(h)", &index);
    return index == 0 ? g_unix_fd_list_get(fds, index, NULL) : -1;
}

void portal_close(void) {
    release(&stream);
}

int portal_alive(void) {
    if (!stream.bus) return 0;
    // Drain closure signals on active frame requests. Nothing wakes while idle.
    while (g_main_context_iteration(stream.context, FALSE)) {}
    return !stream.lost && !g_dbus_connection_is_closed(stream.bus);
}

uint64_t portal_serial(void) {
    return stream.serial;
}

int portal_stream(int cursor, uint32_t *node) {
    if (stream.bus || !node) return -1;
    if (begin(&stream, CAST)) {
        int fd = open_stream(&stream, cursor ? 2 : 1, node);
        if (fd >= 0 && portal_alive()) return fd;
        if (fd >= 0) close(fd);
    }
    portal_close();
    return -1;
}

// Match both the pinned desktop owner and session path. Preferred keys
// are hints; only the portal can authorize and assign actual triggers.
static Portal shortcuts;

#ifdef KZ_RECORDER
// Borrowed by GTK only until ShortcutsChanged or session teardown. The
// strings are presentation labels, never parsed as local accelerators.
static char *assigned[2];
const char *portal_key_label(int pause) {
    return assigned[pause != 0];
}
#else
void portal_hotkeys_cancel(void) {
    // Let normal cleanup issue Session.Close for a live established session.
    if (!shortcuts.notify) shortcuts.lost = TRUE;
}
#endif

static gboolean bindings(GVariant *keys) {
    if (!keys) return FALSE;
    unsigned granted = 0;
    GVariantIter iter;
    g_variant_iter_init(&iter, keys);
    const char *id;
    GVariant *attrs;
    while (g_variant_iter_next(&iter, "(&s@a{sv})", &id, &attrs)) {
        const char *label = NULL;
        int first = !strcmp(id, PRIMARY_ID);
        if (first || !strcmp(id, SECONDARY_ID)) {
#ifdef KZ_LISTENER
            // Preserve capture-only grants even when descriptions are absent.
            granted |= 1u << first;
#endif
            if (g_variant_lookup(attrs, "trigger_description", "&s", &label) &&
                *label && strlen(label) <= 256) {
#ifdef KZ_RECORDER
                granted |= 1u << first;
                g_free(assigned[first]);
                assigned[first] = g_strdup(label);
#else
                g_print("%s = %s\n", first ? PRIMARY_LABEL : SECONDARY_LABEL, label);
#endif
            }
        }
        g_variant_unref(attrs);
    }
#ifdef KZ_RECORDER
    // A portal can leave individual shortcuts unbound. Never signal that
    // both recording actions work if only one usable grant was returned.
    return granted == 3 && strcmp(assigned[0], assigned[1]);
#else
    return (granted & 2) != 0;
#endif
}

static void shortcut_event(GDBusConnection *bus, const char *sender, const char *path,
                           const char *interface, const char *name, GVariant *params,
                           gpointer data) {
    (void)bus; (void)sender; (void)path; (void)interface;
    Portal *p = data;
    if (!p->notify || p->lost) return;
    const char *session;
    if (!strcmp(name, "Activated") &&
        g_variant_is_of_type(params, G_VARIANT_TYPE("(osta{sv})"))) {
        const char *id;
        g_variant_get_child(params, 0, "&o", &session);
        if (strcmp(session, p->session)) return;
        g_variant_get_child(params, 1, "&s", &id);
        if (!strcmp(id, PRIMARY_ID)) p->notify(1);
        else if (!strcmp(id, SECONDARY_ID)) p->notify(0);
    } else if (!strcmp(name, "ShortcutsChanged") &&
               g_variant_is_of_type(params, G_VARIANT_TYPE("(oa(sa{sv}))"))) {
        g_variant_get_child(params, 0, "&o", &session);
        if (strcmp(session, p->session)) return;
        g_autoptr(GVariant) keys = g_variant_get_child_value(params, 1);
        if (!bindings(keys)) p->notify(-1);
    }
}

static void shortcuts_disconnected(GDBusConnection *bus, gboolean remote, GError *err,
                                   gpointer data) {
    (void)bus; (void)remote; (void)err;
    Portal *p = data;
    if (p->notify) p->notify(-1);
}

void portal_hotkeys_end(void) {
    Portal *p = &shortcuts;
    p->notify = NULL;
    if (p->key_watch) g_dbus_connection_signal_unsubscribe(p->bus, p->key_watch);
    if (p->closed) g_signal_handler_disconnect(p->bus, p->closed);
    release(p);
#ifdef KZ_RECORDER
    g_clear_pointer(&assigned[0], g_free);
    g_clear_pointer(&assigned[1], g_free);
#endif
}

#ifdef KZ_RECORDER
int portal_record_keys(const char *trigger, const char *secondary, void (*notify)(int)) {
#else
int portal_hotkeys(const char *trigger, void (*notify)(int)) {
    const char *secondary = "CTRL+SHIFT+F9";
#endif
    Portal *p = &shortcuts;
    g_autoptr(GVariant) listed = NULL, bound = NULL, keys = NULL;
    GVariantBuilder options;
    if (!begin(p, KEYS) || create_session(p)) goto failed;
    g_variant_builder_init(&options, G_VARIANT_TYPE_VARDICT);
    if (request(p, "ListShortcuts", &options, &listed)) goto failed;
    p->preferred = trigger;
    p->secondary = secondary;
    g_variant_builder_init(&options, G_VARIANT_TYPE_VARDICT);
    if (request(p, "BindShortcuts", &options, &bound)) goto failed;
    keys = g_variant_lookup_value(bound, "shortcuts", G_VARIANT_TYPE("a(sa{sv})"));
    if (!bindings(keys)) goto failed;
    p->notify = notify;
    p->key_watch = g_dbus_connection_signal_subscribe(p->bus, p->owner, KEYS, NULL, ROOT,
        NULL, G_DBUS_SIGNAL_FLAGS_NONE, shortcut_event, p, NULL);
    p->closed = g_signal_connect(p->bus, "closed", G_CALLBACK(shortcuts_disconnected), p);
    if (!g_dbus_connection_is_closed(p->bus) && !p->lost) return 0;
failed:
    portal_hotkeys_end();
    return -1;
}
