use std::ffi::{CStr, CString, c_char, c_int, c_long, c_short, c_uint, c_ulong, c_void};
use std::os::fd::RawFd;
use std::path::Path;
use std::ptr::{self, NonNull};

pub const AF_UNIX: c_int = 1;
pub const SOCK_STREAM: c_int = 1;
pub const SOCK_NONBLOCK: c_int = 2048;
pub const SOCK_CLOEXEC: c_int = 524288;
pub const MSG_NOSIGNAL: c_int = 0x4000;

pub const O_RDWR: c_int = 2;
pub const O_NONBLOCK: c_int = 0x800;
pub const O_CLOEXEC: c_int = 0x80000;
pub const F_GETFL: c_int = 3;
pub const F_SETFL: c_int = 4;
pub const F_DUPFD_CLOEXEC: c_int = 1030;

pub const POLLIN: c_short = 0x1;
pub const POLLOUT: c_short = 0x4;
pub const POLLERR: c_short = 0x8;
pub const POLLHUP: c_short = 0x10;
pub const POLLNVAL: c_short = 0x20;

pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const MAP_SHARED: c_int = 1;
pub const MAP_PRIVATE: c_int = 2;
pub const MFD_CLOEXEC: c_uint = 1;

pub const IN_NONBLOCK: c_int = 0x800;
pub const IN_CLOEXEC: c_int = 0x80000;
pub const IN_CLOSE_WRITE: u32 = 0x0000_0008;
pub const IN_MOVE_SELF: u32 = 0x0000_0800;

pub const PR_SET_PDEATHSIG: c_int = 1;
pub const SIGINT: c_int = 2;
pub const SIGKILL: c_int = 9;
pub const SIGPIPE: c_int = 13;
pub const SIGTERM: c_int = 15;
pub const SIGCHLD: c_int = 17;
pub const SA_NOCLDSTOP: c_int = 1;
pub const WNOHANG: c_int = 1;

pub const EINTR: c_int = 4;
pub const ECHILD: c_int = 10;
pub const EAGAIN: c_int = 11;
pub const EWOULDBLOCK: c_int = 11;
pub const EISCONN: c_int = 106;

pub const CLOCK_MONOTONIC: c_int = 1;
pub const RTLD_LAZY: c_int = 1;
pub const RTLD_LOCAL: c_int = 0;

pub const STDIN_FILENO: RawFd = 0;
pub const STDOUT_FILENO: RawFd = 1;
pub const STDERR_FILENO: RawFd = 2;

pub const SIG_DFL: usize = 0;
pub const SIG_IGN: usize = 1;

