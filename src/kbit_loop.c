#include "kbit.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

static volatile sig_atomic_t g_quit_flag = 0;
static volatile sig_atomic_t g_sigchld_flag = 0;

static void on_term_sig(int s) { (void)s; g_quit_flag = 1; }
static void on_chld_sig(int s) { (void)s; g_sigchld_flag = 1; }

static int64_t now_us(void) {
    struct timespec ts;
    return clock_gettime(CLOCK_MONOTONIC, &ts) == 0
        ? (int64_t)ts.tv_sec * 1000000LL + (int64_t)(ts.tv_nsec / 1000L) : 0;
}

static int64_t sat_add_i64(int64_t a, int64_t b) {
    if (b > 0 && a > INT64_MAX - b) return INT64_MAX;
    if (b < 0 && a < INT64_MIN - b) return INT64_MIN;
    return a + b;
}

typedef struct { char *buf; size_t cap, pos; bool trunc; } jbuf_t;

static void jb_fmt(jbuf_t *j, const char *fmt, ...) {
    if (j->pos + 1 >= j->cap) { j->trunc = true; return; }
    size_t rem = j->cap - j->pos;
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(j->buf + j->pos, rem, fmt, ap);
    va_end(ap);
    if (n < 0) return;
    if ((size_t)n >= rem) { j->pos = j->cap - 1; j->buf[j->pos] = '\0'; j->trunc = true; }
    else j->pos += (size_t)n;
}

static void jb_esc(jbuf_t *j, const char *s) {
    static const char from[] = "\"\\\b\f\n\r\t", to[] = "\"\\bfnrt";
    if (!s) return;
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
        const char *hit = strchr(from, (int)*p);
        if (hit) jb_fmt(j, "\\%c", to[hit - from]);
        else if (*p < 0x20u) jb_fmt(j, "\\u%04x", (unsigned)*p);
        else if (j->pos + 1 < j->cap) { j->buf[j->pos++] = (char)*p; j->buf[j->pos] = '\0'; }
        else j->trunc = true;
    }
}

static int poll_wait_ms(int fd, short ev, int64_t deadline) {
    for (;;) {
        int64_t rem = deadline - kbit_now_ms();
        if (rem <= 0) return 0;
        struct pollfd p = { .fd = fd, .events = ev };
        int pr = poll(&p, 1, (int)rem);
        if (pr < 0 && errno == EINTR) continue;
        return pr;
    }
}

static void write_all_fd(int fd, const char *data, size_t len) {
    size_t off = 0;
    int64_t deadline = kbit_now_ms() + 250;
    while (off < len) {
        ssize_t n = send(fd, data + off, len - off, MSG_NOSIGNAL);
        if (n > 0) { off += (size_t)n; continue; }
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK) && poll_wait_ms(fd, POLLOUT, deadline) > 0) continue;
        break;
    }
}

static ssize_t read_inspect_cmd(int cfd, char *cmd, size_t cap) {
    size_t len = 0;
    int64_t deadline = kbit_now_ms() + 250;
    while (len + 1 < cap && poll_wait_ms(cfd, POLLIN, deadline) > 0) {
        ssize_t n = read(cfd, cmd + len, cap - 1 - len);
        if (n > 0) { len += (size_t)n; if (memchr(cmd, '\n', len)) break; }
        else if (n == 0) break;
        else if (errno != EINTR && errno != EAGAIN && errno != EWOULDBLOCK) return -1;
    }
    cmd[len] = '\0';
    char *nl = strchr(cmd, '\n');
    if (nl) *nl = '\0';
    len = strlen(cmd);
    while (len > 0 && (cmd[len - 1] == '\n' || cmd[len - 1] == '\r')) cmd[--len] = '\0';
    return (ssize_t)len;
}

