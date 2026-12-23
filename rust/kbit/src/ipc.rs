use kbit_core::{IPC_BUF_SIZE, IPC_MAX_CLIENTS};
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
        let _ = sock_path;
        false
    }

    pub fn close(&mut self) {}

    pub fn accept(&mut self) {}

    pub fn read_client<F>(&mut self, slot: usize, cb: F)
    where
        F: FnMut(&str),
    {
        let _ = (slot, cb);
    }
}

pub fn socket_path(app_name: &str, per_pid: bool) -> Option<PathBuf> {
    let _ = (app_name, per_pid);
    None
}

pub fn send_line(sock_path: &Path, line: &str) -> bool {
    let _ = (sock_path, line);
    false
}
