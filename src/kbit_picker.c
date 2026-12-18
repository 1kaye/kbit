#include "kbit.h"

#include <ctype.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define KBIT_PICKER_MAX_BYTES (1024u * 1024u)

static int hex_val(unsigned char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

bool kbit_picker_decode_uri(const char *uri, char *out, size_t cap) {
    if (!uri || !out || cap < 2) return false;

    while (*uri && isspace((unsigned char)*uri)) uri++;
    size_t len = strlen(uri);
    while (len > 0 && isspace((unsigned char)uri[len - 1])) len--;
    if (len == 0) return false;
    if (len == 1 && uri[0] == '-') return false;

    const char *p = uri;
    const char *end = uri + len;
    bool is_uri = false;

    if (len >= 7 && strncmp(p, "file://", 7) == 0) {
        is_uri = true;
        p += 7;
        if ((size_t)(end - p) >= 10 && strncmp(p, "localhost/", 10) == 0) {
            p += 9;
        }
        if (p >= end || *p != '/') return false;
    }

    size_t o = 0;
    while (p < end && o + 1 < cap) {
        if (is_uri && *p == '%' && p + 2 < end &&
            isxdigit((unsigned char)p[1]) && isxdigit((unsigned char)p[2])) {
            int hi = hex_val((unsigned char)p[1]);
            int lo = hex_val((unsigned char)p[2]);
            int ch = (hi << 4) | lo;
            if (ch == 0) return false;
            out[o++] = (char)ch;
            p += 3;
        } else {
            out[o++] = *p++;
        }
    }
    if (p < end) return false;
    out[o] = '\0';

    while (o > 1 && out[o - 1] == '/') out[--o] = '\0';
    return o > 0;
}

/* ---- Child-only dlopen(libsystemd/libelogind/libbasu) XDG Portal OpenFile ---- */

typedef struct sd_bus sd_bus;
typedef struct sd_bus_message sd_bus_message;
typedef struct sd_bus_slot sd_bus_slot;
typedef struct {
    const char *name;
    const char *message;
    int _need_free;
} sd_bus_error_compat;
typedef int (*sd_bus_message_handler_t)(sd_bus_message *m, void *userdata,
                                        sd_bus_error_compat *ret_error);

typedef struct {
    int (*open_user)(sd_bus **ret);
    sd_bus *(*unref)(sd_bus *bus);
    int (*get_unique_name)(sd_bus *bus, const char **unique);
    int (*match_signal)(sd_bus *bus, sd_bus_slot **ret, const char *sender,
                        const char *path, const char *interface,
                        const char *member, sd_bus_message_handler_t cb,
                        void *userdata);
    sd_bus_slot *(*slot_unref)(sd_bus_slot *slot);
    int (*msg_new_method_call)(sd_bus *bus, sd_bus_message **m,
                               const char *dest, const char *path,
                               const char *iface, const char *member);
    int (*msg_append)(sd_bus_message *m, const char *types, ...);
    int (*msg_open_container)(sd_bus_message *m, char type, const char *contents);
    int (*msg_close_container)(sd_bus_message *m);
    int (*msg_append_array)(sd_bus_message *m, char type, const void *ptr, size_t size);
    int (*call)(sd_bus *bus, sd_bus_message *m, uint64_t usec,
                sd_bus_error_compat *error, sd_bus_message **reply);
    sd_bus_message *(*msg_unref)(sd_bus_message *m);
    int (*msg_read)(sd_bus_message *m, const char *types, ...);
    int (*msg_enter_container)(sd_bus_message *m, char type, const char *contents);
    int (*msg_exit_container)(sd_bus_message *m);
    int (*msg_skip)(sd_bus_message *m, const char *types);
    int (*get_fd)(sd_bus *bus);
    int (*process)(sd_bus *bus, sd_bus_message **r);
    int (*get_timeout)(sd_bus *bus, uint64_t *timeout_usec);
} sdbus_api_t;

typedef struct {
    sdbus_api_t *api;
    int          pipe_w;
    bool         multi;
    bool         done;
} portal_ctx_t;

static bool load_sdbus(sdbus_api_t *api, void **out_handle) {
    static const char *const libs[] = {
        "libsystemd.so.0", "libelogind.so.0", "libbasu.so.0"
    };
    void *h = NULL;
    for (size_t i = 0; i < sizeof(libs) / sizeof(libs[0]); i++) {
        h = dlopen(libs[i], RTLD_LAZY | RTLD_LOCAL);
        if (h) break;
    }
    if (!h) return false;

#define LOAD_SYM(field, sym) \
    do { \
        *(void **)(&api->field) = dlsym(h, sym); \
        if (!api->field) { dlclose(h); return false; } \
    } while (0)

    LOAD_SYM(open_user,           "sd_bus_open_user");
    LOAD_SYM(unref,               "sd_bus_unref");
    LOAD_SYM(get_unique_name,     "sd_bus_get_unique_name");
    LOAD_SYM(match_signal,        "sd_bus_match_signal");
    LOAD_SYM(slot_unref,          "sd_bus_slot_unref");
    LOAD_SYM(msg_new_method_call, "sd_bus_message_new_method_call");
    LOAD_SYM(msg_append,          "sd_bus_message_append");
    LOAD_SYM(msg_open_container,  "sd_bus_message_open_container");
    LOAD_SYM(msg_close_container, "sd_bus_message_close_container");
    LOAD_SYM(msg_append_array,    "sd_bus_message_append_array");
    LOAD_SYM(call,                "sd_bus_call");
    LOAD_SYM(msg_unref,           "sd_bus_message_unref");
    LOAD_SYM(msg_read,            "sd_bus_message_read");
    LOAD_SYM(msg_enter_container, "sd_bus_message_enter_container");
    LOAD_SYM(msg_exit_container,  "sd_bus_message_exit_container");
    LOAD_SYM(msg_skip,            "sd_bus_message_skip");
    LOAD_SYM(get_fd,              "sd_bus_get_fd");
    LOAD_SYM(process,             "sd_bus_process");
    LOAD_SYM(get_timeout,         "sd_bus_get_timeout");
#undef LOAD_SYM

    *out_handle = h;
    return true;
}

static int on_portal_response(sd_bus_message *m, void *userdata,
                              sd_bus_error_compat *ret_error) {
    (void)ret_error;
    portal_ctx_t *ctx = (portal_ctx_t *)userdata;
    sdbus_api_t *api = ctx->api;

    uint32_t response = 2;
    if (api->msg_read(m, "u", &response) < 0) {
        ctx->done = true;
        return 0;
    }
    if (response == 0 && api->msg_enter_container(m, 'a', "{sv}") >= 0) {
        while (api->msg_enter_container(m, 'e', "sv") > 0) {
            const char *key = NULL;
            if (api->msg_read(m, "s", &key) >= 0 && key && strcmp(key, "uris") == 0) {
                if (api->msg_enter_container(m, 'v', "as") >= 0) {
                    if (api->msg_enter_container(m, 'a', "s") >= 0) {
                        const char *uri = NULL;
                        while (api->msg_read(m, "s", &uri) > 0) {
                            if (uri && *uri) {
                                ssize_t u1 = write(ctx->pipe_w, uri, strlen(uri));
                                ssize_t u2 = write(ctx->pipe_w, "\n", 1);
                                (void)u1;
                                (void)u2;
                                if (!ctx->multi) break;
                            }
                        }
                        api->msg_exit_container(m);
                    }
                    api->msg_exit_container(m);
                }
            } else {
                api->msg_skip(m, "v");
            }
            api->msg_exit_container(m);
        }
        api->msg_exit_container(m);
    }

    ctx->done = true;
    return 0;
}

static int append_opt_bool(sdbus_api_t *api, sd_bus_message *m, const char *k, int val) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r >= 0) r = api->msg_append(m, "s", k);
    if (r >= 0) r = api->msg_open_container(m, 'v', "b");
    if (r >= 0) r = api->msg_append(m, "b", val);
    if (r >= 0) r = api->msg_close_container(m);
    if (r >= 0) r = api->msg_close_container(m);
    return r;
}

