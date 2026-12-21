#include "kbit.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

static bool make_sockaddr(const char *path, struct sockaddr_un *addr) {
    if (!path || !*path || strlen(path) >= sizeof(addr->sun_path)) return false;
    memset(addr, 0, sizeof(*addr));
    addr->sun_family = AF_UNIX;
    snprintf(addr->sun_path, sizeof(addr->sun_path), "%s", path);
    return true;
}

static void close_client(kbit_ipc_client_t *c) {
    if (c->fd >= 0) { close(c->fd); c->fd = -1; }
    c->len = 0;
}

static bool send_all(int fd, const char *data, size_t len) {
    for (size_t sent = 0; sent < len; ) {
        ssize_t n = send(fd, data + sent, len - sent, MSG_NOSIGNAL);
        if (n > 0) sent += (size_t)n;
        else if (n < 0 && errno == EINTR) continue;
        else return false;
    }
    return true;
}

bool kbit_ipc_socket_path(const char *app_name, bool per_pid, char *buf, size_t cap) {
    if (!app_name || !*app_name || !buf || cap == 0) return false;
    const char *rt = getenv("XDG_RUNTIME_DIR");
    int n = (rt && *rt)
        ? (per_pid ? snprintf(buf, cap, "%s/%s-%d.sock", rt, app_name, (int)getpid())
                   : snprintf(buf, cap, "%s/%s.sock", rt, app_name))
        : (per_pid ? snprintf(buf, cap, "/tmp/%s-%lu-%d.sock", app_name, (unsigned long)getuid(), (int)getpid())
                   : snprintf(buf, cap, "/tmp/%s-%lu.sock", app_name, (unsigned long)getuid()));
    return n > 0 && (size_t)n < cap;
}

void kbit_ipc_server_reset(kbit_ipc_server_t *srv) {
    if (!srv) return;
    memset(srv, 0, sizeof(*srv));
    srv->listen_fd = -1;
    for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) srv->clients[i].fd = -1;
}

bool kbit_ipc_server_init(kbit_ipc_server_t *srv, const char *sock_path) {
    struct sockaddr_un addr;
    if (!srv || !make_sockaddr(sock_path, &addr)) return false;
    kbit_ipc_server_reset(srv);

    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) return false;
    unlink(sock_path);
    mode_t old_um = umask(0177);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old_um);
    if (rc != 0 || listen(fd, 8) != 0) { close(fd); unlink(sock_path); return false; }
    (void)chmod(sock_path, 0600);
    srv->listen_fd = fd;
    snprintf(srv->sock_path, sizeof(srv->sock_path), "%s", sock_path);
    return true;
}

void kbit_ipc_server_close(kbit_ipc_server_t *srv) {
    if (!srv) return;
    for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) close_client(&srv->clients[i]);
    if (srv->listen_fd >= 0) { close(srv->listen_fd); srv->listen_fd = -1; }
    if (srv->sock_path[0]) { unlink(srv->sock_path); srv->sock_path[0] = '\0'; }
}

void kbit_ipc_server_accept(kbit_ipc_server_t *srv) {
    if (!srv || srv->listen_fd < 0) return;
    for (;;) {
        int cfd = accept4(srv->listen_fd, NULL, NULL, SOCK_NONBLOCK | SOCK_CLOEXEC);
        if (cfd < 0) { if (errno == EINTR) continue; break; }
        int slot = -1;
        for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) {
            if (srv->clients[i].fd < 0) { slot = i; break; }
        }
        if (slot < 0) close(cfd);
        else { srv->clients[slot].fd = cfd; srv->clients[slot].len = 0; }
    }
}

static void dispatch_lines(kbit_ipc_client_t *c, bool flush_tail,
                           kbit_ipc_line_cb cb, void *user) {
    size_t start = 0;
    for (size_t i = 0; i < c->len; i++) {
        if (c->buf[i] != '\n') continue;
        size_t end = (i > start && c->buf[i - 1] == '\r') ? i - 1 : i;
        c->buf[end] = '\0';
        if (cb && end > start) cb(c->buf + start, user);
        start = i + 1;
    }
    if (start > 0) {
        c->len -= start;
        if (c->len > 0) memmove(c->buf, c->buf + start, c->len);
    }
    if (flush_tail && c->len > 0) {
        size_t end = c->buf[c->len - 1] == '\r' ? c->len - 1 : c->len;
        c->buf[end] = '\0';
        if (cb && end > 0) cb(c->buf, user);
        c->len = 0;
    }
}

void kbit_ipc_server_read_client(kbit_ipc_server_t *srv, int slot,
                                 kbit_ipc_line_cb cb, void *user) {
    if (!srv || slot < 0 || slot >= KBIT_IPC_MAX_CLIENTS) return;
    kbit_ipc_client_t *c = &srv->clients[slot];
    if (c->fd < 0) return;
    for (;;) {
        if (c->len + 1 >= sizeof(c->buf)) { close_client(c); return; }
        ssize_t n = read(c->fd, c->buf + c->len, sizeof(c->buf) - 1 - c->len);
        if (n > 0) { c->len += (size_t)n; dispatch_lines(c, false, cb, user); continue; }
        if (n == 0) { dispatch_lines(c, true, cb, user); close_client(c); return; }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) return;
        close_client(c);
        return;
    }
}

bool kbit_ipc_send_line(const char *sock_path, const char *line, size_t len) {
    struct sockaddr_un addr;
    if (!line || len == 0 || !make_sockaddr(sock_path, &addr)) return false;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return false;
    int rc;
    do { rc = connect(fd, (struct sockaddr *)&addr, sizeof(addr)); } while (rc != 0 && errno == EINTR);
    if (rc != 0 && errno != EISCONN) { close(fd); return false; }
    bool ok = send_all(fd, line, len) && (line[len - 1] == '\n' || send_all(fd, "\n", 1));
    close(fd);
    return ok;
}
