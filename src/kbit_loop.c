#include "kbit.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

static volatile sig_atomic_t g_quit_flag = 0;
static volatile sig_atomic_t g_sigchld_flag = 0;

static void on_term_sig(int sig) {
    (void)sig;
    g_quit_flag = 1;
}

static void on_chld_sig(int sig) {
    (void)sig;
    g_sigchld_flag = 1;
}

static void inspect_open(kbit_loop_t *loop) {
    const char *env = getenv("KBIT_INSPECT");
    if (!env || strcmp(env, "1") != 0) return;

    char path[128];
    const char *rt = getenv("XDG_RUNTIME_DIR");
    if (rt && *rt) {
        snprintf(path, sizeof(path), "%s/kbit-inspect-%d.sock", rt, (int)getpid());
    } else {
        snprintf(path, sizeof(path), "/tmp/kbit-inspect-%d.sock", (int)getpid());
    }

    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) return;

    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    if (strlen(path) >= sizeof(addr.sun_path)) {
        close(fd);
        return;
    }
    snprintf(addr.sun_path, sizeof(addr.sun_path), "%s", path);
    unlink(path);

    mode_t old_um = umask(0177);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old_um);
    if (rc != 0 || listen(fd, 4) != 0) {
        close(fd);
        unlink(path);
        return;
    }
    (void)chmod(path, 0600);
    loop->inspect_fd = fd;
    snprintf(loop->inspect_path, sizeof(loop->inspect_path), "%s", path);
}

static void inspect_close(kbit_loop_t *loop) {
    if (loop->inspect_fd >= 0) {
        close(loop->inspect_fd);
        loop->inspect_fd = -1;
    }
    if (loop->inspect_path[0]) {
        unlink(loop->inspect_path);
        loop->inspect_path[0] = '\0';
    }
}

static void write_all_fd(int fd, const char *data, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n > 0) off += (size_t)n;
        else if (n < 0 && errno == EINTR) continue;
        else break;
    }
}

static void handle_inspect_client(kbit_loop_t *loop, int cfd) {
    char cmd[512];
    ssize_t n = read(cfd, cmd, sizeof(cmd) - 1);
    if (n <= 0) {
        close(cfd);
        return;
    }
    cmd[n] = '\0';
    while (n > 0 && (cmd[n - 1] == '\n' || cmd[n - 1] == '\r')) cmd[--n] = '\0';

    if (strcmp(cmd, "TREE") == 0 && loop->ui) {
        char *jbuf = malloc(65536);
        if (jbuf) {
            size_t jlen = kbit_test_tree_json(loop->ui, jbuf, 65535);
            jbuf[jlen++] = '\n';
            write_all_fd(cfd, jbuf, jlen);
            free(jbuf);
        }
    } else if (strncmp(cmd, "CLICK ", 6) == 0 && loop->ui) {
        const char *arg = cmd + 6;
        int x = 0, y = 0;
        bool ok = false;
        if (sscanf(arg, "%d %d", &x, &y) == 2) {
            ok = true;
        } else {
            const kbit_node_t *node = kbit_ui_find_node(loop->ui, arg);
            if (node) {
                x = node->rect.x + node->rect.w / 2;
                y = node->rect.y + node->rect.h / 2;
                ok = true;
            }
        }
        if (ok) {
            kbit_ui_mouse_move(loop->ui, x, y);
            kbit_ui_mouse_button(loop->ui, x, y, KBIT_BTN_LEFT, true);
            if (loop->draw_cb) {
                kbit_canvas_t dummy = loop->ui->canvas;
                dummy.px = NULL;
                kbit_ui_begin(loop->ui, dummy, kbit_now_ms());
                loop->draw_cb(loop->ui, loop->draw_user);
                kbit_ui_end(loop->ui);
            }
            kbit_ui_mouse_button(loop->ui, x, y, KBIT_BTN_LEFT, false);
            loop->dirty = true;
            write_all_fd(cfd, "OK\n", 3);
        } else {
            write_all_fd(cfd, "ERR not_found\n", 14);
        }
    } else if (strncmp(cmd, "KEY ", 4) == 0 && loop->ui) {
        unsigned int sym = 0, mods = 0;
        if (sscanf(cmd + 4, "%x %x", &sym, &mods) >= 1) {
            kbit_ui_key(loop->ui, (uint32_t)sym, (uint32_t)mods, "");
            loop->dirty = true;
            write_all_fd(cfd, "OK\n", 3);
        } else {
            write_all_fd(cfd, "ERR bad_key\n", 12);
        }
    } else if (strncmp(cmd, "TYPE ", 5) == 0 && loop->ui) {
        kbit_ui_key(loop->ui, 0, 0, cmd + 5);
        loop->dirty = true;
        write_all_fd(cfd, "OK\n", 3);
    } else if (strncmp(cmd, "SNAP ", 5) == 0 && loop->ui && loop->draw_cb) {
        int pw = 800, ph = 600, s120 = 120, sc = 1;
        if (loop->wl) kbit_wl_get_size(loop->wl, &pw, &ph, &s120, &sc);
        else if (loop->ui->canvas.w > 0 && loop->ui->canvas.h > 0) {
            pw = loop->ui->canvas.w;
            ph = loop->ui->canvas.h;
            sc = loop->ui->canvas.scale;
        }
        uint32_t *tmp = calloc((size_t)pw * (size_t)ph, sizeof(uint32_t));
        bool ok = false;
        if (tmp) {
            kbit_canvas_t c = kbit_canvas_make(tmp, pw, ph, pw, sc);
            kbit_ui_begin(loop->ui, c, kbit_now_ms());
            loop->draw_cb(loop->ui, loop->draw_user);
            kbit_ui_end(loop->ui);
            ok = kbit_png_write(cmd + 5, tmp, pw, ph, pw);
            free(tmp);
        }
        write_all_fd(cfd, ok ? "OK\n" : "ERR snap_failed\n", ok ? 3 : 16);
    } else if (strcmp(cmd, "QUIT") == 0) {
        loop->running = false;
        write_all_fd(cfd, "OK\n", 3);
    } else {
        write_all_fd(cfd, "ERR unknown\n", 12);
    }
    close(cfd);
}

