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

bool kbit_ipc_socket_path(const char *app_name, bool per_pid, char *buf, size_t cap) {
    if (!app_name || !*app_name || !buf || cap == 0) return false;
    const char *rt = getenv("XDG_RUNTIME_DIR");
    int n;
    if (rt && *rt) {
        if (per_pid) {
            n = snprintf(buf, cap, "%s/%s-%d.sock", rt, app_name, (int)getpid());
        } else {
            n = snprintf(buf, cap, "%s/%s.sock", rt, app_name);
        }
    } else {
        if (per_pid) {
            n = snprintf(buf, cap, "/tmp/%s-%lu-%d.sock",
                         app_name, (unsigned long)getuid(), (int)getpid());
        } else {
            n = snprintf(buf, cap, "/tmp/%s-%lu.sock",
                         app_name, (unsigned long)getuid());
        }
    }
    return n > 0 && (size_t)n < cap;
}

void kbit_ipc_server_reset(kbit_ipc_server_t *srv) {
    if (!srv) return;
    memset(srv, 0, sizeof(*srv));
    srv->listen_fd = -1;
    for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) {
        srv->clients[i].fd = -1;
    }
}

bool kbit_ipc_server_init(kbit_ipc_server_t *srv, const char *sock_path) {
    if (!srv || !sock_path || !*sock_path) return false;
    kbit_ipc_server_reset(srv);

    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    if (strlen(sock_path) >= sizeof(addr.sun_path)) return false;
    snprintf(addr.sun_path, sizeof(addr.sun_path), "%s", sock_path);

    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (fd < 0) return false;

    unlink(sock_path);
    mode_t old_umask = umask(0177);
    int rc = bind(fd, (struct sockaddr *)&addr, sizeof(addr));
    umask(old_umask);
    if (rc != 0) {
        close(fd);
        return false;
    }
    (void)chmod(sock_path, 0600);

    if (listen(fd, 8) != 0) {
        close(fd);
        unlink(sock_path);
        return false;
    }

    srv->listen_fd = fd;
    snprintf(srv->sock_path, sizeof(srv->sock_path), "%s", sock_path);
    return true;
}

void kbit_ipc_server_close(kbit_ipc_server_t *srv) {
    if (!srv) return;
    for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) {
        if (srv->clients[i].fd >= 0) {
            close(srv->clients[i].fd);
            srv->clients[i].fd = -1;
            srv->clients[i].len = 0;
        }
    }
    if (srv->listen_fd >= 0) {
        close(srv->listen_fd);
        srv->listen_fd = -1;
    }
    if (srv->sock_path[0]) {
        unlink(srv->sock_path);
        srv->sock_path[0] = '\0';
    }
}

void kbit_ipc_server_accept(kbit_ipc_server_t *srv) {
    if (!srv || srv->listen_fd < 0) return;
    for (;;) {
        int cfd = accept4(srv->listen_fd, NULL, NULL, SOCK_NONBLOCK | SOCK_CLOEXEC);
        if (cfd < 0) {
            if (errno == EINTR) continue;
            break;
        }
        int slot = -1;
        for (int i = 0; i < KBIT_IPC_MAX_CLIENTS; i++) {
            if (srv->clients[i].fd < 0) {
                slot = i;
                break;
            }
        }
        if (slot < 0) {
            close(cfd);
        } else {
            srv->clients[slot].fd = cfd;
            srv->clients[slot].len = 0;
        }
    }
}

static void dispatch_lines(kbit_ipc_client_t *c, bool flush_tail,
                           kbit_ipc_line_cb cb, void *user) {
    size_t start = 0;
    for (size_t i = 0; i < c->len; i++) {
        if (c->buf[i] == '\n') {
            size_t end = i;
            if (end > start && c->buf[end - 1] == '\r') end--;
            c->buf[end] = '\0';
            if (cb && end > start) cb(c->buf + start, user);
            start = i + 1;
        }
    }
    if (start > 0) {
        size_t rem = c->len - start;
        if (rem > 0) memmove(c->buf, c->buf + start, rem);
        c->len = rem;
    }
    if (flush_tail && c->len > 0) {
        size_t end = c->len;
        if (c->buf[end - 1] == '\r') end--;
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
        if (c->len + 1 >= sizeof(c->buf)) {
            /* Overlong line without newline: drop client safely */
            close(c->fd);
            c->fd = -1;
            c->len = 0;
            return;
        }
        ssize_t n = read(c->fd, c->buf + c->len, sizeof(c->buf) - 1 - c->len);
        if (n > 0) {
            c->len += (size_t)n;
            dispatch_lines(c, false, cb, user);
            continue;
        }
        if (n == 0) {
            dispatch_lines(c, true, cb, user);
            close(c->fd);
            c->fd = -1;
            c->len = 0;
            return;
        }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) return;
        close(c->fd);
        c->fd = -1;
        c->len = 0;
        return;
    }
}

bool kbit_ipc_send_line(const char *sock_path, const char *line, size_t len) {
    if (!sock_path || !*sock_path || !line || len == 0) return false;
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    if (strlen(sock_path) >= sizeof(addr.sun_path)) return false;
    snprintf(addr.sun_path, sizeof(addr.sun_path), "%s", sock_path);

    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return false;
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        close(fd);
        return false;
    }

    size_t sent = 0;
    while (sent < len) {
        ssize_t n = send(fd, line + sent, len - sent, MSG_NOSIGNAL);
        if (n > 0) {
            sent += (size_t)n;
        } else if (n < 0 && errno == EINTR) {
            continue;
        } else {
            close(fd);
            return false;
        }
    }
    if (line[len - 1] != '\n') {
        const char nl = '\n';
        (void)send(fd, &nl, 1, MSG_NOSIGNAL);
    }
    close(fd);
    return true;
}