const SYS_CLOSE_RANGE: c_long = 436;
const SC_OPEN_MAX: c_int = 4;
const MAX_CLOSE_FD_FALLBACK: c_int = 65536;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct InotifyEvent {
    pub wd: c_int,
    pub mask: u32,
    pub cookie: u32,
    pub len: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PollFd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Timespec {
    pub tv_sec: i64,
    pub tv_nsec: c_long,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SockAddrUn {
    pub sun_family: u16,
    pub sun_path: [c_char; 108],
}

impl Default for SockAddrUn {
    fn default() -> Self {
        Self {
            sun_family: 0,
            sun_path: [0; 108],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SigSet {
    pub val: [c_ulong; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SigAction {
    pub sa_handler: usize,
    pub sa_mask: SigSet,
    pub sa_flags: c_int,
    pub _pad: c_int,
    pub sa_restorer: Option<unsafe extern "C" fn()>,
}

unsafe extern "C" {
    fn __errno_location() -> *mut c_int;
    fn close(fd: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn send(fd: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize;
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
    fn dup2(oldfd: c_int, newfd: c_int) -> c_int;
    fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    fn bind(fd: c_int, addr: *const c_void, len: u32) -> c_int;
    fn listen(fd: c_int, backlog: c_int) -> c_int;
    fn accept4(fd: c_int, addr: *mut c_void, len: *mut u32, flags: c_int) -> c_int;
    fn connect(fd: c_int, addr: *const c_void, len: u32) -> c_int;
    fn unlink(path: *const c_char) -> c_int;
    fn umask(mask: u32) -> u32;
    fn chmod(path: *const c_char, mode: u32) -> c_int;
    fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
    fn ftruncate(fd: c_int, length: i64) -> c_int;
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, length: usize) -> c_int;
    fn fork() -> c_int;
    fn setsid() -> c_int;
    fn prctl(option: c_int, ...) -> c_int;
    fn chdir(path: *const c_char) -> c_int;
    fn execvp(file: *const c_char, argv: *const *const c_char) -> c_int;
    fn _exit(status: c_int) -> !;
    fn syscall(number: c_long, ...) -> c_long;
    fn sysconf(name: c_int) -> c_long;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn nanosleep(req: *const Timespec, rem: *mut Timespec) -> c_int;
    fn clock_gettime(clk_id: c_int, tp: *mut Timespec) -> c_int;
    fn getpid() -> c_int;
    fn getuid() -> u32;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn sigemptyset(set: *mut SigSet) -> c_int;
    fn sigaction(sig: c_int, act: *const SigAction, oldact: *mut SigAction) -> c_int;
    fn realpath(path: *const c_char, resolved: *mut c_char) -> *mut c_char;
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn inotify_init1(flags: c_int) -> c_int;
    fn inotify_add_watch(fd: c_int, pathname: *const c_char, mask: u32) -> c_int;
    fn inotify_rm_watch(fd: c_int, wd: c_int) -> c_int;
}

pub fn last_errno() -> c_int {
    unsafe { *__errno_location() }
}

pub fn pid() -> i32 {
    unsafe { getpid() }
}

pub fn uid() -> u32 {
    unsafe { getuid() }
}

pub fn now_mono_us() -> i64 {
    let mut ts = Timespec::default();
    let rc = unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
    if rc == 0 {
        ts.tv_sec.saturating_mul(1_000_000).saturating_add(ts.tv_nsec / 1000)
    } else {
        0
    }
}

pub fn now_mono_ms() -> i64 {
    let mut ts = Timespec::default();
    let rc = unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
    if rc == 0 {
        ts.tv_sec.saturating_mul(1000).saturating_add(ts.tv_nsec / 1_000_000)
    } else {
        0
    }
}

pub fn sleep_ms(ms: i64) {
    if ms <= 0 {
        return;
    }
    let ts = Timespec {
        tv_sec: ms / 1000,
        tv_nsec: (ms % 1000) * 1_000_000,
    };
    unsafe {
        let _ = nanosleep(&ts, ptr::null_mut());
    }
}

pub struct OwnedFd {
    fd: RawFd,
}

impl OwnedFd {
    pub fn from_raw(fd: RawFd) -> Option<Self> {
        if fd >= 0 {
            Some(Self { fd })
        } else {
            None
        }
    }

    #[inline(always)]
    pub fn raw(&self) -> RawFd {
        self.fd
    }

    pub fn into_raw(self) -> RawFd {
        let fd = self.fd;
        std::mem::forget(self);
        fd
    }
}

impl Drop for OwnedFd {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                close(self.fd);
            }
            self.fd = -1;
        }
    }
}

pub fn close_raw_fd(fd: RawFd) {
    if fd >= 0 {
        unsafe {
            close(fd);
        }
    }
}

pub fn pipe2_cloexec_nonblock() -> Option<(OwnedFd, OwnedFd)> {
    let mut fds = [-1i32; 2];
    let rc = unsafe { pipe2(fds.as_mut_ptr(), O_CLOEXEC | O_NONBLOCK) };
    if rc != 0 {
        return None;
    }
    Some((OwnedFd::from_raw(fds[0])?, OwnedFd::from_raw(fds[1])?))
}

pub fn read_fd(fd: RawFd, buf: &mut [u8]) -> isize {
    if fd < 0 || buf.is_empty() {
        return 0;
    }
    unsafe { read(fd, buf.as_mut_ptr().cast::<c_void>(), buf.len()) }
}

pub fn write_fd(fd: RawFd, buf: &[u8]) -> isize {
    if fd < 0 || buf.is_empty() {
        return 0;
    }
    unsafe { write(fd, buf.as_ptr().cast::<c_void>(), buf.len()) }
}

pub fn send_nosigpipe(fd: RawFd, buf: &[u8]) -> isize {
    if fd < 0 || buf.is_empty() {
        return 0;
    }
    unsafe { send(fd, buf.as_ptr().cast::<c_void>(), buf.len(), MSG_NOSIGNAL) }
}

pub fn poll_slice(fds: &mut [PollFd], timeout_ms: i32) -> c_int {
    unsafe { poll(fds.as_mut_ptr(), fds.len() as c_ulong, timeout_ms) }
}

pub fn poll_one(fd: RawFd, events: c_short, timeout_ms: i32) -> (c_int, c_short) {
    let mut pfd = PollFd {
        fd,
        events,
        revents: 0,
    };
    let rc = unsafe { poll(&mut pfd, 1, timeout_ms) };
    (rc, pfd.revents)
}

pub fn set_nonblock(fd: RawFd, enable: bool) {
    if fd < 0 {
        return;
    }
    unsafe {
        let fl = fcntl(fd, F_GETFL, 0);
        if fl >= 0 {
            let next = if enable { fl | O_NONBLOCK } else { fl & !O_NONBLOCK };
            let _ = fcntl(fd, F_SETFL, next);
        }
    }
}

pub fn path_to_cstring(path: &Path) -> Option<CString> {
    use std::os::unix::ffi::OsStrExt;
    CString::new(path.as_os_str().as_bytes()).ok()
}

pub fn make_unix_addr(path: &CStr) -> Option<SockAddrUn> {
    let bytes = path.to_bytes();
    if bytes.is_empty() || bytes.len() >= 108 {
        return None;
    }
    let mut addr = SockAddrUn {
        sun_family: AF_UNIX as u16,
        sun_path: [0; 108],
    };
    for (i, &b) in bytes.iter().enumerate() {
        addr.sun_path[i] = b as c_char;
    }
    Some(addr)
}

pub fn unix_listen(path: &CStr, backlog: i32) -> Option<OwnedFd> {
    let addr = make_unix_addr(path)?;
    let fd = OwnedFd::from_raw(unsafe {
        socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0)
    })?;
    unsafe {
        unlink(path.as_ptr());
        let old_um = umask(0o177);
        let rc = bind(
            fd.raw(),
            (&addr as *const SockAddrUn).cast::<c_void>(),
            std::mem::size_of::<SockAddrUn>() as u32,
        );
        umask(old_um);
        if rc != 0 || listen(fd.raw(), backlog) != 0 {
            unlink(path.as_ptr());
            return None;
        }
        let _ = chmod(path.as_ptr(), 0o600);
    }
    Some(fd)
}

pub fn unix_accept_nonblock(listen_fd: RawFd) -> Result<OwnedFd, c_int> {
    let cfd = unsafe {
        accept4(
            listen_fd,
            ptr::null_mut(),
            ptr::null_mut(),
            SOCK_NONBLOCK | SOCK_CLOEXEC,
        )
    };
    if cfd >= 0 {
        Ok(OwnedFd { fd: cfd })
    } else {
        Err(last_errno())
    }
}

pub fn unix_connect(path: &CStr) -> Option<OwnedFd> {
    let addr = make_unix_addr(path)?;
    let fd = OwnedFd::from_raw(unsafe { socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0) })?;
    loop {
        let rc = unsafe {
            connect(
                fd.raw(),
                (&addr as *const SockAddrUn).cast::<c_void>(),
                std::mem::size_of::<SockAddrUn>() as u32,
            )
        };
        if rc == 0 {
            return Some(fd);
        }
        let err = last_errno();
        if err == EINTR {
            continue;
        }
        if err == EISCONN {
            return Some(fd);
        }
        return None;
    }
}

pub fn unlink_cstr(path: &CStr) {
    unsafe {
        unlink(path.as_ptr());
    }
}

pub fn memfd_create_sized(name: &CStr, bytes: usize) -> Option<OwnedFd> {
    if bytes == 0 || bytes > i32::MAX as usize {
        return None;
    }
    let fd = OwnedFd::from_raw(unsafe { memfd_create(name.as_ptr(), MFD_CLOEXEC) })?;
    let rc = unsafe { ftruncate(fd.raw(), bytes as i64) };
    if rc != 0 {
        return None;
    }
    Some(fd)
}

pub struct ShmMap {
    ptr: NonNull<u32>,
    len_u32: usize,
    byte_len: usize,
}

impl ShmMap {
    pub fn map_rw(fd: RawFd, len_u32: usize) -> Option<Self> {
        let byte_len = len_u32.checked_mul(4)?;
        if byte_len == 0 || byte_len > i32::MAX as usize {
            return None;
        }
        let raw = unsafe {
            mmap(
                ptr::null_mut(),
                byte_len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                fd,
                0,
            )
        };
        if raw.is_null() || raw == (-1isize as *mut c_void) {
            return None;
        }
        if !(raw as usize).is_multiple_of(std::mem::align_of::<u32>()) {
            unsafe {
                munmap(raw, byte_len);
            }
            return None;
        }
        Some(Self {
            ptr: NonNull::new(raw.cast::<u32>())?,
            len_u32,
            byte_len,
        })
    }

    #[inline(always)]
    pub fn byte_len(&self) -> usize {
        self.byte_len
    }

    #[inline(always)]
    pub fn as_slice(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len_u32) }
    }

    #[inline(always)]
    pub fn as_mut_slice(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len_u32) }
    }

    #[inline(always)]
    pub fn as_bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr().cast::<u8>(), self.byte_len) }
    }

    #[inline(always)]
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr().cast::<u8>(), self.byte_len) }
    }
}