static void inspect_open(kbit_loop_t *loop) {
    const char *env = getenv("KBIT_INSPECT");
    if (!env || strcmp(env, "1") != 0) return;
    char path[108];
    const char *rt = getenv("XDG_RUNTIME_DIR");
    int pn = (rt && *rt) ? snprintf(path, sizeof(path), "%s/kbit-inspect-%d.sock", rt, (int)getpid())
                         : snprintf(path, sizeof(path), "/tmp/kbit-inspect-%d.sock", (int)getpid());
    struct sockaddr_un addr = { .sun_family = AF_UNIX };
    if (pn <= 0 || (size_t)pn >= sizeof(addr.sun_path)) return;
    memcpy(addr.sun_path, path, (size_t)pn + 1);
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) return;
    unlink(path);
    mode_t old_um = umask(0177);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old_um);
    if (rc != 0 || listen(fd, 4) != 0) { close(fd); unlink(path); return; }
    (void)chmod(path, 0600);
    loop->inspect_fd = fd;
    memcpy(loop->inspect_path, path, (size_t)pn + 1);
}

static void inspect_dummy_frame(kbit_loop_t *loop) {
    if (!loop->ui || !loop->draw_cb) return;
    kbit_canvas_t dummy = loop->ui->canvas;
    dummy.px = NULL;
    kbit_ui_begin(loop->ui, dummy, kbit_now_ms());
    loop->draw_cb(loop->ui, loop->draw_user);
    kbit_ui_end(loop->ui);
}

static bool inspect_resolve_xy(const kbit_ui_t *ui, const char *arg, int *x, int *y) {
    if (sscanf(arg, "%d %d", x, y) == 2) return true;
    const kbit_node_t *node = kbit_ui_find_node(ui, arg);
    if (!node) return false;
    *x = node->rect.x + node->rect.w / 2;
    *y = node->rect.y + node->rect.h / 2;
    return true;
}

static void inspect_click(kbit_loop_t *loop, int x, int y, uint32_t btn, int count) {
    if (count > 1) loop->ui->now_ms = kbit_now_ms();
    kbit_ui_mouse_move(loop->ui, x, y);
    for (int i = 0; i < count; i++) {
        kbit_ui_mouse_button(loop->ui, x, y, btn, true);
        inspect_dummy_frame(loop);
        kbit_ui_mouse_button(loop->ui, x, y, btn, false);
        if (count > 1 || btn != KBIT_BTN_LEFT) inspect_dummy_frame(loop);
    }
    loop->dirty = true;
}

static void inspect_send_info(kbit_loop_t *loop, int cfd) {
    int pw = 0, ph = 0, s120 = 120, sc = 1, lw = 0, lh = 0;
    if (loop->wl) {
        kbit_wl_get_size(loop->wl, &pw, &ph, &s120, &sc);
        kbit_wl_logical_size(loop->wl, &lw, &lh);
    } else if (loop->ui) {
        pw = loop->ui->canvas.w; ph = loop->ui->canvas.h;
        sc = loop->ui->canvas.scale > 0 ? loop->ui->canvas.scale : 1;
        s120 = sc * 120; lw = pw / sc; lh = ph / sc;
    }
    char out[1024];
    jbuf_t jb = { out, sizeof(out), 0, false };
    jb_fmt(&jb, "{\"version\":\"%s\",\"pid\":%d,\"width\":%d,\"height\":%d,"
                "\"logical_width\":%d,\"logical_height\":%d,\"scale_120\":%d,"
                "\"scale\":%d,\"uses_csd\":%s,\"node_count\":%d,\"max_nodes\":%d,"
                "\"node_overflow_count\":%d,\"focus_id\":\"",
           KBIT_VERSION_STR, (int)getpid(), pw, ph, lw, lh, s120, sc,
           (loop->wl && kbit_wl_uses_csd(loop->wl)) ? "true" : "false",
           loop->ui ? loop->ui->node_count : 0, KBIT_UI_MAX_NODES,
           loop->ui ? loop->ui->node_overflow_count : 0);
    jb_esc(&jb, loop->ui ? loop->ui->focus_id : "");
    jb_fmt(&jb, "\",\"modal_depth\":%d,\"overlay_depth\":%d,\"wants_redraw\":%s,"
                "\"frame_count\":%llu,\"last_frame_us\":%lld}\n",
           loop->ui ? loop->ui->modal_depth : 0, loop->ui ? loop->ui->overlay_depth : 0,
           (loop->ui && kbit_ui_wants_redraw(loop->ui)) ? "true" : "false",
           (unsigned long long)loop->frame_count, (long long)loop->last_frame_us);
    write_all_fd(cfd, out, jb.pos);
}

