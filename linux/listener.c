// One listener per installation, profile and graphical session. Same-user
// requests can check the grant or quit. Workers own capture and editing.
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "kz.h"
#include <gtk/gtk.h>
#include <glib-unix.h>
#include <xcb/xcb.h>
#include <X11/keysym.h>
#include <dlfcn.h>
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static int stopped, failed;
#ifdef KZ_LISTENER
static GMainLoop *loop;
static int interactive_start;
static int granted;

static void report(const char *text) {
    // Keep GTK out of a tray-free listener. Only bring up UI on an actual
    // error following a Settings launch, including a refused global shortcut.
    if (interactive_start && !gdk_display_get_default() && gtk_init_check(NULL,NULL))
        style_init();
    if (gdk_display_get_default()) fail(text);
    else g_printerr("Kirizen: %s\n", text);
}

static gboolean stop(gpointer unused) {
    (void)unused;
    stopped = 1;
    portal_hotkeys_cancel();
    g_main_loop_quit(loop);
    return G_SOURCE_CONTINUE;
}

static void run(const char *action) {
    if (!stopped && launch(action))
        report(T("Could not start Kirizen.", "Не удалось запустить Kirizen."));
}

static void shortcut(int event) {
    if (event > 0) run("--capture");
    else {
        if (event < 0) failed = 1;
        stop(NULL);
    }
}

// The user may run different installations or graphical sessions. Scope
// control to this installation in this session. Keep private paths out of
// the abstract socket name. The digest is a routing hint, never a credential.
static socklen_t address(struct sockaddr_un *a) {
    g_autofree char *exe = g_file_read_link("/proc/self/exe", NULL);
    const char *image = g_getenv("APPIMAGE");
    const char *path = image && g_path_is_absolute(image) ? image : exe;
    if (!path) return 0;
    const char *parts[] = { path, g_get_user_config_dir(), g_getenv("XDG_SESSION_ID"),
        g_getenv("XDG_RUNTIME_DIR"), wayland() ? "wayland" : "x11",
        g_getenv(wayland() ? "WAYLAND_DISPLAY" : "DISPLAY") };
    g_autoptr(GChecksum) sum = g_checksum_new(G_CHECKSUM_SHA256);
    for (size_t i=0; i<G_N_ELEMENTS(parts); ++i) {
        const char *part = parts[i] ? parts[i] : "";
        g_checksum_update(sum,(const guchar *)part,strlen(part)+1);
    }
    a->sun_family = AF_UNIX;
    int n = g_snprintf(a->sun_path + 1, sizeof a->sun_path - 1,
                      "kirizen.listener.%u.%s", (unsigned)geteuid(),g_checksum_get_string(sum));
    if (n < 0 || (size_t)n >= sizeof a->sun_path - 1) return 0;
    return (socklen_t)(offsetof(struct sockaddr_un, sun_path) + 1 + n);
}