impl Drop for ShmMap {
    fn drop(&mut self) {
        unsafe {
            munmap(self.ptr.as_ptr().cast::<c_void>(), self.byte_len);
        }
    }
}

pub struct ReadOnlyMap {
    ptr: NonNull<c_void>,
    byte_len: usize,
}

impl ReadOnlyMap {
    pub fn map_private(fd: RawFd, byte_len: usize) -> Option<Self> {
        if fd < 0 || byte_len == 0 {
            return None;
        }
        let raw = unsafe { mmap(ptr::null_mut(), byte_len, PROT_READ, MAP_PRIVATE, fd, 0) };
        if raw.is_null() || raw == (-1isize as *mut c_void) {
            return None;
        }
        Some(Self {
            ptr: NonNull::new(raw)?,
            byte_len,
        })
    }

    #[inline(always)]
    pub fn as_bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr().cast::<u8>(), self.byte_len) }
    }
}

impl Drop for ReadOnlyMap {
    fn drop(&mut self) {
        unsafe {
            munmap(self.ptr.as_ptr(), self.byte_len);
        }
    }
}

pub struct SigPipeGuard {
    old: SigAction,
    swapped: bool,
}

impl SigPipeGuard {
    pub fn ignore() -> Self {
        let mut ign = SigAction {
            sa_handler: SIG_IGN,
            ..SigAction::default()
        };
        let mut old = SigAction::default();
        let swapped = unsafe {
            sigemptyset(&mut ign.sa_mask);
            sigaction(SIGPIPE, &ign, &mut old) == 0
        };
        Self { old, swapped }
    }
}

