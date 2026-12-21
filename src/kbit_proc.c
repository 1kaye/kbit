#include "kbit.h"

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define KBIT_PROC_TRACK_MAX 32
static struct { const kbit_proc_t *owner; pid_t pid; int fd; } g_procs[KBIT_PROC_TRACK_MAX];

static pid_t waitpid_eintr(pid_t pid, int *st, int opt) {
    pid_t r;
    do { r = waitpid(pid, st, opt); } while (r < 0 && errno == EINTR);
    return r;
}

static int kill_and_reap(pid_t pid, int grace_ms) {
    (void)kill(-pid, SIGTERM);
    int st = 0;
    bool reaped = false;
    int64_t steps = grace_ms > 0 ? ((int64_t)grace_ms + 4) / 5 : 0;
    struct timespec ts = { .tv_sec = 0, .tv_nsec = 5000000L };
    for (int64_t i = 0; i < steps; i++) {
        pid_t r = waitpid_eintr(pid, &st, WNOHANG);
        if (r == pid || (r < 0 && errno == ECHILD)) { reaped = true; break; }
        nanosleep(&ts, NULL);
    }
    if (!reaped) { (void)kill(-pid, SIGKILL); (void)waitpid_eintr(pid, &st, 0); }
    return st;
}

static void track_clear(const kbit_proc_t *p, pid_t pid, int fd, bool clr_pid, bool clr_fd) {
    for (int i = 0; i < KBIT_PROC_TRACK_MAX; i++) {
        if (!g_procs[i].owner) continue;
        if (g_procs[i].owner != p && !(pid > 0 && g_procs[i].pid == pid) &&
            !(fd >= 0 && g_procs[i].fd == fd)) continue;
        if (clr_pid) g_procs[i].pid = -1;
        if (clr_fd) g_procs[i].fd = -1;
        if (g_procs[i].pid <= 0 && g_procs[i].fd < 0) g_procs[i].owner = NULL;
    }
}

void kbit_proc_init(kbit_proc_t *p) {
    if (!p) return;
    *p = (kbit_proc_t){ .pid = -1, .pipe_fd = -1 };
}

bool kbit_proc_spawn(kbit_proc_t *p, char *const argv[], bool merge_stderr, const char *cwd) {
    if (!p || !argv || !argv[0]) return false;
    for (int i = 0; i < KBIT_PROC_TRACK_MAX; i++) {
        if (g_procs[i].owner != p) continue;
        if (g_procs[i].fd >= 0) close(g_procs[i].fd);
        if (g_procs[i].pid > 0) (void)kill_and_reap(g_procs[i].pid, 0);
        g_procs[i].owner = NULL; g_procs[i].pid = -1; g_procs[i].fd = -1;
    }
    kbit_proc_init(p);

    int pfd[2];
    if (pipe2(pfd, O_CLOEXEC | O_NONBLOCK) != 0) return false;
    pid_t pid = fork();
    if (pid < 0) { close(pfd[0]); close(pfd[1]); return false; }

    if (pid == 0) {
        setsid();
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
        int dn = open("/dev/null", O_RDWR);
        if (dn >= 0) {
            if (dn != STDIN_FILENO) (void)dup2(dn, STDIN_FILENO);
            if (!merge_stderr && dn != STDERR_FILENO) (void)dup2(dn, STDERR_FILENO);
            if (dn > 2) close(dn);
        }
        if (dup2(wfd, STDOUT_FILENO) < 0) _exit(126);
        if (merge_stderr && dup2(wfd, STDERR_FILENO) < 0) _exit(126);
        close(wfd);
        if (cwd && *cwd && chdir(cwd) != 0) _exit(126);
        execvp(argv[0], argv);
        _exit(127);
    }

    close(pfd[1]);
    p->pid = pid;
    p->pipe_fd = pfd[0];
    for (int i = 0; i < KBIT_PROC_TRACK_MAX; i++) {
        if (!g_procs[i].owner) { g_procs[i].owner = p; g_procs[i].pid = pid; g_procs[i].fd = pfd[0]; break; }
    }
    return true;
}

ssize_t kbit_proc_read(kbit_proc_t *p, char *buf, size_t cap) {
    if (!p || p->pipe_fd < 0 || !buf || cap == 0) return 0;
    ssize_t n;
    do { n = read(p->pipe_fd, buf, cap); } while (n < 0 && errno == EINTR);
    if (n > 0) return n;
    if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return -1;
    int fd = p->pipe_fd;
    close(fd);
    p->pipe_fd = -1;
    track_clear(p, -1, fd, false, true);
    return n == 0 ? 0 : -2;
}

bool kbit_proc_poll_exit(kbit_proc_t *p) {
    if (!p || p->exited) return true;
    if (p->pid <= 0) { p->exited = true; return true; }
    int st = 0;
    pid_t pid = p->pid, r = waitpid_eintr(pid, &st, WNOHANG);
    if (r == pid || (r < 0 && errno == ECHILD)) {
        p->exited = true;
        if (r == pid) p->exit_status = st;
        p->pid = -1;
        track_clear(p, pid, -1, true, false);
        return true;
    }
    return false;
}

void kbit_proc_kill(kbit_proc_t *p, int grace_ms) {
    if (!p) return;
    int fd = p->pipe_fd;
    if (fd >= 0) { close(fd); p->pipe_fd = -1; }
    pid_t pid = p->pid;
    if (pid > 0) { p->exit_status = kill_and_reap(pid, grace_ms); p->pid = -1; }
    p->exited = true;
    track_clear(p, pid, fd, true, true);
}