static void inspect_send_lint(kbit_loop_t *loop, int cfd) {
    kbit_lint_issue_t issues[32];
    int total = kbit_test_lint(loop->ui, issues, 32), show = total < 32 ? total : 32;
    char out[8192];
    jbuf_t jb = { out, sizeof(out) - 4, 0, false };
    jb_fmt(&jb, "{\"count\":%d,\"issues\":[", total);
    for (int i = 0; i < show; i++) {
        size_t saved = jb.pos;
        jb.trunc = false;
        jb_fmt(&jb, "%s{\"kind\":%d,\"a\":\"", i > 0 ? "," : "", (int)issues[i].kind);
        jb_esc(&jb, issues[i].id_a);
        jb_fmt(&jb, "\",\"b\":\"");
        jb_esc(&jb, issues[i].id_b);
        jb_fmt(&jb, "\",\"detail\":\"");
        jb_esc(&jb, issues[i].detail);
        jb_fmt(&jb, "\"}");
        if (jb.trunc) { jb.pos = saved; out[jb.pos] = '\0'; break; }
    }
    jb.cap = sizeof(out);
    jb_fmt(&jb, "]}\n");
    write_all_fd(cfd, out, jb.pos);
}

static void handle_inspect_client(kbit_loop_t *loop, int cfd) {
    char cmd[512];
    if (read_inspect_cmd(cfd, cmd, sizeof(cmd)) <= 0) { close(cfd); return; }

    const char *resp = "ERR unknown\n";
    int x = 0, y = 0;
    if (strcmp(cmd, "INFO") == 0) {
        inspect_send_info(loop, cfd); resp = NULL;
    } else if (strcmp(cmd, "TREE") == 0 && loop->ui) {
        char *jbuf = malloc(65536);
        if (jbuf) {
            size_t jlen = kbit_test_tree_json(loop->ui, jbuf, 65535);
            jbuf[jlen++] = '\n';
            write_all_fd(cfd, jbuf, jlen);
            free(jbuf);
        }
        resp = NULL;
    } else if (strcmp(cmd, "LINT") == 0 && loop->ui) {
        inspect_send_lint(loop, cfd); resp = NULL;
    } else if (strcmp(cmd, "QUIT") == 0) {
        loop->running = false; resp = "OK\n";
    } else if (loop->ui && (strncmp(cmd, "CLICK ", 6) == 0 || strncmp(cmd, "DBLCLICK ", 9) == 0 ||
                            strncmp(cmd, "RCLICK ", 7) == 0 || strncmp(cmd, "MOVE ", 5) == 0)) {
        const char *arg = strchr(cmd, ' ') + 1;
        if (!inspect_resolve_xy(loop->ui, arg, &x, &y)) resp = "ERR not_found\n";
        else {
            if (cmd[0] == 'M') { kbit_ui_mouse_move(loop->ui, x, y); inspect_dummy_frame(loop); loop->dirty = true; }
            else inspect_click(loop, x, y, cmd[0] == 'R' ? KBIT_BTN_RIGHT : KBIT_BTN_LEFT, cmd[0] == 'D' ? 2 : 1);
            resp = "OK\n";
        }
    } else if (strncmp(cmd, "DRAG ", 5) == 0 && loop->ui) {
        int x0 = 0, y0 = 0, x1 = 0, y1 = 0, steps = 8;
        if (sscanf(cmd + 5, "%d %d %d %d %d", &x0, &y0, &x1, &y1, &steps) >= 4) {
            steps = steps < 1 ? 1 : (steps > 256 ? 256 : steps);
            kbit_ui_mouse_move(loop->ui, x0, y0);
            kbit_ui_mouse_button(loop->ui, x0, y0, KBIT_BTN_LEFT, true);
            inspect_dummy_frame(loop);
            for (int i = 1; i <= steps; i++) {
                int cx = (int)((int64_t)x0 + (((int64_t)x1 - (int64_t)x0) * i) / steps);
                int cy = (int)((int64_t)y0 + (((int64_t)y1 - (int64_t)y0) * i) / steps);
                kbit_ui_mouse_move(loop->ui, cx, cy);
                inspect_dummy_frame(loop);
            }
            kbit_ui_mouse_button(loop->ui, x1, y1, KBIT_BTN_LEFT, false);
            inspect_dummy_frame(loop);
            loop->dirty = true;
            resp = "OK\n";
        } else resp = "ERR bad_drag\n";
    } else if ((strncmp(cmd, "HSCROLL ", 8) == 0 || strncmp(cmd, "SCROLL ", 7) == 0) && loop->ui) {
        bool h = (cmd[0] == 'H');
        const char *arg = cmd + (h ? 8 : 7);
        double dx = 0.0, dy = 0.0;
        char idbuf[KBIT_UI_ID_MAX];
        bool ok = h ? (sscanf(arg, "%d %d %lf %lf", &x, &y, &dx, &dy) == 4 ||
                       (sscanf(arg, "%63s %lf %lf", idbuf, &dx, &dy) == 3 && inspect_resolve_xy(loop->ui, idbuf, &x, &y)))
                    : (sscanf(arg, "%d %d %lf", &x, &y, &dy) == 3 ||
                       (sscanf(arg, "%63s %lf", idbuf, &dy) == 2 && inspect_resolve_xy(loop->ui, idbuf, &x, &y)));
        if (ok) {
            kbit_ui_mouse_move(loop->ui, x, y);
            if (h) loop->ui->scroll_delta_x += dx;
            kbit_ui_scroll(loop->ui, dy);
            inspect_dummy_frame(loop);
            loop->dirty = true;
            resp = "OK\n";
        } else resp = h ? "ERR bad_hscroll\n" : "ERR bad_scroll\n";
    } else if (strncmp(cmd, "KEY ", 4) == 0 && loop->ui) {
        unsigned int sym = 0, mods = 0;
        if (sscanf(cmd + 4, "%x %x", &sym, &mods) >= 1) {
            kbit_ui_key(loop->ui, (uint32_t)sym, (uint32_t)mods, "");
            loop->dirty = true;
            resp = "OK\n";
        } else resp = "ERR bad_key\n";
    } else if (strncmp(cmd, "TYPE ", 5) == 0 && loop->ui) {
        for (const char *p = cmd + 5; *p; ) {
            const char *start = p;
            uint32_t cp = kbit_utf8_next(&p);
            if (cp == 0) break;
            size_t clen = (size_t)(p - start);
            char ch[8];
            if (clen >= sizeof(ch)) continue;
            memcpy(ch, start, clen); ch[clen] = '\0';
            kbit_ui_key(loop->ui, cp, 0, ch);
            inspect_dummy_frame(loop);
        }
        loop->dirty = true;
        resp = "OK\n";
    } else if (strncmp(cmd, "SNAP ", 5) == 0 && loop->ui && loop->draw_cb) {
        int pw = 800, ph = 600, s120 = 120, sc = 1;
        if (loop->wl) kbit_wl_get_size(loop->wl, &pw, &ph, &s120, &sc);
        else if (loop->ui->canvas.w > 0 && loop->ui->canvas.h > 0) {
            pw = loop->ui->canvas.w; ph = loop->ui->canvas.h; sc = loop->ui->canvas.scale;
        }
        bool ok = false;
        if (pw > 0 && ph > 0 && pw <= 16384 && ph <= 16384) {
            uint32_t *tmp = calloc((size_t)pw * (size_t)ph, sizeof(uint32_t));
            if (tmp) {
                kbit_canvas_t saved = loop->ui->canvas;
                kbit_ui_begin(loop->ui, kbit_canvas_make(tmp, pw, ph, pw, sc), kbit_now_ms());
                loop->draw_cb(loop->ui, loop->draw_user);
                kbit_ui_end(loop->ui);
                ok = kbit_png_write(cmd + 5, tmp, pw, ph, pw);
                free(tmp);
                loop->ui->canvas = saved;
            }
        }
        resp = ok ? "OK\n" : "ERR snap_failed\n";
    }
    if (resp) write_all_fd(cfd, resp, strlen(resp));
    close(cfd);
}