impl Drop for SigPipeGuard {
    fn drop(&mut self) {
        if self.swapped {
            unsafe {
                sigaction(SIGPIPE, &self.old, ptr::null_mut());
            }
        }
    }
}

pub fn install_sigaction(sig: c_int, handler: usize, flags: c_int) -> Option<SigAction> {
    let mut act = SigAction {
        sa_handler: handler,
        sa_flags: flags,
        ..SigAction::default()
    };
    let mut old = SigAction::default();
    let rc = unsafe {
        sigemptyset(&mut act.sa_mask);
        sigaction(sig, &act, &mut old)
    };
    if rc == 0 { Some(old) } else { None }
}

pub fn restore_sigaction(sig: c_int, old: &SigAction) {
    unsafe {
        let _ = sigaction(sig, old, ptr::null_mut());
    }
}

pub fn fork_raw() -> c_int {
    unsafe { fork() }
}

pub fn child_setup_session_and_signals(use_setsid: bool) {
    unsafe {
        if use_setsid {
            let _ = setsid();
        }
        let _ = prctl(PR_SET_PDEATHSIG, SIGTERM as c_long);
        let _ = signal(SIGCHLD, SIG_DFL);
        let _ = signal(SIGPIPE, SIG_DFL);
        let _ = signal(SIGINT, SIG_DFL);
        let _ = signal(SIGTERM, SIG_DFL);
    }
}

