use crate::sys;
use std::ffi::{CString, OsStr, c_char};
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

#[derive(Debug)]
pub struct Subprocess {
    pub pid: i32,
    pub pipe_fd: RawFd,
    pub exited: bool,
    pub exit_status: i32,
}

impl Default for Subprocess {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Subprocess {
    fn drop(&mut self) {
        if self.pid > 0 || self.pipe_fd >= 0 {
            self.kill(0);
        }
    }
}

fn kill_and_reap(pid: i32, grace_ms: i32) -> i32 {
    sys::kill_pid(-pid, sys::SIGTERM);
    sys::kill_pid(pid, sys::SIGTERM);
    let mut st = 0;
    let mut reaped = false;
    let steps: i64 = if grace_ms > 0 {
        ((grace_ms as i64) + 4) / 5
    } else {
        0
    };
    for _ in 0..steps {
        let (r, w) = sys::waitpid_eintr(pid, sys::WNOHANG);
        st = w;
        if r == pid || (r < 0 && sys::last_errno() == sys::ECHILD) {
            reaped = true;
            break;
        }
        sys::sleep_ms(5);
    }
    if !reaped {
        sys::kill_pid(-pid, sys::SIGKILL);
        sys::kill_pid(pid, sys::SIGKILL);
        let (_, w) = sys::waitpid_eintr(pid, 0);
        st = w;
    }
    st
}

impl Subprocess {
    pub const fn new() -> Self {
        Self {
            pid: -1,
            pipe_fd: -1,
            exited: false,
            exit_status: 0,
        }
    }

    pub fn spawn(&mut self, argv: &[&str], merge_stderr: bool, cwd: Option<&Path>) -> bool {
        let os_argv: Vec<&OsStr> = argv.iter().map(|&s| OsStr::new(s)).collect();
        self.spawn_os(&os_argv, merge_stderr, cwd)
    }

    pub fn spawn_os(&mut self, argv: &[&OsStr], merge_stderr: bool, cwd: Option<&Path>) -> bool {
        if argv.is_empty() || argv[0].is_empty() {
            return false;
        }

        if self.pipe_fd >= 0 {
            sys::close_raw_fd(self.pipe_fd);
            self.pipe_fd = -1;
        }
        if self.pid > 0 {
            let _ = kill_and_reap(self.pid, 0);
            self.pid = -1;
        }
        self.exited = false;
        self.exit_status = 0;

        let mut c_args = Vec::with_capacity(argv.len());
        for &arg in argv {
            let Ok(cs) = CString::new(arg.as_bytes()) else {
                return false;
            };
            c_args.push(cs);
        }
        let mut ptrs: Vec<*const c_char> = Vec::with_capacity(c_args.len() + 1);
        for cs in &c_args {
            ptrs.push(cs.as_ptr());
        }
        ptrs.push(ptr::null());

        let c_cwd = match cwd {
            Some(p) if !p.as_os_str().is_empty() => match sys::path_to_cstring(p) {
                Some(cs) => Some(cs),
                None => return false,
            },
            _ => None,
        };

        let Some((r_fd, w_fd)) = sys::pipe2_cloexec_nonblock() else {
            return false;
        };

        let pid = sys::fork_raw();
        if pid < 0 {
            return false;
        }

        if pid == 0 {
            sys::child_setup_session_and_signals(true);
            drop(r_fd);
            let wfd = sys::child_relocate_write_fd(w_fd.into_raw());
            sys::child_redirect_stdio(wfd, merge_stderr);
            if let Some(ref d) = c_cwd
                && !sys::child_chdir(d)
            {
                sys::child_exit(126);
            }
            sys::child_execvp(ptrs[0], ptrs.as_ptr());
            sys::child_exit(127);
        }

        drop(w_fd);
        self.pid = pid;
        self.pipe_fd = r_fd.into_raw();
        true
    }