static int active_at(const struct sockaddr_un *a,socklen_t n,int *pin) {
    if (!n) return -1;
    int fd = socket(AF_UNIX, SOCK_DGRAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    if (fd < 0) return -1;
    // Let Linux assign a temporary abstract return address.
    // No files or permanent IPC resources survive closing the pin.
    if (pin) {
        struct sockaddr_un local = {.sun_family = AF_UNIX};
        if (bind(fd, (struct sockaddr *)&local, offsetof(struct sockaddr_un, sun_path))) {
            close(fd);
            return -1;
        }
    }
    int status = connect(fd,(const struct sockaddr *)a,n) == 0 ? 1 :
        errno == ECONNREFUSED || errno == ENOENT ? 0 : -1;
    if (status == 1 && pin) *pin = fd;
    else close(fd);
    return status;
}

// A bound endpoint can still be waiting for consent, running tray-only or
// serving an older shortcut. Ask the pinned peer once, with bounded latency.
// A digest identifies the saved request, never typed input or a credential.
static int listener_bound(ListenerSession session, const char *requested) {
    if (session.fd < 0 || send(session.fd, "?", 1, MSG_NOSIGNAL) != 1) return 0;
    struct pollfd p = {.fd = session.fd, .events = POLLIN};
    char reply[64];
    if (poll(&p, 1, 150) != 1 ||
        recv(session.fd, reply, sizeof reply, MSG_TRUNC) != (ssize_t)sizeof reply) return 0;
    g_autofree char *digest = g_compute_checksum_for_string(G_CHECKSUM_SHA256, requested, -1);
    return !memcmp(reply, digest, sizeof reply);
}

ListenerSession listener_pin(void) {
    struct sockaddr_un a = {0};
    socklen_t n = address(&a);
    ListenerSession session = {.fd = -1};
    session.active = active_at(&a,n,&session.fd);
    session.bound = listener_bound(session, prefs.hotkey);
    return session;
}

int listener_stop(ListenerSession session) {
    struct sockaddr_un a = {0};
    socklen_t n = address(&a);
    if (!n || session.active < 0) return -1;
    // A window opened without a listener may only start one at a free address.
    if (!session.active) return active_at(&a,n,NULL) == 0 ? 0 : -1;
    // send() addresses the connected peer even if another listener has since
    // bound the same abstract name. Never reconnect or retry by name.
    if (session.fd < 0 || send(session.fd,"Q",1,MSG_NOSIGNAL) != 1) return -1;
    // This address is released last, after closing the grants. Wait only
    // during an explicit stop so a replacement never races the old binding.
    gint64 end = g_get_monotonic_time() + 2 * G_USEC_PER_SEC;
    while (g_get_monotonic_time() < end) {
        int status = active_at(&a,n,NULL);
        if (status <= 0) return status;
        g_usleep(10000);
    }
    return -1;
}

int listener_quit(void) {
    // An explicit CLI request targets the session at invocation time.
    ListenerSession session = listener_pin();
    if (session.fd < 0) return -1;
    int result = listener_stop(session);
    close(session.fd);
    return result;
}

static gboolean command(int fd, GIOCondition condition, gpointer unused) {
    (void)unused;
    if (condition & (G_IO_ERR | G_IO_HUP)) return stop(NULL);
    char ch;
    struct sockaddr_un peer = {0};
    struct iovec vec = { &ch, 1 };
    union { struct cmsghdr align; char data[CMSG_SPACE(sizeof(struct ucred))]; } buf;
    struct msghdr msg = { .msg_name = &peer, .msg_namelen = sizeof peer,
                          .msg_iov = &vec, .msg_iovlen = 1,
                          .msg_control = buf.data, .msg_controllen = sizeof buf.data };
    ssize_t n = recvmsg(fd, &msg, MSG_CMSG_CLOEXEC);
    if (n < 0) return G_SOURCE_CONTINUE;
    int valid = n == 1 && !(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC));
    int same_user = 0;
    for (struct cmsghdr *h=CMSG_FIRSTHDR(&msg); h; h=CMSG_NXTHDR(&msg,h)) {
        if (h->cmsg_level == SOL_SOCKET && h->cmsg_type == SCM_CREDENTIALS &&
            h->cmsg_len == CMSG_LEN(sizeof(struct ucred))) {
            struct ucred owner;
            memcpy(&owner, CMSG_DATA(h), sizeof owner);
            same_user = owner.uid == geteuid();
        } else {
            // Even rejected datagrams can transfer descriptor ownership.
            valid = 0;
            if (h->cmsg_level == SOL_SOCKET && h->cmsg_type == SCM_RIGHTS)
                for (size_t offset=0; CMSG_LEN(offset+sizeof(int))<=h->cmsg_len; offset+=sizeof(int)) {
                    int attached;
                    memcpy(&attached,CMSG_DATA(h)+offset,sizeof attached);
                    close(attached);
                }
        }
    }
    if (valid && same_user && ch == 'Q') stop(NULL);
    if (valid && same_user && ch == '?' && peer.sun_family == AF_UNIX &&
        msg.msg_namelen == offsetof(struct sockaddr_un, sun_path) + 6 && !peer.sun_path[0]) {
        g_autofree char *digest = granted && !stopped ?
            g_compute_checksum_for_string(G_CHECKSUM_SHA256, prefs.hotkey, -1) : NULL;
        sendto(fd, digest ? digest : "-", digest ? 64 : 1, MSG_NOSIGNAL,
               (struct sockaddr *)&peer, msg.msg_namelen);
    }
    return G_SOURCE_CONTINUE;
}
#endif