void kbit_loop_init(kbit_loop_t *loop, kbit_wl_t *wl) {
    if (!loop) return;
    memset(loop, 0, sizeof(*loop));
    loop->wl = wl; loop->running = true; loop->dirty = true;
    loop->inspect_fd = -1; loop->next_timer_id = 1;
    inspect_open(loop);
}

void kbit_loop_free(kbit_loop_t *loop) {
    if (!loop) return;
    if (loop->inspect_fd >= 0) { close(loop->inspect_fd); loop->inspect_fd = -1; }
    if (loop->inspect_path[0]) { unlink(loop->inspect_path); loop->inspect_path[0] = '\0'; }
    loop->fd_count = 0;
}

bool kbit_loop_watch_fd(kbit_loop_t *loop, int fd, short events, kbit_fd_cb cb, void *user) {
    if (!loop || fd < 0 || !cb) return false;
    for (int i = 0; i < loop->fd_count; i++) {
        if (loop->fds[i].fd == fd) { loop->fds[i] = (kbit_watch_fd_t){ fd, events, cb, user }; return true; }
    }
    if (loop->fd_count >= KBIT_LOOP_MAX_FDS) return false;
    loop->fds[loop->fd_count++] = (kbit_watch_fd_t){ fd, events, cb, user };
    return true;
}