static int append_image_filters(sdbus_api_t *api, sd_bus_message *m) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r >= 0) r = api->msg_append(m, "s", "filters");
    if (r >= 0) r = api->msg_open_container(m, 'v', "a(sa(us))");
    if (r >= 0) r = api->msg_open_container(m, 'a', "(sa(us))");

    /* Filter 1: Images */
    if (r >= 0) r = api->msg_open_container(m, 'r', "sa(us)");
    if (r >= 0) r = api->msg_append(m, "s", "Images");
    if (r >= 0) r = api->msg_open_container(m, 'a', "(us)");
    if (r >= 0) r = api->msg_append(m, "(us)", (uint32_t)1u, "image/*");
    if (r >= 0) r = api->msg_append(m, "(us)", (uint32_t)0u, "*.qoi");
    if (r >= 0) r = api->msg_append(m, "(us)", (uint32_t)0u, "*.ff");
    if (r >= 0) r = api->msg_close_container(m);
    if (r >= 0) r = api->msg_close_container(m);

    /* Filter 2: All Files */
    if (r >= 0) r = api->msg_open_container(m, 'r', "sa(us)");
    if (r >= 0) r = api->msg_append(m, "s", "All Files");
    if (r >= 0) r = api->msg_open_container(m, 'a', "(us)");
    if (r >= 0) r = api->msg_append(m, "(us)", (uint32_t)0u, "*");
    if (r >= 0) r = api->msg_close_container(m);
    if (r >= 0) r = api->msg_close_container(m);

    if (r >= 0) r = api->msg_close_container(m);
    if (r >= 0) r = api->msg_close_container(m);
    if (r >= 0) r = api->msg_close_container(m);
    return r;
}