typedef struct {
    unsigned mods;
    xcb_keysym_t key;
    char trigger[48];
} Binding;
enum { CTRL = XCB_MOD_MASK_CONTROL, ALT = XCB_MOD_MASK_1,
       SHIFT = XCB_MOD_MASK_SHIFT, LOGO = XCB_MOD_MASK_4 };

// Keep parsing independent of a GDK display. The Wayland preference uses
// XDG Shortcut spelling; the portal decides the actual assigned shortcut.
static int parse(const char *text, Binding *out) {
    static const struct { const char *tag, *trigger; unsigned mod; } tags[] = {
        {"<Control>", "CTRL+", CTRL}, {"<Ctrl>", "CTRL+", CTRL},
        {"<Primary>", "CTRL+", CTRL}, {"<Alt>", "ALT+", ALT},
        {"<Shift>", "SHIFT+", SHIFT}, {"<Super>", "LOGO+", LOGO}
    };
    *out = (Binding){0};
    int count = 0;
    while (*text == '<') {
        const char *start = text;
        for (size_t i = 0; i < G_N_ELEMENTS(tags); i++) {
            size_t n = strlen(tags[i].tag);
            if (g_ascii_strncasecmp(text, tags[i].tag, n)) continue;
            if (out->mods & tags[i].mod) return 0;
            out->mods |= tags[i].mod;
            g_strlcat(out->trigger, tags[i].trigger, sizeof out->trigger);
            text += n;
            count++;
            break;
        }
        if (start == text) return 0;
    }
    if (count < 2) return 0;
    if (g_ascii_isalnum(*text) && !text[1]) {
        char key[] = {g_ascii_tolower(*text), 0};
        out->key = (unsigned char)key[0];
        g_strlcat(out->trigger, key, sizeof out->trigger);
        return 1;
    }
    for (unsigned i = 1; i <= 12; i++) {
        char key[5];
        g_snprintf(key, sizeof key, "F%u", i);
        if (!g_ascii_strcasecmp(text, key)) {
            out->key = XK_F1 + i - 1;
            g_strlcat(out->trigger, key, sizeof out->trigger);
            return !(i == 9 && out->mods == (CTRL | SHIFT));
        }
    }
    return 0;
}

int hotkey_valid(const char *text) {
    Binding binding;
    return text && parse(text, &binding);
}

int hotkey_same(const char *a, const char *b) {
    Binding x, y;
    return a && b && parse(a, &x) && parse(b, &y) &&
           x.key == y.key && x.mods == y.mods;
}

typedef struct {
    xcb_connection_t *bus;
    xcb_window_t root;
    Binding primary, secondary;
    unsigned locks;
    unsigned char first, second;
    uint32_t released[256];
    unsigned char held[256];
} Keys;

#ifdef KZ_RECORDER
// One key grant for the active recording, owned by the UI thread. No
// listener IPC, subprocess launch or tray machinery in the recorder.
static Keys recording;
static guint watch;
static void (*control)(int);
static int portal_active;

void record_keys_end(void) {
    control = NULL;
    if (watch) g_source_remove(watch);
    watch = 0;
    if (recording.bus) xcb_disconnect(recording.bus);
    recording = (Keys){0};
    if (portal_active) portal_hotkeys_end();
    portal_active = 0;
    stopped = 1;
}

static void shortcut(int event) {
    void (*notify)(int) = control;
    if (event < 0) {
        failed = 1;
        if (notify) record_keys_end();
    }
    if (notify) notify(event);
}

const char *record_key_label(int pause) {
    if (!control) return NULL;
    if (portal_active) return portal_key_label(pause);
    return pause ? recording.primary.trigger : recording.secondary.trigger;
}
#endif

