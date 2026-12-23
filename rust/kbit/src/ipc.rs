use crate::sys;
use kbit_core::{IPC_BUF_SIZE, IPC_MAX_CLIENTS};
use std::env;
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};

pub struct IpcClient {
    pub fd: RawFd,
    pub buf: Vec<u8>,
}

impl Default for IpcClient {
    fn default() -> Self {
        Self {
            fd: -1,
            buf: Vec::with_capacity(IPC_BUF_SIZE),
        }
    }
}

impl Drop for IpcClient {
    fn drop(&mut self) {
        self.close();
    }
}

impl IpcClient {
    fn close(&mut self) {
        if self.fd >= 0 {
            sys::close_raw_fd(self.fd);
            self.fd = -1;
        }
        self.buf.clear();
    }

    fn dispatch_lines<F>(&mut self, flush_tail: bool, cb: &mut F)
    where
        F: FnMut(&str),
    {
        let mut start = 0usize;
        let len = self.buf.len();
        for i in 0..len {
            if self.buf[i] != b'\n' {
                continue;
            }
            let end = if i > start && self.buf[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            if end > start {
                let line = String::from_utf8_lossy(&self.buf[start..end]);
                cb(&line);
            }
            start = i + 1;
        }
        if start > 0 {
            self.buf.drain(..start);
        }
        if flush_tail && !self.buf.is_empty() {
            let end = if *self.buf.last().unwrap_or(&0) == b'\r' {
                self.buf.len() - 1
            } else {
                self.buf.len()
            };
            if end > 0 {
                let line = String::from_utf8_lossy(&self.buf[..end]);
                cb(&line);
            }
            self.buf.clear();
        }
    }
}

pub struct IpcServer {
    pub listen_fd: RawFd,
    pub sock_path: PathBuf,
    pub clients: [IpcClient; IPC_MAX_CLIENTS],
}

impl Default for IpcServer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.close();
    }
}

fn send_all(fd: RawFd, data: &[u8]) -> bool {
    let mut sent = 0usize;
    while sent < data.len() {
        let n = sys::send_nosigpipe(fd, &data[sent..]);
        if n > 0 {
            sent += n as usize;
        } else if n < 0 && sys::last_errno() == sys::EINTR {
            continue;
        } else {
            return false;
        }
    }
    true
}

impl IpcServer {
    pub fn new() -> Self {
        Self {
            listen_fd: -1,
            sock_path: PathBuf::new(),
            clients: core::array::from_fn(|_| IpcClient::default()),
        }
    }

    pub fn reset(&mut self) {
        self.close();
    }

    pub fn init(&mut self, sock_path: &Path) -> bool {
        let Some(c_path) = sys::path_to_cstring(sock_path) else {
            return false;
        };
        if sys::make_unix_addr(&c_path).is_none() {
            return false;
        }
        self.close();
        let Some(fd) = sys::unix_listen(&c_path, 8) else {
            return false;
        };
        self.listen_fd = fd.into_raw();
        self.sock_path = sock_path.to_path_buf();
        true
    }

    pub fn close(&mut self) {
        for c in &mut self.clients {
            c.close();
        }
        if self.listen_fd >= 0 {
            sys::close_raw_fd(self.listen_fd);
            self.listen_fd = -1;
        }
        if !self.sock_path.as_os_str().is_empty() {
            if let Some(c_path) = sys::path_to_cstring(&self.sock_path) {
                sys::unlink_cstr(&c_path);
            }
            self.sock_path.clear();
        }
    }

    pub fn accept(&mut self) {
        if self.listen_fd < 0 {
            return;
        }
        loop {
            match sys::unix_accept_nonblock(self.listen_fd) {
                Ok(cfd) => {
                    if let Some(slot) = self.clients.iter_mut().find(|c| c.fd < 0) {
                        slot.fd = cfd.into_raw();
                        slot.buf.clear();
                    }
                }
                Err(err) if err == sys::EINTR => continue,
                Err(_) => break,
            }
        }
    }

    pub fn read_client<F>(&mut self, slot: usize, mut cb: F)
    where
        F: FnMut(&str),
    {
        let Some(c) = self.clients.get_mut(slot) else {
            return;
        };
        if c.fd < 0 {
            return;
        }
        let mut tmp = [0u8; 4096];
        loop {
            if c.buf.len() + 1 >= IPC_BUF_SIZE {
                c.close();
                return;
            }
            let max_take = (IPC_BUF_SIZE - 1 - c.buf.len()).min(tmp.len());
            let n = sys::read_fd(c.fd, &mut tmp[..max_take]);
            if n > 0 {
                c.buf.extend_from_slice(&tmp[..n as usize]);
                c.dispatch_lines(false, &mut cb);
                continue;
            }
            if n == 0 {
                c.dispatch_lines(true, &mut cb);
                c.close();
                return;
            }
            let err = sys::last_errno();
            if err == sys::EINTR {
                continue;
            }
            if err == sys::EAGAIN || err == sys::EWOULDBLOCK {
                return;
            }
            c.close();
            return;
        }
    }
}

pub fn socket_path(app_name: &str, per_pid: bool) -> Option<PathBuf> {
    if app_name.is_empty() {
        return None;
    }
    let path = match env::var("XDG_RUNTIME_DIR") {
        Ok(rt) if !rt.is_empty() => {
            if per_pid {
                format!("{rt}/{app_name}-{}.sock", sys::pid())
            } else {
                format!("{rt}/{app_name}.sock")
            }
        }
        _ => {
            if per_pid {
                format!("/tmp/{app_name}-{}-{}.sock", sys::uid(), sys::pid())
            } else {
                format!("/tmp/{app_name}-{}.sock", sys::uid())
            }
        }
    };
    if path.len() >= 108 {
        return None;
    }
    Some(PathBuf::from(path))
}

pub fn send_line(sock_path: &Path, line: &str) -> bool {
    if line.is_empty() {
        return false;
    }
    let Some(c_path) = sys::path_to_cstring(sock_path) else {
        return false;
    };
    let Some(fd) = sys::unix_connect(&c_path) else {
        return false;
    };
    let bytes = line.as_bytes();
    send_all(fd.raw(), bytes) && (bytes.ends_with(b"\n") || send_all(fd.raw(), b"\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn ipc_roundtrip_and_permissions() {
        let spath = PathBuf::from(format!("/tmp/kbit-rs-ipc-{}.sock", sys::pid()));
        let mut srv = IpcServer::new();
        assert!(srv.init(&spath));

        let meta = std::fs::metadata(&spath).expect("socket metadata");
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);

        assert!(send_line(&spath, "PING hello world"));
        srv.accept();

        let mut received = String::new();
        for i in 0..IPC_MAX_CLIENTS {
            if srv.clients[i].fd >= 0 {
                srv.read_client(i, |line| {
                    received = line.to_string();
                });
            }
        }
        assert_eq!(received, "PING hello world");

        srv.close();
        assert!(std::fs::metadata(&spath).is_err());
    }

    #[test]
    fn ipc_socket_path_valid() {
        assert!(socket_path("", false).is_none());
        let p = socket_path("kbit-test", true).expect("socket path");
        assert!(p.to_string_lossy().ends_with(".sock"));
    }
}
