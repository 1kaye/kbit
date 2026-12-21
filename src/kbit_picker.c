#include "kbit.h"

#include <ctype.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stddef.h>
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
    return (c >= 'A' && c <= 'F') ? (c - 'A' + 10) : -1;
}

static bool write_all_eintr(int fd, const char *buf, size_t len) {
    for (size_t off = 0; off < len; ) {
        ssize_t n = write(fd, buf + off, len - off);
        if (n > 0) off += (size_t)n;
        else if (n < 0 && errno == EINTR) continue;
        else return false;
    }
    return true;
}

bool kbit_picker_decode_uri(const char *uri, char *out, size_t cap) {
    if (!uri || !out || cap < 2) return false;
    while (*uri && isspace((unsigned char)*uri)) uri++;
    size_t len = strlen(uri);
    while (len > 0 && isspace((unsigned char)uri[len - 1])) len--;
    if (len == 0 || (len == 1 && uri[0] == '-')) return false;

    const char *p = uri, *end = uri + len;
    bool is_uri = (len >= 7 && strncmp(p, "file://", 7) == 0);
    if (is_uri) {
        p += 7;
        if ((size_t)(end - p) >= 10 && strncmp(p, "localhost/", 10) == 0) p += 9;
        if (p >= end || *p != '/') return false;
    }
    size_t o = 0;
    while (p < end && o + 1 < cap) {
        if (is_uri && *p == '%' && p + 2 < end &&
            isxdigit((unsigned char)p[1]) && isxdigit((unsigned char)p[2])) {
            int ch = (hex_val((unsigned char)p[1]) << 4) | hex_val((unsigned char)p[2]);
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
typedef struct { const char *name, *message; int _need_free; } sd_bus_error_compat;
typedef int (*sd_bus_message_handler_t)(sd_bus_message *, void *, sd_bus_error_compat *);

typedef struct {
    int (*open_user)(sd_bus **);
    sd_bus *(*unref)(sd_bus *);
    int (*get_unique_name)(sd_bus *, const char **);
    int (*match_signal)(sd_bus *, sd_bus_slot **, const char *, const char *,
                        const char *, const char *, sd_bus_message_handler_t, void *);
    sd_bus_slot *(*slot_unref)(sd_bus_slot *);
    int (*msg_new_method_call)(sd_bus *, sd_bus_message **, const char *,
                               const char *, const char *, const char *);
    int (*msg_append)(sd_bus_message *, const char *, ...);
    int (*msg_open_container)(sd_bus_message *, char, const char *);
    int (*msg_close_container)(sd_bus_message *);
    int (*msg_append_array)(sd_bus_message *, char, const void *, size_t);
    int (*call)(sd_bus *, sd_bus_message *, uint64_t, sd_bus_error_compat *, sd_bus_message **);
    sd_bus_message *(*msg_unref)(sd_bus_message *);
    int (*msg_read)(sd_bus_message *, const char *, ...);
    int (*msg_enter_container)(sd_bus_message *, char, const char *);
    int (*msg_exit_container)(sd_bus_message *);
    int (*msg_skip)(sd_bus_message *, const char *);
    int (*get_fd)(sd_bus *);
    int (*process)(sd_bus *, sd_bus_message **);
    int (*get_timeout)(sd_bus *, uint64_t *);
} sdbus_api_t;

typedef struct { sdbus_api_t *api; int pipe_w; bool multi, done; } portal_ctx_t;

static bool load_sdbus(sdbus_api_t *api, void **out_handle) {
    static const char *const libs[] = { "libsystemd.so.0", "libelogind.so.0", "libbasu.so.0" };
    static const struct { size_t off; const char *sym; } syms[] = {
        { offsetof(sdbus_api_t, open_user), "sd_bus_open_user" },
        { offsetof(sdbus_api_t, unref), "sd_bus_unref" },
        { offsetof(sdbus_api_t, get_unique_name), "sd_bus_get_unique_name" },
        { offsetof(sdbus_api_t, match_signal), "sd_bus_match_signal" },
        { offsetof(sdbus_api_t, slot_unref), "sd_bus_slot_unref" },
        { offsetof(sdbus_api_t, msg_new_method_call), "sd_bus_message_new_method_call" },
        { offsetof(sdbus_api_t, msg_append), "sd_bus_message_append" },
        { offsetof(sdbus_api_t, msg_open_container), "sd_bus_message_open_container" },
        { offsetof(sdbus_api_t, msg_close_container), "sd_bus_message_close_container" },
        { offsetof(sdbus_api_t, msg_append_array), "sd_bus_message_append_array" },
        { offsetof(sdbus_api_t, call), "sd_bus_call" },
        { offsetof(sdbus_api_t, msg_unref), "sd_bus_message_unref" },
        { offsetof(sdbus_api_t, msg_read), "sd_bus_message_read" },
        { offsetof(sdbus_api_t, msg_enter_container), "sd_bus_message_enter_container" },
        { offsetof(sdbus_api_t, msg_exit_container), "sd_bus_message_exit_container" },
        { offsetof(sdbus_api_t, msg_skip), "sd_bus_message_skip" },
        { offsetof(sdbus_api_t, get_fd), "sd_bus_get_fd" },
        { offsetof(sdbus_api_t, process), "sd_bus_process" },
        { offsetof(sdbus_api_t, get_timeout), "sd_bus_get_timeout" },
    };
    void *h = NULL;
    for (size_t i = 0; i < 3 && !h; i++) h = dlopen(libs[i], RTLD_LAZY | RTLD_LOCAL);
    if (!h) return false;
    for (size_t i = 0; i < sizeof(syms) / sizeof(syms[0]); i++) {
        void *fn = dlsym(h, syms[i].sym);
        if (!fn) { dlclose(h); return false; }
        memcpy((char *)api + syms[i].off, &fn, sizeof(fn));
    }
    *out_handle = h;
    return true;
}

static int on_portal_response(sd_bus_message *m, void *userdata, sd_bus_error_compat *err) {
    (void)err;
    portal_ctx_t *ctx = userdata;
    sdbus_api_t *api = ctx->api;
    uint32_t response = 2;
    if (api->msg_read(m, "u", &response) >= 0 && response == 0 &&
        api->msg_enter_container(m, 'a', "{sv}") >= 0) {
        while (api->msg_enter_container(m, 'e', "sv") > 0) {
            const char *key = NULL;
            if (api->msg_read(m, "s", &key) >= 0 && key && strcmp(key, "uris") == 0) {
                if (api->msg_enter_container(m, 'v', "as") >= 0) {
                    if (api->msg_enter_container(m, 'a', "s") >= 0) {
                        const char *uri = NULL;
                        while (api->msg_read(m, "s", &uri) > 0) {
                            if (!uri || !*uri) continue;
                            if (!write_all_eintr(ctx->pipe_w, uri, strlen(uri)) ||
                                !write_all_eintr(ctx->pipe_w, "\n", 1) || !ctx->multi) break;
                        }
                        api->msg_exit_container(m);
                    }
                    api->msg_exit_container(m);
                }
            } else api->msg_skip(m, "v");
            api->msg_exit_container(m);
        }
        api->msg_exit_container(m);
    }
    ctx->done = true;
    return 0;
}

static int append_dict_entry(sdbus_api_t *api, sd_bus_message *m, const char *k,
                             const char *vt, int bv, const char *sv, const void *arr, size_t sz) {
    int r = api->msg_open_container(m, 'e', "sv");
    if (r >= 0) r = api->msg_append(m, "s", k);
    if (r >= 0) r = api->msg_open_container(m, 'v', vt);
    if (r >= 0) {
        if (vt[0] == 'b') r = api->msg_append(m, "b", bv);
        else if (vt[0] == 's') r = api->msg_append(m, "s", sv);
        else r = api->msg_append_array(m, 'y', arr, sz);
    }
    if (r >= 0) r = api->msg_close_container(m);
    if (r >= 0) r = api->msg_close_container(m);
    return r;
}

static int append_image_filters(sdbus_api_t *api, sd_bus_message *m) {
    static const struct { const char *name; uint32_t t[3]; const char *p[3]; int n; } flts[] = {
        { "Images",    { 1u, 0u, 0u }, { "image/*", "*.qoi", "*.ff" }, 3 },
        { "All Files", { 0u, 0u, 0u }, { "*", NULL, NULL },            1 },
    };
    int r = api->msg_open_container(m, 'e', "sv");
    if (r >= 0) r = api->msg_append(m, "s", "filters");
    if (r >= 0) r = api->msg_open_container(m, 'v', "a(sa(us))");
    if (r >= 0) r = api->msg_open_container(m, 'a', "(sa(us))");
    for (size_t i = 0; r >= 0 && i < 2; i++) {
        r = api->msg_open_container(m, 'r', "sa(us)");
        if (r >= 0) r = api->msg_append(m, "s", flts[i].name);
        if (r >= 0) r = api->msg_open_container(m, 'a', "(us)");
        for (int j = 0; r >= 0 && j < flts[i].n; j++) r = api->msg_append(m, "(us)", flts[i].t[j], flts[i].p[j]);
        if (r >= 0) r = api->msg_close_container(m);
        if (r >= 0) r = api->msg_close_container(m);
    }
    for (int k = 0; r >= 0 && k < 3; k++) r = api->msg_close_container(m);
    return r;
}

static bool run_portal_picker(int pipe_w, const kbit_picker_opts_t *opts) {
    sdbus_api_t api;
    void *dlh = NULL;
    if (!load_sdbus(&api, &dlh)) return false;

    sd_bus *bus = NULL;
    const char *uniq = NULL;
    if (api.open_user(&bus) < 0 || !bus || api.get_unique_name(bus, &uniq) < 0 || !uniq) {
        if (bus) api.unref(bus);
        dlclose(dlh);
        return false;
    }

    char clean_uniq[128], token[64], req_path[256], actual_req_path[256];
    size_t uo = 0;
    for (const char *p = (*uniq == ':' ? uniq + 1 : uniq); *p && uo + 1 < sizeof(clean_uniq); p++) {
        clean_uniq[uo++] = (*p == '.') ? '_' : *p;
    }
    clean_uniq[uo] = '\0';
    snprintf(token, sizeof(token), "kbit_%ld", (long)getpid());
    snprintf(req_path, sizeof(req_path), "/org/freedesktop/portal/desktop/request/%s/%s", clean_uniq, token);

    portal_ctx_t ctx = { &api, pipe_w, opts->multiple && !opts->directory, false };
    sd_bus_slot *slot = NULL;
    if (api.match_signal(bus, &slot, "org.freedesktop.portal.Desktop", req_path,
                         "org.freedesktop.portal.Request", "Response", on_portal_response, &ctx) < 0) {
        api.unref(bus); dlclose(dlh); return false;
    }

    const char *title = (opts->title && *opts->title) ? opts->title : (opts->directory ? "Select Folder" : "Open File");
    const char *parent = (opts->parent_win && *opts->parent_win) ? opts->parent_win : "";
    sd_bus_message *msg = NULL, *reply = NULL;
    int r = api.msg_new_method_call(bus, &msg, "org.freedesktop.portal.Desktop",
                                    "/org/freedesktop/portal/desktop",
                                    "org.freedesktop.portal.FileChooser", "OpenFile");
    if (r >= 0) r = api.msg_append(msg, "ss", parent, title);
    if (r >= 0) r = api.msg_open_container(msg, 'a', "{sv}");
    if (r >= 0) r = append_dict_entry(&api, msg, "handle_token", "s", 0, token, NULL, 0);
    if (r >= 0 && opts->directory) r = append_dict_entry(&api, msg, "directory", "b", 1, NULL, NULL, 0);
    if (r >= 0) r = append_dict_entry(&api, msg, "multiple", "b", ctx.multi ? 1 : 0, NULL, NULL, 0);
    if (r >= 0) r = append_dict_entry(&api, msg, "modal", "b", opts->modal ? 1 : 0, NULL, NULL, 0);
    char resolved[4096];
    if (r >= 0 && opts->initial_dir && *opts->initial_dir && realpath(opts->initial_dir, resolved)) {
        r = append_dict_entry(&api, msg, "current_folder", "ay", 0, NULL, resolved, strlen(resolved) + 1);
    }
    if (r >= 0 && opts->image_filter && !opts->directory) r = append_image_filters(&api, msg);
    if (r >= 0) r = api.msg_close_container(msg);
    if (r >= 0) r = api.call(bus, msg, 15000000ULL, NULL, &reply);
    if (msg) api.msg_unref(msg);
    if (r < 0) {
        if (reply) api.msg_unref(reply);
        if (slot) api.slot_unref(slot);
        api.unref(bus); dlclose(dlh);
        return false;
    }

    snprintf(actual_req_path, sizeof(actual_req_path), "%s", req_path);
    if (reply) {
        const char *ret = NULL;
        if (api.msg_read(reply, "o", &ret) >= 0 && ret && *ret && strcmp(ret, req_path) != 0) {
            snprintf(actual_req_path, sizeof(actual_req_path), "%s", ret);
            if (!ctx.done) {
                sd_bus_slot *ns = NULL;
                if (api.match_signal(bus, &ns, "org.freedesktop.portal.Desktop", actual_req_path,
                                     "org.freedesktop.portal.Request", "Response", on_portal_response, &ctx) >= 0) {
                    if (slot) api.slot_unref(slot);
                    slot = ns;
                }
            }
        }
        api.msg_unref(reply);
    }

    int bus_fd = api.get_fd(bus);
    while (!ctx.done && bus_fd >= 0) {
        int pr = api.process(bus, NULL);
        if (pr < 0) break;
        if (pr > 0) continue;
        struct pollfd pfds[2] = { { .fd = bus_fd, .events = POLLIN }, { .fd = pipe_w, .events = 0 } };
        int ret = poll(pfds, 2, -1);
        if (ret < 0) { if (errno == EINTR) continue; break; }
        if (pfds[1].revents & (POLLERR | POLLHUP | POLLNVAL)) {
            sd_bus_message *cm = NULL;
            if (api.msg_new_method_call(bus, &cm, "org.freedesktop.portal.Desktop", actual_req_path,
                                        "org.freedesktop.portal.Request", "Close") >= 0) {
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

static void run_fallback_picker(int wfd, const kbit_picker_opts_t *opts) {
    int dn = open("/dev/null", O_RDWR);
    if (dn >= 0) {
        if (dn != STDIN_FILENO) (void)dup2(dn, STDIN_FILENO);
        if (dn != STDERR_FILENO) (void)dup2(dn, STDERR_FILENO);
        if (dn > 2) close(dn);
    }
    if (dup2(wfd, STDOUT_FILENO) < 0) _exit(126);
    close(wfd);

    const char *title = (opts->title && *opts->title) ? opts->title : (opts->directory ? "Select Folder" : "Open File");
    const char *dir = (opts->initial_dir && *opts->initial_dir) ? opts->initial_dir : ".";
    char init_slash[4096] = "";
    if (opts->initial_dir && *opts->initial_dir) snprintf(init_slash, sizeof(init_slash), "%s/", opts->initial_dir);

    char *argv[12];
    int n = 0;
    argv[n++] = "zenity"; argv[n++] = "--file-selection";
    if (opts->directory) argv[n++] = "--directory";
    else if (opts->multiple) { argv[n++] = "--multiple"; argv[n++] = "--separator=\n"; }
    argv[n++] = "--title"; argv[n++] = (char *)title;
    if (init_slash[0]) { argv[n++] = "--filename"; argv[n++] = init_slash; }
    argv[n] = NULL;
    execvp("zenity", argv);

    n = 0;
    argv[n++] = "kdialog";
    argv[n++] = opts->directory ? "--getexistingdirectory" : "--getopenfilename";
    argv[n++] = (char *)dir;
    if (!opts->directory && opts->multiple) { argv[n++] = "--multiple"; argv[n++] = "--separate-output"; }
    argv[n++] = "--title"; argv[n++] = (char *)title;
    argv[n] = NULL;
    execvp("kdialog", argv);

    if (opts->directory) {
        char *yargv[] = { "yad", "--file", "--directory", "--title", (char *)title, NULL };
        execvp("yad", yargv);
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
    if (pid < 0) { close(pfd[0]); close(pfd[1]); return false; }

    if (pid == 0) {
        prctl(PR_SET_PDEATHSIG, SIGTERM);
        signal(SIGCHLD, SIG_DFL); signal(SIGPIPE, SIG_DFL);
        signal(SIGINT, SIG_DFL);  signal(SIGTERM, SIG_DFL);
        close(pfd[0]);
        int wfd = pfd[1];
        if (wfd <= 2) {
            int moved = fcntl(wfd, F_DUPFD_CLOEXEC, 3);
            if (moved < 0) _exit(126);
            close(wfd);
            wfd = moved;
        }
        int fl = fcntl(wfd, F_GETFL, 0);
        if (fl >= 0) (void)fcntl(wfd, F_SETFL, fl & ~O_NONBLOCK);
        if (!run_portal_picker(wfd, opts)) run_fallback_picker(wfd, opts);
        close(wfd);
        _exit(0);
    }

    close(pfd[1]);
    pk->pipe_fd = pfd[0];
    pk->pid = pid;
    pk->multi = opts->multiple && !opts->directory;
    pk->len = 0;
    return true;
}

bool kbit_picker_open_dir(kbit_picker_t *pk, const char *dir, const char *pwin) {
    kbit_picker_opts_t o = { "Select Folder", dir, pwin, true, false, true, false };
    return kbit_picker_open(pk, &o);
}

bool kbit_picker_open_files(kbit_picker_t *pk, const char *dir, const char *pwin, bool multi, bool modal) {
    kbit_picker_opts_t o = { "Open File", dir, pwin, false, multi, modal, false };
    return kbit_picker_open(pk, &o);
}

static void finish_picker_output(kbit_picker_t *pk, char *out, size_t cap) {
    if (out && cap > 0) out[0] = '\0';
    if (!pk->buf || pk->len == 0 || !out || cap < 2) return;
    pk->buf[pk->len] = '\0';
    size_t pos = 0, written = 0;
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
            if (!pk->multi || written + 1 + dlen >= cap) break;
            out[written++] = '\n';
        } else if (dlen >= cap) break;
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
                    if (nb) { pk->buf = nb; pk->cap = nc; }
                }
                if (pk->buf && need <= pk->cap) { memcpy(pk->buf + pk->len, tmp, (size_t)n); pk->len += (size_t)n; }
            }
            continue;
        }
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return false;

        close(pk->pipe_fd); pk->pipe_fd = -1;
        if (pk->pid > 0) {
            int st = 0;
            while (waitpid(pk->pid, &st, 0) < 0 && errno == EINTR) {}
            pk->pid = -1;
        }
        finish_picker_output(pk, out, cap);
        free(pk->buf); pk->buf = NULL; pk->len = pk->cap = 0;
        return true;
    }
}

void kbit_picker_cancel(kbit_picker_t *pk) {
    if (!pk) return;
    if (pk->pipe_fd >= 0) { close(pk->pipe_fd); pk->pipe_fd = -1; }
    if (pk->pid > 0) {
        int st = 0;
        (void)kill(pk->pid, SIGTERM);
        while (waitpid(pk->pid, &st, 0) < 0 && errno == EINTR) {}
        pk->pid = -1;
    }
    free(pk->buf); pk->buf = NULL; pk->len = pk->cap = 0;
}