void kbit_loop_unwatch_fd(kbit_loop_t *loop, int fd) {
    if (!loop || fd < 0) return;
    for (int i = 0; i < loop->fd_count; i++) {
        if (loop->fds[i].fd == fd) { loop->fds[i] = loop->fds[--loop->fd_count]; return; }
    }
}

void kbit_loop_clear_fds(kbit_loop_t *loop) { if (loop) loop->fd_count = 0; }
void kbit_loop_set_sigchld(kbit_loop_t *l, kbit_sigchld_cb cb, void *u) { if (l) { l->sigchld_cb = cb; l->sigchld_user = u; } }
void kbit_loop_mark_dirty(kbit_loop_t *loop) { if (loop) loop->dirty = true; }
void kbit_loop_quit(kbit_loop_t *loop) { if (loop) loop->running = false; }
bool kbit_loop_running(const kbit_loop_t *loop) { return loop && loop->running && !g_quit_flag; }

int kbit_loop_add_timer(kbit_loop_t *loop, int64_t delay_ms, int64_t interval_ms,
                        kbit_timer_cb cb, void *user) {
    if (!loop || !cb || delay_ms < 0) return -1;
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (loop->timers[i].active) continue;
        int id = loop->next_timer_id > 0 ? loop->next_timer_id : 1;
        loop->next_timer_id = (id == INT_MAX) ? 1 : id + 1;
        loop->timers[i] = (kbit_timer_t){
            id, sat_add_i64(kbit_now_ms(), delay_ms),
            interval_ms > 0 ? interval_ms : 0, cb, user, true
        };
        return id;
    }
    return -1;
}