static int grab(Keys *keys) {
    xcb_connection_t *bus = keys->bus;
    const xcb_setup_t *setup = xcb_get_setup(bus);
    int count = setup->max_keycode - setup->min_keycode + 1;
    if (count <= 0 || count > 255) return 0;
    xcb_ungrab_key(bus, XCB_GRAB_ANY, keys->root, XCB_MOD_MASK_ANY);
    g_autofree xcb_get_keyboard_mapping_reply_t *map =
        xcb_get_keyboard_mapping_reply(bus,
            xcb_get_keyboard_mapping(bus, setup->min_keycode, count), NULL);
    g_autofree xcb_get_modifier_mapping_reply_t *mods =
        xcb_get_modifier_mapping_reply(bus, xcb_get_modifier_mapping(bus), NULL);
    if (!map || !mods || !map->keysyms_per_keycode ||
        xcb_get_keyboard_mapping_keysyms_length(map) < count * map->keysyms_per_keycode ||
        xcb_get_modifier_mapping_keycodes_length(mods) < 8 * mods->keycodes_per_modifier) return 0;
    xcb_keysym_t *symbols = xcb_get_keyboard_mapping_keysyms(map);
    xcb_keycode_t *codes = xcb_get_modifier_mapping_keycodes(mods);
    keys->first = keys->second = 0;
    keys->locks = XCB_MOD_MASK_LOCK;
    memset(keys->held, 0, sizeof keys->held);
    for (int i = 0; i < count; ++i) {
        unsigned code = i + setup->min_keycode;
        xcb_keysym_t symbol = symbols[i * map->keysyms_per_keycode];
        if (symbol == keys->primary.key && !keys->first) keys->first = code;
        if (symbol == keys->secondary.key && !keys->second) keys->second = code;
        if (symbol == XK_Num_Lock || symbol == XK_Scroll_Lock)
            for (int j = 0; j < 8 * mods->keycodes_per_modifier; ++j)
                if (codes[j] == code) keys->locks |= 1u << (j / mods->keycodes_per_modifier);
    }
    if (!keys->first || !keys->second || (keys->locks & (CTRL | ALT | SHIFT | LOGO))) return 0;
    // Checked passive grabs report conflicts synchronously. A failed
    // registration closes this connection and releases even partial grabs.
    for (unsigned mask = keys->locks; ; mask = (mask - 1) & keys->locks) {
        for (int i = 0; i < 2; i++) {
            unsigned modifiers = i ? keys->secondary.mods : keys->primary.mods;
            unsigned code = i ? keys->second : keys->first;
            xcb_void_cookie_t cookie = xcb_grab_key_checked(bus, 0, keys->root,
                modifiers | mask, code, XCB_GRAB_MODE_ASYNC, XCB_GRAB_MODE_ASYNC);
            g_autofree xcb_generic_error_t *error = xcb_request_check(bus, cookie);
            if (error || xcb_connection_has_error(bus)) return 0;
        }
        if (!mask) break;
    }
    return 1;
}

static gboolean input(int fd, GIOCondition condition, gpointer data) {
    (void)fd;
    Keys *k = data;
    if (condition & (G_IO_ERR | G_IO_HUP)) shortcut(-1);
    while (!stopped && !failed) {
        g_autofree xcb_generic_event_t *event = xcb_poll_for_event(k->bus);
        if (!event) break;
        if (event->response_type == XCB_MAPPING_NOTIFY) {
            xcb_mapping_notify_event_t *change = (void *)event;
            if (change->request != XCB_MAPPING_POINTER && !grab(k)) shortcut(-1);
        } else if (event->response_type == XCB_KEY_PRESS ||
                   event->response_type == XCB_KEY_RELEASE) {
            xcb_key_press_event_t *e = (void *)event;
            unsigned code = e->detail, mods = (e->state & 0xffu) & ~k->locks;
            if (event->response_type == XCB_KEY_RELEASE) {
                k->held[code] = 0;
                k->released[code] = e->time;
            } else if (!k->held[code] && e->time != k->released[code]) {
                k->held[code] = 1;
                if (code == k->second && mods == k->secondary.mods) shortcut(0);
                else if (code == k->first && mods == k->primary.mods) shortcut(1);
            }
        }
    }
    if (!stopped && !failed && xcb_connection_has_error(k->bus)) shortcut(-1);
    return G_SOURCE_CONTINUE;
}