pub fn child_relocate_write_fd(mut wfd: RawFd) -> RawFd {
    unsafe {
        if wfd <= 2 {
            let moved = fcntl(wfd, F_DUPFD_CLOEXEC, 3);
            if moved < 0 {
                _exit(126);
            }
            close(wfd);
            wfd = moved;
        }
        let fl = fcntl(wfd, F_GETFL, 0);
        if fl >= 0 {
            let _ = fcntl(wfd, F_SETFL, fl & !O_NONBLOCK);
        }
    }
    wfd
}

pub fn child_redirect_stdio(wfd: RawFd, merge_stderr: bool) {
    unsafe {
        let dn = open(c"/dev/null".as_ptr(), O_RDWR);
        if dn >= 0 {
            if dn != STDIN_FILENO {
                let _ = dup2(dn, STDIN_FILENO);
            }
            if !merge_stderr && dn != STDERR_FILENO {
                let _ = dup2(dn, STDERR_FILENO);
            }
            if dn > 2 {
                close(dn);
            }
        }
        if dup2(wfd, STDOUT_FILENO) < 0 {
            _exit(126);
        }
        if merge_stderr && dup2(wfd, STDERR_FILENO) < 0 {
            _exit(126);
        }
        close(wfd);
    }
}

pub fn child_chdir(path: &CStr) -> bool {
    unsafe { chdir(path.as_ptr()) == 0 }
}

pub fn child_execvp(file: *const c_char, argv: *const *const c_char) {
    unsafe {
        let _ = execvp(file, argv);
    }
}

pub fn child_exit(code: c_int) -> ! {
    unsafe { _exit(code) }
}

pub fn waitpid_eintr(pid: i32, options: c_int) -> (i32, i32) {
    let mut st: c_int = 0;
    loop {
        let r = unsafe { waitpid(pid, &mut st, options) };
        if r < 0 && last_errno() == EINTR {
            continue;
        }
        return (r, st);
    }
}

pub fn kill_pid(pid: i32, sig: c_int) {
    unsafe {
        let _ = kill(pid, sig);
    }
}