void kbit_loop_cancel_timer(kbit_loop_t *loop, int timer_id) {
    if (!loop || timer_id <= 0) return;
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (loop->timers[i].active && loop->timers[i].id == timer_id) { loop->timers[i].active = false; return; }
    }
}

static bool wl_clip_read(void *u, char *b, size_t c, size_t *o) { return kbit_wl_clipboard_read(u, b, c, o); }
static bool wl_clip_write(void *u, const char *s) { return kbit_wl_clipboard_write(u, s); }
static bool wl_prim_read(void *u, char *b, size_t c, size_t *o) { return kbit_wl_primary_read(u, b, c, o); }
static bool wl_prim_write(void *u, const char *s) { return kbit_wl_primary_write(u, s); }

void kbit_loop_set_ui(kbit_loop_t *loop, kbit_ui_t *ui, kbit_draw_cb draw_cb, void *draw_user) {
    if (!loop) return;
    loop->ui = ui; loop->draw_cb = draw_cb; loop->draw_user = draw_user;
    if (ui && loop->wl && !ui->clip_read_cb && !ui->clip_write_cb) {
        kbit_ui_set_clipboard(ui, wl_clip_read, wl_clip_write, loop->wl);
    }
    if (ui && loop->wl && !ui->primary_read_cb && !ui->primary_write_cb) {
        kbit_ui_set_primary_cb(ui, wl_prim_read, wl_prim_write, loop->wl);
    }
}

void kbit_ui_handle_csd(kbit_ui_t *ui, kbit_wl_t *wl, kbit_loop_t *loop, const char *title) {
    if (!ui || !wl || !kbit_wl_uses_csd(wl)) return;
    kbit_csd_action_t act = kbit_csd_titlebar(ui, title ? title : "", kbit_wl_is_maximized(wl));
    if (act == KBIT_CSD_CLOSE && loop) kbit_loop_quit(loop);
    else if (act == KBIT_CSD_MAXIMIZE) kbit_wl_toggle_maximize(wl);
    else if (act == KBIT_CSD_MINIMIZE) kbit_wl_minimize(wl);
    else if (act == KBIT_CSD_MOVE) kbit_wl_start_move(wl);
}

static void render_ui_frame(kbit_loop_t *loop) {
    if (!loop->wl || !loop->ui || !loop->draw_cb) return;
    int pw = 0, ph = 0, stride = 0, ui_scale = 1;
    uint32_t *px = kbit_wl_begin_frame(loop->wl, &pw, &ph, &stride, &ui_scale);
    if (!px) return;

    int64_t t0 = now_us();
    kbit_ui_begin(loop->ui, kbit_canvas_make(px, pw, ph, stride, ui_scale), kbit_now_ms());
    loop->draw_cb(loop->ui, loop->draw_user);
    kbit_ui_end(loop->ui);
    kbit_wl_set_cursor(loop->wl, kbit_ui_cursor(loop->ui));
    if (loop->ui->ime_want_active) {
        int ix = loop->ui->ime_rect.x, iy = loop->ui->ime_rect.y;
        int iw = loop->ui->ime_rect.w, ih = loop->ui->ime_rect.h, lw = 0, lh = 0;
        kbit_wl_logical_size(loop->wl, &lw, &lh);
        if (pw > 0 && ph > 0 && lw > 0 && lh > 0) {
            ix = (int)(((int64_t)ix * lw + pw / 2) / pw);
            iy = (int)(((int64_t)iy * lh + ph / 2) / ph);
            iw = (int)(((int64_t)iw * lw + pw / 2) / pw);
            ih = (int)(((int64_t)ih * lh + ph / 2) / ph);
            if (loop->ui->ime_rect.w > 0 && iw < 1) iw = 1;
            if (loop->ui->ime_rect.h > 0 && ih < 1) ih = 1;
        }
        kbit_wl_text_input_enable(loop->wl, true, ix, iy, iw, ih);
    } else {
        kbit_wl_text_input_enable(loop->wl, false, 0, 0, 0, 0);
    }
    (void)kbit_wl_end_frame(loop->wl);
    int64_t dt = now_us() - t0;
    loop->last_frame_us = dt > 0 ? dt : 0;
    loop->frame_count++;
    loop->dirty = kbit_ui_wants_redraw(loop->ui);
}