void kbit_loop_init(kbit_loop_t *loop, kbit_wl_t *wl) {
    if (!loop) return;
    memset(loop, 0, sizeof(*loop));
    loop->wl = wl;
    loop->running = true;
    loop->dirty = true;
    loop->inspect_fd = -1;
    loop->next_timer_id = 1;
    inspect_open(loop);
}

void kbit_loop_free(kbit_loop_t *loop) {
    if (!loop) return;
    inspect_close(loop);
    loop->fd_count = 0;
}

bool kbit_loop_watch_fd(kbit_loop_t *loop, int fd, short events, kbit_fd_cb cb, void *user) {
    if (!loop || fd < 0 || !cb) return false;
    for (int i = 0; i < loop->fd_count; i++) {
        if (loop->fds[i].fd == fd) {
            loop->fds[i].events = events;
            loop->fds[i].cb = cb;
            loop->fds[i].user = user;
            return true;
        }
    }
    if (loop->fd_count >= KBIT_LOOP_MAX_FDS) return false;
    loop->fds[loop->fd_count++] = (kbit_watch_fd_t){ fd, events, cb, user };
    return true;
}

void kbit_loop_unwatch_fd(kbit_loop_t *loop, int fd) {
    if (!loop || fd < 0) return;
    for (int i = 0; i < loop->fd_count; i++) {
        if (loop->fds[i].fd == fd) {
            loop->fds[i] = loop->fds[--loop->fd_count];
            return;
        }
    }
}

int kbit_loop_add_timer(kbit_loop_t *loop, int64_t delay_ms, int64_t interval_ms,
                        kbit_timer_cb cb, void *user) {
    if (!loop || !cb || delay_ms < 0) return -1;
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (!loop->timers[i].active) {
            int id = loop->next_timer_id++;
            loop->timers[i] = (kbit_timer_t){
                .id = id,
                .due_ms = kbit_now_ms() + delay_ms,
                .interval_ms = interval_ms > 0 ? interval_ms : 0,
                .cb = cb,
                .user = user,
                .active = true
            };
            return id;
        }
    }
    return -1;
}

void kbit_loop_cancel_timer(kbit_loop_t *loop, int timer_id) {
    if (!loop || timer_id <= 0) return;
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (loop->timers[i].active && loop->timers[i].id == timer_id) {
            loop->timers[i].active = false;
            return;
        }
    }
}