    pub fn read(&mut self, buf: &mut [u8]) -> isize {
        if self.pipe_fd < 0 || buf.is_empty() {
            return 0;
        }
        loop {
            let n = sys::read_fd(self.pipe_fd, buf);
            if n > 0 {
                return n;
            }
            if n < 0 {
                let err = sys::last_errno();
                if err == sys::EINTR {
                    continue;
                }
                if err == sys::EAGAIN || err == sys::EWOULDBLOCK {
                    return -1;
                }
            }
            sys::close_raw_fd(self.pipe_fd);
            self.pipe_fd = -1;
            return if n == 0 { 0 } else { -2 };
        }
    }

    pub fn poll_exit(&mut self) -> bool {
        if self.exited {
            return true;
        }
        if self.pid <= 0 {
            self.exited = true;
            return true;
        }
        let pid = self.pid;
        let (r, st) = sys::waitpid_eintr(pid, sys::WNOHANG);
        if r == pid || (r < 0 && sys::last_errno() == sys::ECHILD) {
            self.exited = true;
            if r == pid {
                self.exit_status = st;
            }
            self.pid = -1;
            return true;
        }
        false
    }

    pub fn kill(&mut self, grace_ms: i32) {
        if self.pipe_fd >= 0 {
            sys::close_raw_fd(self.pipe_fd);
            self.pipe_fd = -1;
        }
        if self.pid > 0 {
            self.exit_status = kill_and_reap(self.pid, grace_ms);
            self.pid = -1;
        }
        self.exited = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_read_kill_and_respawn() {
        let mut p = Subprocess::new();
        assert!(p.spawn(&["/bin/echo", "kbit-proc-ok"], true, None));
        let mut out = Vec::new();
        let mut tmp = [0u8; 64];
        for _ in 0..80 {
            if p.pipe_fd < 0 {
                break;
            }
            let n = p.read(&mut tmp);
            if n > 0 {
                out.extend_from_slice(&tmp[..n as usize]);
            } else if n == 0 {
                break;
            } else {
                sys::sleep_ms(2);
            }
        }
        assert!(String::from_utf8_lossy(&out).contains("kbit-proc-ok"));
        p.kill(50);
        assert!(p.exited);

        assert!(p.spawn(&["/bin/sleep", "30"], true, None));
        assert!(p.pid > 0 && p.pipe_fd >= 0);
        assert!(p.spawn(&["/bin/echo", "respawn-ok"], true, None));
        out.clear();
        for _ in 0..80 {
            if p.pipe_fd < 0 {
                break;
            }
            let n = p.read(&mut tmp);
            if n > 0 {
                out.extend_from_slice(&tmp[..n as usize]);
            } else if n == 0 {
                break;
            } else {
                sys::sleep_ms(2);
            }
        }
        assert!(String::from_utf8_lossy(&out).contains("respawn-ok"));
        p.kill(i32::MAX);
        assert!(p.exited && p.pid < 0 && p.pipe_fd < 0);
    }

    #[test]
    fn spawn_with_stdio_closed_relocates_pipe() {
        let sub = sys::fork_raw();
        assert!(sub >= 0);
        if sub == 0 {
            sys::close_raw_fd(sys::STDIN_FILENO);
            sys::close_raw_fd(sys::STDOUT_FILENO);
            let mut pc = Subprocess::new();
            if !pc.spawn(&["/bin/echo", "fd1-closed-ok"], true, None) {
                sys::child_exit(10);
            }
            let mut out = Vec::new();
            let mut tmp = [0u8; 64];
            for _ in 0..80 {
                if pc.pipe_fd < 0 {
                    break;
                }
                let n = pc.read(&mut tmp);
                if n > 0 {
                    out.extend_from_slice(&tmp[..n as usize]);
                } else if n == 0 {
                    break;
                } else {
                    sys::sleep_ms(2);
                }
            }
            let ok = String::from_utf8_lossy(&out).contains("fd1-closed-ok");
            pc.kill(i32::MAX);
            sys::child_exit(if ok && pc.exited { 0 } else { 11 });
        }
        let (r, st) = sys::waitpid_eintr(sub, 0);
        assert_eq!(r, sub);
        assert_eq!(st, 0);
    }
}