static int compute_timeout(const kbit_loop_t *loop, int timeout, int64_t now, int64_t *out_wake) {
    int64_t ui_wake = -1;
    if (loop->wl) {
        int rep = kbit_wl_repeat_timeout_ms(loop->wl);
        if (rep >= 0 && (timeout < 0 || rep < timeout)) timeout = rep;
    }
    if (loop->ui) {
        int64_t ut = kbit_ui_next_timer_ms(loop->ui);
        if (ut >= 0) {
            ui_wake = sat_add_i64(now, ut);
            int uti = ut > INT_MAX ? INT_MAX : (int)ut;
            if (timeout < 0 || uti < timeout) timeout = uti;
        }
    }
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (!loop->timers[i].active) continue;
        int64_t rem = loop->timers[i].due_ms - now;
        int r = rem <= 0 ? 0 : (rem > INT_MAX ? INT_MAX : (int)rem);
        if (timeout < 0 || r < timeout) timeout = r;
    }
    if (out_wake) *out_wake = ui_wake;
    return timeout;
}

static void fire_timers(kbit_loop_t *loop) {
    int64_t now = kbit_now_ms();
    if (loop->ui && loop->ui->toast_msg[0] && loop->ui->toast_until_ms > 0 && now >= loop->ui->toast_until_ms) {
        loop->dirty = true;
    }
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (!loop->timers[i].active || now < loop->timers[i].due_ms) continue;
        int tid = loop->timers[i].id;
        kbit_timer_cb cb = loop->timers[i].cb;
        void *ud = loop->timers[i].user;
        if (loop->timers[i].interval_ms > 0) loop->timers[i].due_ms = sat_add_i64(now, loop->timers[i].interval_ms);
        else loop->timers[i].active = false;
        if (cb) cb(tid, ud);
    }
}

static bool fd_is_watched(const kbit_loop_t *loop, const kbit_watch_fd_t *w) {
    for (int j = 0; j < loop->fd_count; j++) {
        if (loop->fds[j].fd == w->fd && loop->fds[j].cb == w->cb && loop->fds[j].user == w->user) return true;
    }
    return false;
}

static void dispatch_sigchld(kbit_loop_t *loop) {
    if (g_sigchld_flag) {
        g_sigchld_flag = 0;
        if (loop->sigchld_cb) loop->sigchld_cb(loop->sigchld_user);
    }
}

static bool loop_needs_draw(const kbit_loop_t *loop) {
    return loop->wl && loop->ui && loop->draw_cb &&
           (loop->dirty || kbit_ui_wants_redraw(loop->ui)) && kbit_wl_can_draw(loop->wl);
}