pub fn spawn_detached(argv: &[&std::ffi::OsStr]) -> bool {
    use std::os::unix::ffi::OsStrExt;
    if argv.is_empty() || argv[0].is_empty() {
        return false;
    }
    let mut c_args = Vec::with_capacity(argv.len());
    for arg in argv {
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

    let max_fd = unsafe {
        let lim = sysconf(SC_OPEN_MAX);
        if lim > 3 {
            lim.min(MAX_CLOSE_FD_FALLBACK as c_long) as c_int
        } else {
            1024
        }
    };

    let pid = fork_raw();
    if pid < 0 {
        return false;
    }
    if pid == 0 {
        unsafe {
            let _ = setsid();
            let _ = signal(SIGCHLD, SIG_DFL);
            let _ = signal(SIGPIPE, SIG_DFL);
            let _ = signal(SIGINT, SIG_DFL);
            let _ = signal(SIGTERM, SIG_DFL);
            let dn = open(c"/dev/null".as_ptr(), O_RDWR);
            if dn >= 0 {
                let _ = dup2(dn, STDIN_FILENO);
                let _ = dup2(dn, STDOUT_FILENO);
                let _ = dup2(dn, STDERR_FILENO);
                if dn > 2 {
                    close(dn);
                }
            }
            if syscall(
                SYS_CLOSE_RANGE,
                3 as c_ulong,
                u32::MAX as c_ulong,
                0 as c_ulong,
            ) != 0
            {
                let mut fd = 3;
                while fd < max_fd {
                    close(fd);
                    fd += 1;
                }
            }
            let grand = fork();
            if grand < 0 {
                _exit(126);
            }
            if grand > 0 {
                _exit(0);
            }
            let _ = execvp(ptrs[0], ptrs.as_ptr());
            _exit(127);
        }
    }
    let (_, st) = waitpid_eintr(pid, 0);
    st == 0
}

pub fn realpath_buf(path: &CStr) -> Option<CString> {
    let mut buf = [0u8; 4096];
    let p = unsafe { realpath(path.as_ptr(), buf.as_mut_ptr().cast::<c_char>()) };
    if p.is_null() {
        return None;
    }
    let cstr = unsafe { CStr::from_ptr(p) };
    Some(cstr.to_owned())
}

pub struct DlHandle {
    handle: NonNull<c_void>,
}

impl DlHandle {
    pub fn open(name: &CStr) -> Option<Self> {
        let h = unsafe { dlopen(name.as_ptr(), RTLD_LAZY | RTLD_LOCAL) };
        NonNull::new(h).map(|handle| Self { handle })
    }

    pub fn sym(&self, name: &CStr) -> Option<NonNull<c_void>> {
        let p = unsafe { dlsym(self.handle.as_ptr(), name.as_ptr()) };
        NonNull::new(p)
    }
}

pub fn inotify_create() -> Option<OwnedFd> {
    OwnedFd::from_raw(unsafe { inotify_init1(IN_NONBLOCK | IN_CLOEXEC) })
}

pub fn inotify_watch_add(fd: RawFd, path: &CStr, mask: u32) -> c_int {
    unsafe { inotify_add_watch(fd, path.as_ptr(), mask) }
}

pub fn inotify_watch_rm(fd: RawFd, wd: c_int) {
    if fd >= 0 && wd >= 0 {
        unsafe {
            let _ = inotify_rm_watch(fd, wd);
        }
    }
}

impl Drop for DlHandle {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.handle.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn spawn_detached_closes_non_cloexec_fds() {
        let mut fds = [-1i32; 2];
        assert_eq!(unsafe { pipe2(fds.as_mut_ptr(), 0) }, 0);
        let rfd = OwnedFd::from_raw(fds[0]).expect("pipe read fd");
        let wfd = OwnedFd::from_raw(fds[1]).expect("pipe write fd");
        set_nonblock(rfd.raw(), true);

        assert!(spawn_detached(&[OsStr::new("sleep"), OsStr::new("1")]));
        drop(wfd);

        let (rc, revents) = poll_one(rfd.raw(), POLLIN, 300);
        assert!(rc > 0, "detached child inherited non-CLOEXEC pipe fd (rc={rc})");
        assert!(
            (revents & POLLHUP) != 0,
            "expected POLLHUP after parent closed write end, got {revents:#x}"
        );
        let mut buf = [0u8; 1];
        assert_eq!(read_fd(rfd.raw(), &mut buf), 0);
    }
}
