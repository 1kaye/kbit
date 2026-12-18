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

static pid_t waitpid_eintr(pid_t pid, int *wstatus, int options) {
    pid_t r;
    do {
        r = waitpid(pid, wstatus, options);
    } while (r < 0 && errno == EINTR);
    return r;
}

void kbit_proc_init(kbit_proc_t *p) {
    if (!p) return;
    p->pid = -1;
    p->pipe_fd = -1;
    p->exited = false;
    p->exit_status = 0;
}

bool kbit_proc_spawn(kbit_proc_t *p, char *const argv[], bool merge_stderr, const char *cwd) {
    if (!p || !argv || !argv[0]) return false;
    kbit_proc_init(p);

    int pfd[2];
    if (pipe2(pfd, O_CLOEXEC | O_NONBLOCK) != 0) return false;

    pid_t pid = fork();
    if (pid < 0) {
        close(pfd[0]);
        close(pfd[1]);
        return false;
    }

    if (pid == 0) {
        setsid();
        prctl(PR_SET_PDEATHSIG, SIGTERM);
        signal(SIGCHLD, SIG_DFL);
        signal(SIGPIPE, SIG_DFL);
        signal(SIGINT, SIG_DFL);
        signal(SIGTERM, SIG_DFL);

        close(pfd[0]);
        /* Make write end blocking for child stdout/stderr */
        int fl = fcntl(pfd[1], F_GETFL, 0);
        if (fl >= 0) (void)fcntl(pfd[1], F_SETFL, fl & ~O_NONBLOCK);

        int devnull = open("/dev/null", O_RDWR);
        if (devnull >= 0) {
            (void)dup2(devnull, STDIN_FILENO);
            if (!merge_stderr) (void)dup2(devnull, STDERR_FILENO);
            if (devnull > 2) close(devnull);
        }
        (void)dup2(pfd[1], STDOUT_FILENO);
        if (merge_stderr) (void)dup2(pfd[1], STDERR_FILENO);
        if (pfd[1] > 2) close(pfd[1]);

        if (cwd && *cwd) {
            if (chdir(cwd) != 0) _exit(126);
        }

        execvp(argv[0], argv);
        _exit(127);
    }

    close(pfd[1]);
    p->pid = pid;
    p->pipe_fd = pfd[0];
    return true;
}

ssize_t kbit_proc_read(kbit_proc_t *p, char *buf, size_t cap) {
    if (!p || p->pipe_fd < 0 || !buf || cap == 0) return 0;
    ssize_t n;
    do {
        n = read(p->pipe_fd, buf, cap);
    } while (n < 0 && errno == EINTR);
    if (n > 0) return n;
    if (n == 0) {
        close(p->pipe_fd);
        p->pipe_fd = -1;
        return 0;
    }
    if (errno == EAGAIN || errno == EWOULDBLOCK) return -1;
    close(p->pipe_fd);
    p->pipe_fd = -1;
    return -2;
}

bool kbit_proc_poll_exit(kbit_proc_t *p) {
    if (!p) return true;
    if (p->exited) return true;
    if (p->pid <= 0) {
        p->exited = true;
        return true;
    }
    int st = 0;
    pid_t r = waitpid_eintr(p->pid, &st, WNOHANG);
    if (r == p->pid) {
        p->exited = true;
        p->exit_status = st;
        p->pid = -1;
        return true;
    }
    if (r < 0 && errno == ECHILD) {
        p->exited = true;
        p->pid = -1;
        return true;
    }
    return false;
}

void kbit_proc_kill(kbit_proc_t *p, int grace_ms) {
    if (!p) return;
    if (p->pipe_fd >= 0) {
        close(p->pipe_fd);
        p->pipe_fd = -1;
    }
    if (p->pid <= 0) {
        p->exited = true;
        return;
    }

    pid_t pid = p->pid;
    (void)kill(-pid, SIGTERM);

    int st = 0;
    bool reaped = false;
    int steps = grace_ms > 0 ? (grace_ms + 4) / 5 : 0;
    struct timespec ts = { .tv_sec = 0, .tv_nsec = 5000000L };
    for (int i = 0; i < steps; i++) {
        pid_t r = waitpid_eintr(pid, &st, WNOHANG);
        if (r == pid || (r < 0 && errno == ECHILD)) {
            reaped = true;
            break;
        }
        nanosleep(&ts, NULL);
    }

    if (!reaped) {
        (void)kill(-pid, SIGKILL);
        (void)waitpid_eintr(pid, &st, 0);
    }
    p->pid = -1;
    p->exited = true;
    p->exit_status = st;
}