static guint register_x11(Keys *keys) {
    if (!x11_available()) return 0;
    const char *display = strchr(g_getenv("DISPLAY"), ':');
    if (!display) return 0;
    g_autofree char *local = g_strconcat("unix/", display, NULL);
    int screen;
    keys->bus = xcb_connect(local, &screen);
    if (!keys->bus || xcb_connection_has_error(keys->bus)) return 0;
    xcb_screen_iterator_t root = xcb_setup_roots_iterator(xcb_get_setup(keys->bus));
    while (root.rem && screen-- > 0) xcb_screen_next(&root);
    if (!root.rem) return 0;
    keys->root = root.data->root;
    if (!grab(keys)) return 0;
    int fd = xcb_get_file_descriptor(keys->bus);
    input(fd, 0, keys); // Events already read in the checked request loop.
    if (stopped || failed) return 0;
    return g_unix_fd_add(fd, G_IO_IN | G_IO_ERR | G_IO_HUP, input, keys);
}

#ifdef KZ_RECORDER
int record_keys(const char *pause_key, const char *stop_key, void (*notify)(int)) {
    if (!notify || control || portal_active || recording.bus ||
        !pause_key || !stop_key || !parse(pause_key, &recording.primary) ||
        !parse(stop_key, &recording.secondary) || hotkey_same(pause_key, stop_key) ||
        hotkey_same(pause_key, prefs.hotkey) || hotkey_same(stop_key, prefs.hotkey))
        return -1;
    stopped = failed = 0;
    portal_active = wayland();
    if (portal_active) {
        if (portal_record_keys(recording.primary.trigger, recording.secondary.trigger, shortcut))
            goto denied;
    } else {
        watch = register_x11(&recording);
        if (!watch) goto denied;
    }
    control = notify;
    return 0;
denied:
    record_keys_end();
    return -1;
}
#else
static void menu_action(GtkMenuItem *item, gpointer data) {
    (void)item;
    if (data) run(data);
    else stop(NULL);
}

// Ayatana publishes a StatusNotifierItem. Its registered GTypes can outlive
// the menu, so leave a successfully used library mapped until process exit.
static GObject *tray_open(void) {
    if (!gdk_display_get_default()) return NULL;
    const char *address = g_getenv("DBUS_SESSION_BUS_ADDRESS");
    if (!address || !g_str_has_prefix(address, "unix:") || strchr(address, ';')) return NULL;
    g_autoptr(GDBusConnection) bus = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, NULL);
    if (!bus) return NULL;
    g_autoptr(GVariant) result = g_dbus_connection_call_sync(bus, "org.freedesktop.DBus",
        "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner",
        g_variant_new("(s)", "org.kde.StatusNotifierWatcher"), G_VARIANT_TYPE("(b)"),
        G_DBUS_CALL_FLAGS_NONE, 1500, NULL, NULL);
    gboolean found = FALSE;
    if (result) g_variant_get(result, "(b)", &found);
    if (!found) return NULL;
    void *lib = dlopen("libayatana-appindicator3.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!lib) return NULL;
    GObject *(*create)(const char *,const char *,int) = dlsym(lib, "app_indicator_new");
    void (*menu)(GObject *,GtkMenu *) = dlsym(lib, "app_indicator_set_menu");
    void (*status)(GObject *,int) = dlsym(lib, "app_indicator_set_status");
    if (!create || !menu || !status) return NULL;
    GObject *icon = create("kirizen", "camera-photo", 0); // Application status category.
    if (!icon) return NULL;
    GtkWidget *popup = gtk_menu_new();
    const char *labels[] = { T("Capture", "Снимок"), T("Settings", "Настройки"),
        T("History", "История"),
#ifndef KZ_STILLS_ONLY
        T("Record", "Запись"),
#endif
        T("Exit", "Выход") };
    const char *actions[] = {"--capture", "--settings", "--history",
#ifndef KZ_STILLS_ONLY
        "--record",
#endif
        NULL};
    for (size_t i = 0; i < G_N_ELEMENTS(labels); ++i) {
        GtkWidget *item = gtk_menu_item_new_with_label(labels[i]);
        g_signal_connect(item, "activate", G_CALLBACK(menu_action), (gpointer)actions[i]);
        gtk_menu_shell_append(GTK_MENU_SHELL(popup), item);
    }
    gtk_widget_show_all(popup);
    menu(icon, GTK_MENU(popup));
    status(icon, 1); // Active.
    return icon;
}