void kbit_loop_set_sigchld(kbit_loop_t *loop, kbit_sigchld_cb cb, void *user) {
    if (!loop) return;
    loop->sigchld_cb = cb;
    loop->sigchld_user = user;
}

void kbit_loop_set_ui(kbit_loop_t *loop, kbit_ui_t *ui, kbit_draw_cb draw_cb, void *draw_user) {
    if (!loop) return;
    loop->ui = ui;
    loop->draw_cb = draw_cb;
    loop->draw_user = draw_user;
}

void kbit_loop_mark_dirty(kbit_loop_t *loop) {
    if (loop) loop->dirty = true;
}

void kbit_loop_quit(kbit_loop_t *loop) {
    if (loop) loop->running = false;
}

bool kbit_loop_running(const kbit_loop_t *loop) {
    return loop && loop->running && !g_quit_flag;
}

static void render_ui_frame(kbit_loop_t *loop) {
    if (!loop->wl || !loop->ui || !loop->draw_cb) return;
    int pw = 0, ph = 0, stride = 0, ui_scale = 1;
    uint32_t *px = kbit_wl_begin_frame(loop->wl, &pw, &ph, &stride, &ui_scale);
    if (!px) return;
    kbit_canvas_t c = kbit_canvas_make(px, pw, ph, stride, ui_scale);
    kbit_ui_begin(loop->ui, c, kbit_now_ms());
    loop->draw_cb(loop->ui, loop->draw_user);
    kbit_ui_end(loop->ui);
    kbit_wl_set_cursor(loop->wl, kbit_ui_cursor(loop->ui));
    (void)kbit_wl_end_frame(loop->wl);
    loop->dirty = kbit_ui_wants_redraw(loop->ui);
}

