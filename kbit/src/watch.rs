use crate::sys;
use std::os::fd::RawFd;
use std::path::Path;

pub struct FileWatch {
    fd: Option<sys::OwnedFd>,
    wd: i32,
}

impl Default for FileWatch {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for FileWatch {
    fn drop(&mut self) {
        self.unwatch();
    }
}

impl FileWatch {
    pub fn new() -> Self {
        Self {
            fd: sys::inotify_create(),
            wd: -1,
        }
    }

    pub fn fd(&self) -> RawFd {
        self.fd.as_ref().map_or(-1, sys::OwnedFd::raw)
    }

    pub fn unwatch(&mut self) {
        if let Some(ref f) = self.fd
            && self.wd >= 0
        {
            sys::inotify_watch_rm(f.raw(), self.wd);
            self.wd = -1;
        }
    }

    pub fn watch(&mut self, path: &Path) -> bool {
        self.unwatch();
        let Some(ref f) = self.fd else {
            return false;
        };
        let Some(c_path) = sys::path_to_cstring(path) else {
            return false;
        };
        let wd = sys::inotify_watch_add(
            f.raw(),
            &c_path,
            sys::IN_CLOSE_WRITE | sys::IN_MOVE_SELF,
        );
        self.wd = wd;
        wd >= 0
    }

    pub fn drain(&mut self) -> bool {
        let Some(ref f) = self.fd else {
            return false;
        };
        let mut buf = [0u64; 128];
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), std::mem::size_of_val(&buf))
        };
        let hdr_sz = std::mem::size_of::<sys::InotifyEvent>();
        let mut changed = false;
        loop {
            let n = sys::read_fd(f.raw(), bytes);
            if n <= 0 {
                if n < 0 && sys::last_errno() == sys::EINTR {
                    continue;
                }
                break;
            }
            let total = n as usize;
            let mut off = 0usize;
            while off + hdr_sz <= total {
                let ev = unsafe {
                    std::ptr::read_unaligned(bytes.as_ptr().add(off).cast::<sys::InotifyEvent>())
                };
                if ev.wd == self.wd && (ev.mask & (sys::IN_CLOSE_WRITE | sys::IN_MOVE_SELF)) != 0 {
                    changed = true;
                }
                let step = hdr_sz.saturating_add(ev.len as usize);
                if step == 0 {
                    break;
                }
                off = off.saturating_add(step);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn file_watch_close_write_and_ignore() {
        let p = PathBuf::from(format!("/tmp/kbit-watch-test-{}.txt", sys::pid()));
        std::fs::write(&p, b"init").expect("write");
        let mut w = FileWatch::new();
        assert!(w.fd() >= 0);
        assert!(w.watch(&p));
        assert!(!w.drain());

        std::fs::write(&p, b"updated").expect("rewrite");
        assert!(w.drain());
        assert!(!w.drain());

        w.unwatch();
        assert!(!w.drain());
        let _ = std::fs::remove_file(&p);
    }
}