int listener(int interactive) {
    interactive_start = interactive;
    Keys keys = {.secondary = {.mods = CTRL | SHIFT, .key = XK_F9}};
    if (!parse(prefs.hotkey, &keys.primary)) {
        report(T("Invalid capture shortcut.", "Недопустимое сочетание клавиш."));
        return 1;
    }
    struct sockaddr_un a = {0};
    socklen_t len = address(&a);
    int fd = socket(AF_UNIX, SOCK_DGRAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0), one = 1;
    if (!len || fd < 0 || setsockopt(fd, SOL_SOCKET, SO_PASSCRED, &one, sizeof one) ||
        bind(fd, (struct sockaddr *)&a, len)) {
        if (fd >= 0) close(fd);
        report(T("Listener already running or unavailable.", "Служба уже запущена или недоступна."));
        return 1;
    }
    loop = g_main_loop_new(NULL, FALSE);
    guint ipc = g_unix_fd_add(fd, G_IO_IN | G_IO_HUP | G_IO_ERR, command, NULL);
    guint term = g_unix_signal_add(SIGTERM, stop, NULL);
    guint intr = g_unix_signal_add(SIGINT, stop, NULL);
    int portal = wayland();
    guint xid = portal ? 0 : register_x11(&keys);
    int ok = portal ? !portal_hotkeys(keys.primary.trigger, shortcut) : xid != 0;
    granted = ok && !stopped;
    GObject *icon = NULL;
    if (!stopped && prefs.tray) icon = tray_open();
    if (!stopped && !ok && !icon) {
        failed = 1;
    } else if (!stopped) {
        if (prefs.tray && !icon)
            g_printerr("%s\n", T("Tray unavailable. Shortcuts remain active.",
                                 "Значок недоступен. Сочетания клавиш работают."));
        if (!ok) {
            if (keys.bus) {
                xcb_disconnect(keys.bus);
                keys.bus = NULL;
            }
            report(T("Global shortcuts unavailable. Use the tray menu.",
                     "Глобальные сочетания клавиш недоступны. Используйте меню в трее."));
        }
        if (!stopped) g_main_loop_run(loop);
        if (failed)
            report(T("Shortcut session ended. Restart the listener.",
                     "Сеанс сочетаний клавиш завершён. Перезапустите службу."));
    }
    if (icon) g_object_unref(icon);
    if (portal) portal_hotkeys_end();
    if (xid) g_source_remove(xid);
    if (keys.bus) xcb_disconnect(keys.bus);
    g_source_remove(term);
    g_source_remove(intr);
    g_source_remove(ipc);
    g_main_loop_unref(loop);
    close(fd);
    // Do not leave an apparent listener or a partial grab alive while a
    // failed-registration dialog waits for the user to dismiss it.
    if (!stopped && !ok && !icon)
        report(portal ?
            T("Shortcut not active. Access was denied or unavailable. Use direct capture.",
              "Сочетание не действует. Доступ запрещён или недоступен. Запустите снимок напрямую.") :
            T("Shortcut not active. X11 conflict or unsupported display. Choose another binding.",
              "Сочетание не действует. Конфликт клавиш X11 или неподдерживаемый экран. Выберите другое сочетание."));
    return failed;
}
#endif