int kbit_loop_step(kbit_loop_t *loop, int max_timeout_ms) {
    if (!loop || !loop->running || g_quit_flag) return 0;
    dispatch_sigchld(loop);
    if (loop_needs_draw(loop)) render_ui_frame(loop);
    if (loop->wl) {
        if (!kbit_wl_prepare_read(loop->wl)) { loop->running = false; return -1; }
        if (loop_needs_draw(loop)) {
            if (!kbit_wl_finish_read(loop->wl, false, false)) { loop->running = false; return -1; }
            return 1;
        }
    }

    struct pollfd pfds[KBIT_LOOP_MAX_FDS + 2];
    int nfds = 0, wl_idx = -1, insp_idx = -1;
    if (loop->wl) {
        wl_idx = nfds++;
        pfds[wl_idx] = (struct pollfd){ kbit_wl_fd(loop->wl),
            (short)(POLLIN | (kbit_wl_needs_flush(loop->wl) ? POLLOUT : 0)), 0 };
    }
    if (loop->inspect_fd >= 0) {
        insp_idx = nfds++;
        pfds[insp_idx] = (struct pollfd){ loop->inspect_fd, POLLIN, 0 };
    }
    kbit_watch_fd_t snap[KBIT_LOOP_MAX_FDS];
    int snap_n = loop->fd_count, custom_base = nfds;
    if (snap_n > 0) memcpy(snap, loop->fds, (size_t)snap_n * sizeof(snap[0]));
    for (int i = 0; i < snap_n; i++) pfds[nfds++] = (struct pollfd){ snap[i].fd, snap[i].events, 0 };

    int64_t ui_wake_at = -1;
    int pr = poll(pfds, (nfds_t)nfds, compute_timeout(loop, max_timeout_ms, kbit_now_ms(), &ui_wake_at));
    if (pr < 0) {
        if (loop->wl) (void)kbit_wl_finish_read(loop->wl, false, false);
        if (errno == EINTR) { dispatch_sigchld(loop); return g_quit_flag ? 0 : 1; }
        loop->running = false;
        return -1;
    }

    if (loop->ui && ui_wake_at >= 0 && kbit_now_ms() >= ui_wake_at) loop->dirty = true;
    if (loop->wl) {
        bool rd = (pr > 0 && wl_idx >= 0 && (pfds[wl_idx].revents & (POLLIN | POLLHUP | POLLERR)));
        bool wr = (pr > 0 && wl_idx >= 0 && (pfds[wl_idx].revents & POLLOUT));
        if (!kbit_wl_finish_read(loop->wl, rd, wr)) { loop->running = false; return -1; }
        kbit_wl_repeat_tick(loop->wl);
    }
    if (pr > 0 && insp_idx >= 0 && (pfds[insp_idx].revents & POLLIN)) {
        for (;;) {
            int cfd = accept4(loop->inspect_fd, NULL, NULL, SOCK_NONBLOCK | SOCK_CLOEXEC);
            if (cfd < 0) { if (errno == EINTR) continue; break; }
            handle_inspect_client(loop, cfd);
        }
    }
    for (int i = 0; pr > 0 && i < snap_n; i++) {
        short rev = pfds[custom_base + i].revents;
        if (rev && snap[i].cb && fd_is_watched(loop, &snap[i])) snap[i].cb(snap[i].fd, rev, snap[i].user);
    }
    dispatch_sigchld(loop);
    fire_timers(loop);
    return loop->running && !g_quit_flag ? 1 : 0;
}

int kbit_loop_run(kbit_loop_t *loop) {
    if (!loop) return -1;
    g_quit_flag = g_sigchld_flag = 0;
    static const int sigs[4] = { SIGTERM, SIGINT, SIGCHLD, SIGPIPE };
    struct sigaction old_sa[4];
    for (int i = 0; i < 4; i++) {
        struct sigaction sa = { 0 };
        sa.sa_handler = (i < 2) ? on_term_sig : (i == 2 ? on_chld_sig : SIG_IGN);
        if (i == 2) sa.sa_flags = SA_NOCLDSTOP;
        sigemptyset(&sa.sa_mask);
        sigaction(sigs[i], &sa, &old_sa[i]);
    }
    int rc = 0;
    while (loop->running && !g_quit_flag) {
        int s = kbit_loop_step(loop, -1);
        if (s <= 0) { if (s < 0) rc = -1; break; }
    }
    for (int i = 0; i < 4; i++) sigaction(sigs[i], &old_sa[i], NULL);
    return rc;
}