static bool run_portal_picker(int pipe_w, const kbit_picker_opts_t *opts) {
    sdbus_api_t api;
    void *dlh = NULL;
    if (!load_sdbus(&api, &dlh)) return false;

    sd_bus *bus = NULL;
    if (api.open_user(&bus) < 0 || !bus) {
        dlclose(dlh);
        return false;
    }

    const char *uniq = NULL;
    if (api.get_unique_name(bus, &uniq) < 0 || !uniq) {
        api.unref(bus);
        dlclose(dlh);
        return false;
    }

    char clean_uniq[128];
    size_t uo = 0;
    for (const char *p = (*uniq == ':' ? uniq + 1 : uniq);
         *p && uo + 1 < sizeof(clean_uniq); p++) {
        clean_uniq[uo++] = (*p == '.') ? '_' : *p;
    }
    clean_uniq[uo] = '\0';

    char token[64];
    snprintf(token, sizeof(token), "kbit_%ld", (long)getpid());

    char req_path[256];
    snprintf(req_path, sizeof(req_path),
             "/org/freedesktop/portal/desktop/request/%s/%s",
             clean_uniq, token);

    portal_ctx_t ctx = {
        .api = &api, .pipe_w = pipe_w,
        .multi = opts->multiple && !opts->directory, .done = false
    };
    sd_bus_slot *slot = NULL;
    if (api.match_signal(bus, &slot,
                         "org.freedesktop.portal.Desktop",
                         req_path,
                         "org.freedesktop.portal.Request",
                         "Response",
                         on_portal_response, &ctx) < 0) {
        api.unref(bus);
        dlclose(dlh);
        return false;
    }

    const char *title = (opts->title && *opts->title)
                            ? opts->title
                            : (opts->directory ? "Select Folder" : "Open File");
    const char *parent = (opts->parent_win && *opts->parent_win) ? opts->parent_win : "";

    sd_bus_message *msg = NULL;
    int r = api.msg_new_method_call(bus, &msg,
                                    "org.freedesktop.portal.Desktop",
                                    "/org/freedesktop/portal/desktop",
                                    "org.freedesktop.portal.FileChooser",
                                    "OpenFile");
    if (r >= 0) r = api.msg_append(msg, "ss", parent, title);
    if (r >= 0) r = api.msg_open_container(msg, 'a', "{sv}");

    /* handle_token */
    if (r >= 0) {
        r = api.msg_open_container(msg, 'e', "sv");
        if (r >= 0) r = api.msg_append(msg, "s", "handle_token");
        if (r >= 0) r = api.msg_open_container(msg, 'v', "s");
        if (r >= 0) r = api.msg_append(msg, "s", token);
        if (r >= 0) r = api.msg_close_container(msg);
        if (r >= 0) r = api.msg_close_container(msg);
    }

    if (r >= 0 && opts->directory) r = append_opt_bool(&api, msg, "directory", 1);
    if (r >= 0) r = append_opt_bool(&api, msg, "multiple", (opts->multiple && !opts->directory) ? 1 : 0);
    if (r >= 0) r = append_opt_bool(&api, msg, "modal", opts->modal ? 1 : 0);

    char resolved[4096];
    if (r >= 0 && opts->initial_dir && *opts->initial_dir &&
        realpath(opts->initial_dir, resolved)) {
        r = api.msg_open_container(msg, 'e', "sv");
        if (r >= 0) r = api.msg_append(msg, "s", "current_folder");
        if (r >= 0) r = api.msg_open_container(msg, 'v', "ay");
        if (r >= 0) r = api.msg_append_array(msg, 'y', resolved, strlen(resolved) + 1);
        if (r >= 0) r = api.msg_close_container(msg);
        if (r >= 0) r = api.msg_close_container(msg);
    }

    if (r >= 0 && opts->image_filter && !opts->directory) {
        r = append_image_filters(&api, msg);
    }

    if (r >= 0) r = api.msg_close_container(msg);

    sd_bus_message *reply = NULL;
    if (r >= 0) {
        r = api.call(bus, msg, 15000000ULL, NULL, &reply);
    }
    if (msg) api.msg_unref(msg);
    if (r < 0) {
        if (reply) api.msg_unref(reply);
        if (slot) api.slot_unref(slot);
        api.unref(bus);
        dlclose(dlh);
        return false;
    }

    char actual_req_path[256];
    snprintf(actual_req_path, sizeof(actual_req_path), "%s", req_path);
    if (reply) {
        const char *returned = NULL;
        if (api.msg_read(reply, "o", &returned) >= 0 && returned && *returned) {
            snprintf(actual_req_path, sizeof(actual_req_path), "%s", returned);
        }
        api.msg_unref(reply);
    }

    int bus_fd = api.get_fd(bus);
    while (!ctx.done && bus_fd >= 0) {
        int pr = api.process(bus, NULL);
        if (pr < 0) break;
        if (pr > 0) continue;

        struct pollfd pfds[2];
        pfds[0].fd = bus_fd;
        pfds[0].events = POLLIN;
        pfds[0].revents = 0;
        pfds[1].fd = pipe_w;
        pfds[1].events = 0;
        pfds[1].revents = 0;

        int ret = poll(pfds, 2, -1);
        if (ret < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (pfds[1].revents & (POLLERR | POLLHUP | POLLNVAL)) {
            /* Parent exited or cancelled: ask portal to close request */
            sd_bus_message *cm = NULL;
            if (api.msg_new_method_call(bus, &cm,
                                        "org.freedesktop.portal.Desktop",
                                        actual_req_path,
                                        "org.freedesktop.portal.Request",
                                        "Close") >= 0) {
                (void)api.call(bus, cm, 1000000ULL, NULL, NULL);
                api.msg_unref(cm);
            }
            break;
        }
    }

    if (slot) api.slot_unref(slot);
    api.unref(bus);
    dlclose(dlh);
    return true;
}

static void run_fallback_picker(int pipe_w, const kbit_picker_opts_t *opts) {
    (void)dup2(pipe_w, STDOUT_FILENO);
    if (pipe_w > 2) close(pipe_w);
    int devnull = open("/dev/null", O_RDWR);
    if (devnull >= 0) {
        (void)dup2(devnull, STDIN_FILENO);
        (void)dup2(devnull, STDERR_FILENO);
        if (devnull > 2) close(devnull);
    }

    const char *title = (opts->title && *opts->title)
                            ? opts->title
                            : (opts->directory ? "Select Folder" : "Open File");
    char init_slash[4096] = "";
    if (opts->initial_dir && *opts->initial_dir) {
        snprintf(init_slash, sizeof(init_slash), "%s/", opts->initial_dir);
    }

    if (opts->directory) {
        char *zargv[] = {
            "zenity", "--file-selection", "--directory",
            "--title", (char *)title,
            init_slash[0] ? "--filename" : NULL,
            init_slash[0] ? init_slash : NULL,
            NULL
        };
        execvp("zenity", zargv);

        char *kargv[] = {
            "kdialog", "--getexistingdirectory",
            (char *)(opts->initial_dir && *opts->initial_dir ? opts->initial_dir : "."),
            "--title", (char *)title,
            NULL
        };
        execvp("kdialog", kargv);

        char *yargv[] = {
            "yad", "--file", "--directory",
            "--title", (char *)title,
            NULL
        };
        execvp("yad", yargv);
    } else {
        char *zargv[12];
        int i = 0;
        zargv[i++] = "zenity";
        zargv[i++] = "--file-selection";
        if (opts->multiple) {
            zargv[i++] = "--multiple";
            zargv[i++] = "--separator=\n";
        }
        zargv[i++] = "--title";
        zargv[i++] = (char *)title;
        if (init_slash[0]) {
            zargv[i++] = "--filename";
            zargv[i++] = init_slash;
        }
        zargv[i] = NULL;
        execvp("zenity", zargv);

        char *kargv[] = {
            "kdialog",
            opts->multiple ? "--getopenfilename" : "--getopenfilename",
            (char *)(opts->initial_dir && *opts->initial_dir ? opts->initial_dir : "."),
            NULL
        };
        execvp("kdialog", kargv);
    }
    _exit(127);
}

void kbit_picker_init(kbit_picker_t *pk) {
    if (!pk) return;
    memset(pk, 0, sizeof(*pk));
    pk->pipe_fd = -1;
    pk->pid = -1;
}

bool kbit_picker_open(kbit_picker_t *pk, const kbit_picker_opts_t *opts) {
    if (!pk || !opts) return false;
    kbit_picker_cancel(pk);

    int pfd[2];
    if (pipe2(pfd, O_CLOEXEC | O_NONBLOCK) != 0) return false;

    pid_t pid = fork();
    if (pid < 0) {
        close(pfd[0]);
        close(pfd[1]);
        return false;
    }

    if (pid == 0) {
        prctl(PR_SET_PDEATHSIG, SIGTERM);
        signal(SIGCHLD, SIG_DFL);
        signal(SIGPIPE, SIG_DFL);
        signal(SIGINT, SIG_DFL);
        signal(SIGTERM, SIG_DFL);
        close(pfd[0]);

        int fl = fcntl(pfd[1], F_GETFL, 0);
        if (fl >= 0) (void)fcntl(pfd[1], F_SETFL, fl & ~O_NONBLOCK);

        if (!run_portal_picker(pfd[1], opts)) {
            run_fallback_picker(pfd[1], opts);
        }
        close(pfd[1]);
        _exit(0);
    }

    close(pfd[1]);
    pk->pipe_fd = pfd[0];
    pk->pid = pid;
    pk->multi = opts->multiple && !opts->directory;
    pk->len = 0;
    return true;
}

bool kbit_picker_open_dir(kbit_picker_t *pk, const char *initial_dir, const char *parent_win) {
    kbit_picker_opts_t opts;
    memset(&opts, 0, sizeof(opts));
    opts.title = "Select Folder";
    opts.initial_dir = initial_dir;
    opts.parent_win = parent_win;
    opts.directory = true;
    opts.modal = true;
    return kbit_picker_open(pk, &opts);
}

bool kbit_picker_open_files(kbit_picker_t *pk, const char *initial_dir,
                            const char *parent_win, bool multi, bool modal) {
    kbit_picker_opts_t opts;
    memset(&opts, 0, sizeof(opts));
    opts.title = "Open File";
    opts.initial_dir = initial_dir;
    opts.parent_win = parent_win;
    opts.directory = false;
    opts.multiple = multi;
    opts.modal = modal;
    return kbit_picker_open(pk, &opts);
}

static void finish_picker_output(kbit_picker_t *pk, char *out, size_t cap) {
    if (out && cap > 0) out[0] = '\0';
    if (!pk->buf || pk->len == 0 || !out || cap < 2) return;
    pk->buf[pk->len] = '\0';

    size_t pos = 0;
    size_t written = 0;
    char decoded[4096];
    while (pos < pk->len) {
        size_t start = pos;
        while (pos < pk->len && pk->buf[pos] != '\n') pos++;
        size_t llen = pos - start;
        if (pos < pk->len && pk->buf[pos] == '\n') pos++;
        if (llen > 0 && pk->buf[start + llen - 1] == '\r') llen--;
        if (llen == 0) continue;

        char saved = pk->buf[start + llen];
        pk->buf[start + llen] = '\0';
        bool ok = kbit_picker_decode_uri(pk->buf + start, decoded, sizeof(decoded));
        pk->buf[start + llen] = saved;
        if (!ok) continue;

        size_t dlen = strlen(decoded);
        if (written > 0) {
            if (!pk->multi) break;
            if (written + 1 + dlen >= cap) break;
            out[written++] = '\n';
        } else {
            if (dlen >= cap) break;
        }
        memcpy(out + written, decoded, dlen);
        written += dlen;
        out[written] = '\0';
        if (!pk->multi) break;
    }
}

bool kbit_picker_poll(kbit_picker_t *pk, char *out, size_t cap) {
    if (out && cap > 0) out[0] = '\0';
    if (!pk || pk->pipe_fd < 0) return false;

    char tmp[1024];
    for (;;) {
        ssize_t n = read(pk->pipe_fd, tmp, sizeof(tmp));
        if (n > 0) {
            size_t need = pk->len + (size_t)n + 1;
            if (need <= KBIT_PICKER_MAX_BYTES + 1) {
                if (need > pk->cap) {
                    size_t nc = pk->cap ? pk->cap * 2 : 4096;
                    while (nc < need) nc *= 2;
                    if (nc > KBIT_PICKER_MAX_BYTES + 1) nc = KBIT_PICKER_MAX_BYTES + 1;
                    char *nb = realloc(pk->buf, nc);
                    if (nb) {
                        pk->buf = nb;
                        pk->cap = nc;
                    }
                }
                if (pk->buf && need <= pk->cap) {
                    memcpy(pk->buf + pk->len, tmp, (size_t)n);
                    pk->len += (size_t)n;
                }
            }
            continue;
        }
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return false;

        /* EOF or error: finish */
        close(pk->pipe_fd);
        pk->pipe_fd = -1;
        if (pk->pid > 0) {
            int st = 0;
            while (waitpid(pk->pid, &st, 0) < 0 && errno == EINTR) {}
            pk->pid = -1;
        }
        finish_picker_output(pk, out, cap);
        free(pk->buf);
        pk->buf = NULL;
        pk->len = pk->cap = 0;
        return true;
    }
}

void kbit_picker_cancel(kbit_picker_t *pk) {
    if (!pk) return;
    if (pk->pipe_fd >= 0) {
        close(pk->pipe_fd);
        pk->pipe_fd = -1;
    }
    if (pk->pid > 0) {
        int st = 0;
        (void)kill(pk->pid, SIGTERM);
        while (waitpid(pk->pid, &st, 0) < 0 && errno == EINTR) {}
        pk->pid = -1;
    }
    free(pk->buf);
    pk->buf = NULL;
    pk->len = pk->cap = 0;
}