static int compute_timeout(const kbit_loop_t *loop, int max_timeout_ms) {
    int timeout = max_timeout_ms;
    int64_t now = kbit_now_ms();

    if (loop->wl) {
        int rep = kbit_wl_repeat_timeout_ms(loop->wl);
        if (rep >= 0 && (timeout < 0 || rep < timeout)) timeout = rep;
    }
    if (loop->ui) {
        int64_t ut = kbit_ui_next_timer_ms(loop->ui);
        if (ut >= 0) {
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
    return timeout;
}

static void fire_timers(kbit_loop_t *loop) {
    int64_t now = kbit_now_ms();
    if (loop->ui && loop->ui->toast_msg[0] &&
        loop->ui->toast_until_ms > 0 && now >= loop->ui->toast_until_ms) {
        loop->dirty = true;
    }
    for (int i = 0; i < KBIT_LOOP_MAX_TIMERS; i++) {
        if (!loop->timers[i].active) continue;
        if (now >= loop->timers[i].due_ms) {
            int tid = loop->timers[i].id;
            kbit_timer_cb cb = loop->timers[i].cb;
            void *ud = loop->timers[i].user;
            if (loop->timers[i].interval_ms > 0) {
                loop->timers[i].due_ms = now + loop->timers[i].interval_ms;
            } else {
                loop->timers[i].active = false;
            }
            if (cb) cb(tid, ud);
        }
    }
}

int kbit_loop_step(kbit_loop_t *loop, int max_timeout_ms) {
    if (!loop || !loop->running || g_quit_flag) return 0;

    if (g_sigchld_flag) {
        g_sigchld_flag = 0;
        if (loop->sigchld_cb) loop->sigchld_cb(loop->sigchld_user);
    }

    if (loop->wl && loop->ui && loop->draw_cb &&
        (loop->dirty || kbit_ui_wants_redraw(loop->ui)) &&
        kbit_wl_can_draw(loop->wl)) {
        render_ui_frame(loop);
    }

    if (loop->wl) {
        if (!kbit_wl_prepare_read(loop->wl)) {
            loop->running = false;
            return -1;
        }
        /* Re-check dirty after prepare_read (dispatched queued events may have marked dirty) */
        if (loop->ui && loop->draw_cb &&
            (loop->dirty || kbit_ui_wants_redraw(loop->ui)) &&
            kbit_wl_can_draw(loop->wl)) {
            if (!kbit_wl_finish_read(loop->wl, false, false)) {
                loop->running = false;
                return -1;
            }
            return 1;
        }
    }

    struct pollfd pfds[KBIT_LOOP_MAX_FDS + 2];
    int nfds = 0;
    int wl_idx = -1;
    int insp_idx = -1;

    if (loop->wl) {
        wl_idx = nfds++;
        pfds[wl_idx].fd = kbit_wl_fd(loop->wl);
        pfds[wl_idx].events = (short)(POLLIN | (kbit_wl_needs_flush(loop->wl) ? POLLOUT : 0));
        pfds[wl_idx].revents = 0;
    }
    if (loop->inspect_fd >= 0) {
        insp_idx = nfds++;
        pfds[insp_idx].fd = loop->inspect_fd;
        pfds[insp_idx].events = POLLIN;
        pfds[insp_idx].revents = 0;
    }

    /* Snapshot watched fds in case callbacks modify loop->fds */
    kbit_watch_fd_t snap[KBIT_LOOP_MAX_FDS];
    int snap_n = loop->fd_count;
    if (snap_n > 0) memcpy(snap, loop->fds, (size_t)snap_n * sizeof(snap[0]));
    int custom_base = nfds;
    for (int i = 0; i < snap_n; i++) {
        pfds[nfds].fd = snap[i].fd;
        pfds[nfds].events = snap[i].events;
        pfds[nfds].revents = 0;
        nfds++;
    }

    int timeout = compute_timeout(loop, max_timeout_ms);
    int pr = poll(pfds, (nfds_t)nfds, timeout);
    if (pr < 0) {
        if (loop->wl) (void)kbit_wl_finish_read(loop->wl, false, false);
        if (errno == EINTR) {
            if (g_sigchld_flag) {
                g_sigchld_flag = 0;
                if (loop->sigchld_cb) loop->sigchld_cb(loop->sigchld_user);
            }
            return g_quit_flag ? 0 : 1;
        }
        loop->running = false;
        return -1;
    }

    if (loop->wl) {
        bool rd = (pr > 0 && wl_idx >= 0 && (pfds[wl_idx].revents & (POLLIN | POLLHUP | POLLERR)));
        bool wr = (pr > 0 && wl_idx >= 0 && (pfds[wl_idx].revents & POLLOUT));
        if (!kbit_wl_finish_read(loop->wl, rd, wr)) {
            loop->running = false;
            return -1;
        }
        kbit_wl_repeat_tick(loop->wl);
    }

    if (pr > 0 && insp_idx >= 0 && (pfds[insp_idx].revents & POLLIN)) {
        for (;;) {
            int cfd = accept4(loop->inspect_fd, NULL, NULL, SOCK_CLOEXEC);
            if (cfd < 0) {
                if (errno == EINTR) continue;
                break;
            }
            handle_inspect_client(loop, cfd);
        }
    }

    if (pr > 0) {
        for (int i = 0; i < snap_n; i++) {
            short rev = pfds[custom_base + i].revents;
            if (rev && snap[i].cb) {
                snap[i].cb(snap[i].fd, rev, snap[i].user);
            }
        }
    }

    if (g_sigchld_flag) {
        g_sigchld_flag = 0;
        if (loop->sigchld_cb) loop->sigchld_cb(loop->sigchld_user);
    }

    fire_timers(loop);
    return loop->running && !g_quit_flag ? 1 : 0;
}

int kbit_loop_run(kbit_loop_t *loop) {
    if (!loop) return -1;
    g_quit_flag = 0;
    g_sigchld_flag = 0;

    struct sigaction sa_term, sa_chld, old_term, old_int, old_chld;
    memset(&sa_term, 0, sizeof(sa_term));
    sa_term.sa_handler = on_term_sig;
    sigemptyset(&sa_term.sa_mask);
    sigaction(SIGTERM, &sa_term, &old_term);
    sigaction(SIGINT, &sa_term, &old_int);

    memset(&sa_chld, 0, sizeof(sa_chld));
    sa_chld.sa_handler = on_chld_sig;
    sigemptyset(&sa_chld.sa_mask);
    sa_chld.sa_flags = SA_NOCLDSTOP;
    sigaction(SIGCHLD, &sa_chld, &old_chld);

    int rc = 0;
    while (loop->running && !g_quit_flag) {
        int s = kbit_loop_step(loop, -1);
        if (s < 0) {
            rc = -1;
            break;
        }
        if (s == 0) break;
    }

    sigaction(SIGTERM, &old_term, NULL);
    sigaction(SIGINT, &old_int, NULL);
    sigaction(SIGCHLD, &old_chld, NULL);
    return rc;
}
