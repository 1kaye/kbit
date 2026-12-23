use std::os::fd::RawFd;
use std::path::Path;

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
        let _ = (argv, merge_stderr, cwd);
        false
    }

    pub fn read(&mut self, buf: &mut [u8]) -> isize {
        let _ = buf;
        -1
    }

    pub fn poll_exit(&mut self) -> bool {
        false
    }

    pub fn kill(&mut self, grace_ms: i32) {
        let _ = grace_ms;
    }
}
