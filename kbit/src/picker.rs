use crate::sys;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::fd::RawFd;
use std::ptr;

const PICKER_MAX_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct PickerOpts<'a> {
    pub title: Option<&'a str>,
    pub initial_dir: Option<&'a str>,
    pub parent_win: Option<&'a str>,
    pub directory: bool,
    pub multiple: bool,
    pub modal: bool,
    pub image_filter: bool,
}

#[derive(Debug)]
pub struct Picker {
    pub pipe_fd: RawFd,
    pub pid: i32,
    pub buf: Vec<u8>,
    pub multi: bool,
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Picker {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn decode_uri(uri: &str) -> Option<String> {
    let bytes = uri.as_bytes();
    let mut start = 0usize;
    let mut end = bytes.len();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let trimmed = &bytes[start..end];
    if trimmed.is_empty() || trimmed == b"-" {
        return None;
    }

    let is_uri = trimmed.starts_with(b"file://");
    let mut p = if is_uri {
        let rest = &trimmed[7..];
        let rest = if rest.starts_with(b"localhost/") {
            &rest[9..]
        } else {
            rest
        };
        if !rest.starts_with(b"/") {
            return None;
        }
        rest
    } else {
        trimmed
    };

    let mut out = Vec::with_capacity(p.len());
    while !p.is_empty() {
        if is_uri && p[0] == b'%' {
            if p.len() < 3 {
                return None;
            }
            let (Some(hi), Some(lo)) = (hex_val(p[1]), hex_val(p[2])) else {
                return None;
            };
            let ch = (hi << 4) | lo;
            if ch == 0 {
                return None;
            }
            out.push(ch);
            p = &p[3..];
        } else {
            if p[0] == 0 {
                return None;
            }
            out.push(p[0]);
            p = &p[1..];
        }
    }

    while out.len() > 1 && *out.last().unwrap_or(&0) == b'/' {
        out.pop();
    }
    if out.is_empty() {
        return None;
    }
    String::from_utf8(out).ok()
}

fn write_all_eintr(fd: RawFd, data: &[u8]) -> bool {
    let mut off = 0usize;
    while off < data.len() {
        let n = sys::write_fd(fd, &data[off..]);
        if n > 0 {
            off += n as usize;
        } else if n < 0 && sys::last_errno() == sys::EINTR {
            continue;
        } else {
            return false;
        }
    }
    true
}

mod sdbus {
    use super::*;

    #[repr(C)]
    pub struct SdBusError {
        pub name: *const c_char,
        pub message: *const c_char,
        pub need_free: c_int,
    }

    pub type HandlerFn =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut SdBusError) -> c_int;

    pub struct Api {
        _dl: sys::DlHandle,
        open_user: unsafe extern "C" fn(*mut *mut c_void) -> c_int,
        unref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        get_unique_name: unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int,
        match_signal: unsafe extern "C" fn(
            *mut c_void,
            *mut *mut c_void,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
            HandlerFn,
            *mut c_void,
        ) -> c_int,
        slot_unref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        msg_new_method_call: unsafe extern "C" fn(
            *mut c_void,
            *mut *mut c_void,
            *const c_char,
            *const c_char,
            *const c_char,
            *const c_char,
        ) -> c_int,
        msg_append: unsafe extern "C" fn(*mut c_void, *const c_char, ...) -> c_int,
        msg_open_container: unsafe extern "C" fn(*mut c_void, c_char, *const c_char) -> c_int,
        msg_close_container: unsafe extern "C" fn(*mut c_void) -> c_int,
        msg_append_array: unsafe extern "C" fn(*mut c_void, c_char, *const c_void, usize) -> c_int,
        call: unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            u64,
            *mut SdBusError,
            *mut *mut c_void,
        ) -> c_int,
        msg_unref: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        msg_read: unsafe extern "C" fn(*mut c_void, *const c_char, ...) -> c_int,
        msg_enter_container: unsafe extern "C" fn(*mut c_void, c_char, *const c_char) -> c_int,
        msg_exit_container: unsafe extern "C" fn(*mut c_void) -> c_int,
        msg_skip: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
        get_fd: unsafe extern "C" fn(*mut c_void) -> c_int,
        process: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> c_int,
    }

    struct PortalCtx {
        api: *const Api,
        pipe_w: RawFd,
        multi: bool,
        done: std::cell::Cell<bool>,
    }

    macro_rules! load_sym {
        ($dl:expr, $name:literal, $ty:ty) => {{
            let p = $dl.sym($name)?;
            unsafe { std::mem::transmute::<*mut c_void, $ty>(p.as_ptr()) }
        }};
    }

    impl Api {
        fn load() -> Option<Self> {
            let libs: [&CStr; 3] = [c"libsystemd.so.0", c"libelogind.so.0", c"libbasu.so.0"];
            let dl = libs.iter().find_map(|lib| sys::DlHandle::open(lib))?;
            Some(Self {
                open_user: load_sym!(dl, c"sd_bus_open_user", unsafe extern "C" fn(*mut *mut c_void) -> c_int),
                unref: load_sym!(dl, c"sd_bus_unref", unsafe extern "C" fn(*mut c_void) -> *mut c_void),
                get_unique_name: load_sym!(dl, c"sd_bus_get_unique_name", unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int),
                match_signal: load_sym!(dl, c"sd_bus_match_signal", unsafe extern "C" fn(*mut c_void, *mut *mut c_void, *const c_char, *const c_char, *const c_char, *const c_char, HandlerFn, *mut c_void) -> c_int),
                slot_unref: load_sym!(dl, c"sd_bus_slot_unref", unsafe extern "C" fn(*mut c_void) -> *mut c_void),
                msg_new_method_call: load_sym!(dl, c"sd_bus_message_new_method_call", unsafe extern "C" fn(*mut c_void, *mut *mut c_void, *const c_char, *const c_char, *const c_char, *const c_char) -> c_int),
                msg_append: load_sym!(dl, c"sd_bus_message_append", unsafe extern "C" fn(*mut c_void, *const c_char, ...) -> c_int),
                msg_open_container: load_sym!(dl, c"sd_bus_message_open_container", unsafe extern "C" fn(*mut c_void, c_char, *const c_char) -> c_int),
                msg_close_container: load_sym!(dl, c"sd_bus_message_close_container", unsafe extern "C" fn(*mut c_void) -> c_int),
                msg_append_array: load_sym!(dl, c"sd_bus_message_append_array", unsafe extern "C" fn(*mut c_void, c_char, *const c_void, usize) -> c_int),
                call: load_sym!(dl, c"sd_bus_call", unsafe extern "C" fn(*mut c_void, *mut c_void, u64, *mut SdBusError, *mut *mut c_void) -> c_int),
                msg_unref: load_sym!(dl, c"sd_bus_message_unref", unsafe extern "C" fn(*mut c_void) -> *mut c_void),
                msg_read: load_sym!(dl, c"sd_bus_message_read", unsafe extern "C" fn(*mut c_void, *const c_char, ...) -> c_int),
                msg_enter_container: load_sym!(dl, c"sd_bus_message_enter_container", unsafe extern "C" fn(*mut c_void, c_char, *const c_char) -> c_int),
                msg_exit_container: load_sym!(dl, c"sd_bus_message_exit_container", unsafe extern "C" fn(*mut c_void) -> c_int),
                msg_skip: load_sym!(dl, c"sd_bus_message_skip", unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int),
                get_fd: load_sym!(dl, c"sd_bus_get_fd", unsafe extern "C" fn(*mut c_void) -> c_int),
                process: load_sym!(dl, c"sd_bus_process", unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> c_int),
                _dl: dl,
            })
        }

        fn append_dict_bool(&self, m: *mut c_void, k: &CStr, v: bool) -> c_int {
            unsafe {
                let mut r = (self.msg_open_container)(m, b'e' as c_char, c"sv".as_ptr());
                if r >= 0 {
                    r = (self.msg_append)(m, c"s".as_ptr(), k.as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_open_container)(m, b'v' as c_char, c"b".as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_append)(m, c"b".as_ptr(), if v { 1 as c_int } else { 0 as c_int });
                }
                if r >= 0 {
                    r = (self.msg_close_container)(m);
                }
                if r >= 0 {
                    r = (self.msg_close_container)(m);
                }
                r
            }
        }

        fn append_dict_str(&self, m: *mut c_void, k: &CStr, v: &CStr) -> c_int {
            unsafe {
                let mut r = (self.msg_open_container)(m, b'e' as c_char, c"sv".as_ptr());
                if r >= 0 {
                    r = (self.msg_append)(m, c"s".as_ptr(), k.as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_open_container)(m, b'v' as c_char, c"s".as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_append)(m, c"s".as_ptr(), v.as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_close_container)(m);
                }
                if r >= 0 {
                    r = (self.msg_close_container)(m);
                }
                r
            }
        }

        fn append_dict_bytes(&self, m: *mut c_void, k: &CStr, arr: &[u8]) -> c_int {
            unsafe {
                let mut r = (self.msg_open_container)(m, b'e' as c_char, c"sv".as_ptr());
                if r >= 0 {
                    r = (self.msg_append)(m, c"s".as_ptr(), k.as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_open_container)(m, b'v' as c_char, c"ay".as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_append_array)(
                        m,
                        b'y' as c_char,
                        arr.as_ptr().cast::<c_void>(),
                        arr.len(),
                    );
                }
                if r >= 0 {
                    r = (self.msg_close_container)(m);
                }
                if r >= 0 {
                    r = (self.msg_close_container)(m);
                }
                r
            }
        }

        fn append_image_filters(&self, m: *mut c_void) -> c_int {
            let filters: [(&CStr, &[(u32, &CStr)]); 2] = [
                (
                    c"Images",
                    &[(1, c"image/*"), (0, c"*.qoi"), (0, c"*.ff")],
                ),
                (c"All Files", &[(0, c"*")]),
            ];
            unsafe {
                let mut r = (self.msg_open_container)(m, b'e' as c_char, c"sv".as_ptr());
                if r >= 0 {
                    r = (self.msg_append)(m, c"s".as_ptr(), c"filters".as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_open_container)(m, b'v' as c_char, c"a(sa(us))".as_ptr());
                }
                if r >= 0 {
                    r = (self.msg_open_container)(m, b'a' as c_char, c"(sa(us))".as_ptr());
                }
                for &(name, pats) in &filters {
                    if r < 0 {
                        break;
                    }
                    r = (self.msg_open_container)(m, b'r' as c_char, c"sa(us)".as_ptr());
                    if r >= 0 {
                        r = (self.msg_append)(m, c"s".as_ptr(), name.as_ptr());
                    }
                    if r >= 0 {
                        r = (self.msg_open_container)(m, b'a' as c_char, c"(us)".as_ptr());
                    }
                    for &(t, p) in pats {
                        if r < 0 {
                            break;
                        }
                        r = (self.msg_append)(m, c"(us)".as_ptr(), t, p.as_ptr());
                    }
                    if r >= 0 {
                        r = (self.msg_close_container)(m);
                    }
                    if r >= 0 {
                        r = (self.msg_close_container)(m);
                    }
                }
                for _ in 0..3 {
                    if r >= 0 {
                        r = (self.msg_close_container)(m);
                    }
                }
                r
            }
        }
    }

    unsafe extern "C" fn on_portal_response(
        m: *mut c_void,
        userdata: *mut c_void,
        _err: *mut SdBusError,
    ) -> c_int {
        unsafe {
            let ctx = &*userdata.cast::<PortalCtx>();
            let api = &*ctx.api;
            let mut response: u32 = 2;
            if (api.msg_read)(m, c"u".as_ptr(), &mut response as *mut u32) >= 0
                && response == 0
                && (api.msg_enter_container)(m, b'a' as c_char, c"{sv}".as_ptr()) >= 0
            {
                while (api.msg_enter_container)(m, b'e' as c_char, c"sv".as_ptr()) > 0 {
                    let mut key: *const c_char = ptr::null();
                    let matched = (api.msg_read)(m, c"s".as_ptr(), &mut key as *mut *const c_char)
                        >= 0
                        && !key.is_null()
                        && CStr::from_ptr(key) == c"uris";
                    if matched {
                        if (api.msg_enter_container)(m, b'v' as c_char, c"as".as_ptr()) >= 0 {
                            if (api.msg_enter_container)(m, b'a' as c_char, c"s".as_ptr()) >= 0 {
                                let mut uri: *const c_char = ptr::null();
                                while (api.msg_read)(
                                    m,
                                    c"s".as_ptr(),
                                    &mut uri as *mut *const c_char,
                                ) > 0
                                {
                                    if uri.is_null() {
                                        continue;
                                    }
                                    let ub = CStr::from_ptr(uri).to_bytes();
                                    if ub.is_empty() {
                                        continue;
                                    }
                                    if !write_all_eintr(ctx.pipe_w, ub)
                                        || !write_all_eintr(ctx.pipe_w, b"\n")
                                        || !ctx.multi
                                    {
                                        break;
                                    }
                                }
                                let _ = (api.msg_exit_container)(m);
                            }
                            let _ = (api.msg_exit_container)(m);
                        }
                    } else {
                        let _ = (api.msg_skip)(m, c"v".as_ptr());
                    }
                    let _ = (api.msg_exit_container)(m);
                }
                let _ = (api.msg_exit_container)(m);
            }
            ctx.done.set(true);
            0
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_portal(
        pipe_w: RawFd,
        title: &CStr,
        parent: &CStr,
        initial_dir: Option<&CStr>,
        directory: bool,
        multiple: bool,
        modal: bool,
        image_filter: bool,
    ) -> bool {
        let Some(api) = Api::load() else {
            return false;
        };
        let mut bus: *mut c_void = ptr::null_mut();
        let mut uniq: *const c_char = ptr::null();
        let ok_bus = unsafe {
            (api.open_user)(&mut bus) >= 0
                && !bus.is_null()
                && (api.get_unique_name)(bus, &mut uniq) >= 0
                && !uniq.is_null()
        };
        if !ok_bus {
            if !bus.is_null() {
                unsafe {
                    (api.unref)(bus);
                }
            }
            return false;
        }

        let uniq_bytes = unsafe { CStr::from_ptr(uniq).to_bytes() };
        let clean_uniq: String = uniq_bytes
            .strip_prefix(b":")
            .unwrap_or(uniq_bytes)
            .iter()
            .take(127)
            .map(|&b| if b == b'.' { '_' } else { b as char })
            .collect();
        let token = CString::new(format!("kbit_{}", sys::pid())).unwrap_or_default();
        let req_path = CString::new(format!(
            "/org/freedesktop/portal/desktop/request/{clean_uniq}/{}",
            token.to_string_lossy()
        ))
        .unwrap_or_default();

        let mut ctx = PortalCtx {
            api: &api,
            pipe_w,
            multi: multiple && !directory,
            done: std::cell::Cell::new(false),
        };
        let mut slot: *mut c_void = ptr::null_mut();
        let matched = unsafe {
            (api.match_signal)(
                bus,
                &mut slot,
                c"org.freedesktop.portal.Desktop".as_ptr(),
                req_path.as_ptr(),
                c"org.freedesktop.portal.Request".as_ptr(),
                c"Response".as_ptr(),
                on_portal_response,
                (&mut ctx as *mut PortalCtx).cast::<c_void>(),
            )
        };
        if matched < 0 {
            unsafe {
                (api.unref)(bus);
            }
            return false;
        }

        let mut msg: *mut c_void = ptr::null_mut();
        let mut reply: *mut c_void = ptr::null_mut();
        let mut r = unsafe {
            (api.msg_new_method_call)(
                bus,
                &mut msg,
                c"org.freedesktop.portal.Desktop".as_ptr(),
                c"/org/freedesktop/portal/desktop".as_ptr(),
                c"org.freedesktop.portal.FileChooser".as_ptr(),
                c"OpenFile".as_ptr(),
            )
        };
        if r >= 0 {
            r = unsafe { (api.msg_append)(msg, c"ss".as_ptr(), parent.as_ptr(), title.as_ptr()) };
        }
        if r >= 0 {
            r = unsafe { (api.msg_open_container)(msg, b'a' as c_char, c"{sv}".as_ptr()) };
        }
        if r >= 0 {
            r = api.append_dict_str(msg, c"handle_token", &token);
        }
        if r >= 0 && directory {
            r = api.append_dict_bool(msg, c"directory", true);
        }
        if r >= 0 {
            r = api.append_dict_bool(msg, c"multiple", ctx.multi);
        }
        if r >= 0 {
            r = api.append_dict_bool(msg, c"modal", modal);
        }
        if r >= 0
            && let Some(dir) = initial_dir
            && let Some(resolved) = sys::realpath_buf(dir)
        {
            r = api.append_dict_bytes(msg, c"current_folder", resolved.as_bytes_with_nul());
        }
        if r >= 0 && image_filter && !directory {
            r = api.append_image_filters(msg);
        }
        if r >= 0 {
            r = unsafe { (api.msg_close_container)(msg) };
        }
        if r >= 0 {
            r = unsafe { (api.call)(bus, msg, 15_000_000u64, ptr::null_mut(), &mut reply) };
        }
        if !msg.is_null() {
            unsafe {
                (api.msg_unref)(msg);
            }
        }
        if r < 0 {
            unsafe {
                if !reply.is_null() {
                    (api.msg_unref)(reply);
                }
                if !slot.is_null() {
                    (api.slot_unref)(slot);
                }
                (api.unref)(bus);
            }
            return false;
        }

        let mut actual_req_path = req_path.clone();
        if !reply.is_null() {
            let mut ret: *const c_char = ptr::null();
            unsafe {
                if (api.msg_read)(reply, c"o".as_ptr(), &mut ret as *mut *const c_char) >= 0
                    && !ret.is_null()
                {
                    let ret_cs = CStr::from_ptr(ret);
                    if !ret_cs.to_bytes().is_empty() && ret_cs != req_path.as_c_str() {
                        actual_req_path = ret_cs.to_owned();
                        if !ctx.done.get() {
                            let mut ns: *mut c_void = ptr::null_mut();
                            if (api.match_signal)(
                                bus,
                                &mut ns,
                                c"org.freedesktop.portal.Desktop".as_ptr(),
                                actual_req_path.as_ptr(),
                                c"org.freedesktop.portal.Request".as_ptr(),
                                c"Response".as_ptr(),
                                on_portal_response,
                                (&mut ctx as *mut PortalCtx).cast::<c_void>(),
                            ) >= 0
                            {
                                if !slot.is_null() {
                                    (api.slot_unref)(slot);
                                }
                                slot = ns;
                            }
                        }
                    }
                }
                (api.msg_unref)(reply);
            }
        }

        let bus_fd = unsafe { (api.get_fd)(bus) };
        while !ctx.done.get() && bus_fd >= 0 {
            let pr = unsafe { (api.process)(bus, ptr::null_mut()) };
            if pr < 0 {
                break;
            }
            if pr > 0 {
                continue;
            }
            let mut pfds = [
                sys::PollFd {
                    fd: bus_fd,
                    events: sys::POLLIN,
                    revents: 0,
                },
                sys::PollFd {
                    fd: pipe_w,
                    events: 0,
                    revents: 0,
                },
            ];
            let ret = sys::poll_slice(&mut pfds, -1);
            if ret < 0 {
                if sys::last_errno() == sys::EINTR {
                    continue;
                }
                break;
            }
            if (pfds[1].revents & (sys::POLLERR | sys::POLLHUP | sys::POLLNVAL)) != 0 {
                let mut cm: *mut c_void = ptr::null_mut();
                unsafe {
                    if (api.msg_new_method_call)(
                        bus,
                        &mut cm,
                        c"org.freedesktop.portal.Desktop".as_ptr(),
                        actual_req_path.as_ptr(),
                        c"org.freedesktop.portal.Request".as_ptr(),
                        c"Close".as_ptr(),
                    ) >= 0
                    {
                        let _ = (api.call)(bus, cm, 1_000_000u64, ptr::null_mut(), ptr::null_mut());
                        (api.msg_unref)(cm);
                    }
                }
                break;
            }
        }

        unsafe {
            if !slot.is_null() {
                (api.slot_unref)(slot);
            }
            (api.unref)(bus);
        }
        true
    }
}

fn run_fallback_picker(
    wfd: RawFd,
    title: &CStr,
    dir: &CStr,
    init_slash: Option<&CStr>,
    directory: bool,
    multiple: bool,
) -> ! {
    sys::child_redirect_stdio(wfd, false);

    let mut argv = [ptr::null::<c_char>(); 12];
    let mut n = 0usize;
    argv[n] = c"zenity".as_ptr();
    n += 1;
    argv[n] = c"--file-selection".as_ptr();
    n += 1;
    if directory {
        argv[n] = c"--directory".as_ptr();
        n += 1;
    } else if multiple {
        argv[n] = c"--multiple".as_ptr();
        n += 1;
        argv[n] = c"--separator=\n".as_ptr();
        n += 1;
    }
    argv[n] = c"--title".as_ptr();
    n += 1;
    argv[n] = title.as_ptr();
    n += 1;
    if let Some(is) = init_slash {
        argv[n] = c"--filename".as_ptr();
        n += 1;
        argv[n] = is.as_ptr();
        n += 1;
    }
    argv[n] = ptr::null();
    sys::child_execvp(c"zenity".as_ptr(), argv.as_ptr());

    n = 0;
    argv[n] = c"kdialog".as_ptr();
    n += 1;
    argv[n] = if directory {
        c"--getexistingdirectory".as_ptr()
    } else {
        c"--getopenfilename".as_ptr()
    };
    n += 1;
    argv[n] = dir.as_ptr();
    n += 1;
    if !directory && multiple {
        argv[n] = c"--multiple".as_ptr();
        n += 1;
        argv[n] = c"--separate-output".as_ptr();
        n += 1;
    }
    argv[n] = c"--title".as_ptr();
    n += 1;
    argv[n] = title.as_ptr();
    n += 1;
    argv[n] = ptr::null();
    sys::child_execvp(c"kdialog".as_ptr(), argv.as_ptr());

    if directory {
        let yargv = [
            c"yad".as_ptr(),
            c"--file".as_ptr(),
            c"--directory".as_ptr(),
            c"--title".as_ptr(),
            title.as_ptr(),
            ptr::null(),
        ];
        sys::child_execvp(c"yad".as_ptr(), yargv.as_ptr());
    }
    sys::child_exit(127);
}

impl Picker {
    pub fn new() -> Self {
        Self {
            pipe_fd: -1,
            pid: -1,
            buf: Vec::new(),
            multi: false,
        }
    }

    pub fn open(&mut self, opts: &PickerOpts<'_>) -> bool {
        self.cancel();

        let title_str = match opts.title {
            Some(t) if !t.is_empty() => t,
            _ => {
                if opts.directory {
                    "Select Folder"
                } else {
                    "Open File"
                }
            }
        };
        let Ok(c_title) = CString::new(title_str) else {
            return false;
        };
        let Ok(c_parent) = CString::new(opts.parent_win.unwrap_or("")) else {
            return false;
        };
        let c_init_dir = match opts.initial_dir {
            Some(d) if !d.is_empty() => match CString::new(d) {
                Ok(cs) => Some(cs),
                Err(_) => return false,
            },
            _ => None,
        };
        let c_dir_fallback = c_init_dir
            .clone()
            .unwrap_or_else(|| CString::new(".").unwrap_or_default());
        let c_init_slash = match opts.initial_dir {
            Some(d) if !d.is_empty() => CString::new(format!("{d}/")).ok(),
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
            sys::child_setup_session_and_signals(false);
            drop(r_fd);
            let wfd = sys::child_relocate_write_fd(w_fd.into_raw());
            let ok = sdbus::run_portal(
                wfd,
                &c_title,
                &c_parent,
                c_init_dir.as_deref(),
                opts.directory,
                opts.multiple,
                opts.modal,
                opts.image_filter,
            );
            if !ok {
                run_fallback_picker(
                    wfd,
                    &c_title,
                    &c_dir_fallback,
                    c_init_slash.as_deref(),
                    opts.directory,
                    opts.multiple,
                );
            }
            sys::close_raw_fd(wfd);
            sys::child_exit(0);
        }

        drop(w_fd);
        self.pipe_fd = r_fd.into_raw();
        self.pid = pid;
        self.multi = opts.multiple && !opts.directory;
        self.buf.clear();
        true
    }

    pub fn open_dir(&mut self, initial_dir: Option<&str>, parent_win: Option<&str>) -> bool {
        let opts = PickerOpts {
            title: Some("Select Folder"),
            initial_dir,
            parent_win,
            directory: true,
            multiple: false,
            modal: true,
            image_filter: false,
        };
        self.open(&opts)
    }

    pub fn open_files(
        &mut self,
        initial_dir: Option<&str>,
        parent_win: Option<&str>,
        multi: bool,
        modal: bool,
    ) -> bool {
        let opts = PickerOpts {
            title: Some("Open File"),
            initial_dir,
            parent_win,
            directory: false,
            multiple: multi,
            modal,
            image_filter: false,
        };
        self.open(&opts)
    }

    fn finish_output(&self, out: &mut String) {
        out.clear();
        if self.buf.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(&self.buf);
        for raw_line in text.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if line.is_empty() {
                continue;
            }
            let Some(decoded) = decode_uri(line) else {
                continue;
            };
            if !out.is_empty() {
                if !self.multi {
                    break;
                }
                out.push('\n');
            }
            out.push_str(&decoded);
            if !self.multi {
                break;
            }
        }
    }

    pub fn poll(&mut self, out: &mut String) -> bool {
        out.clear();
        if self.pipe_fd < 0 {
            return false;
        }
        let mut tmp = [0u8; 1024];
        loop {
            let n = sys::read_fd(self.pipe_fd, &mut tmp);
            if n > 0 {
                let take = n as usize;
                if self.buf.len().saturating_add(take) <= PICKER_MAX_BYTES {
                    self.buf.extend_from_slice(&tmp[..take]);
                }
                continue;
            }
            if n < 0 {
                let err = sys::last_errno();
                if err == sys::EINTR {
                    continue;
                }
                if err == sys::EAGAIN || err == sys::EWOULDBLOCK {
                    return false;
                }
            }

            sys::close_raw_fd(self.pipe_fd);
            self.pipe_fd = -1;
            if self.pid > 0 {
                let _ = sys::waitpid_eintr(self.pid, 0);
                self.pid = -1;
            }
            self.finish_output(out);
            self.buf.clear();
            return true;
        }
    }

    pub fn cancel(&mut self) {
        if self.pipe_fd >= 0 {
            sys::close_raw_fd(self.pipe_fd);
            self.pipe_fd = -1;
        }
        if self.pid > 0 {
            let mut reaped = false;
            let deadline = sys::now_mono_ms().saturating_add(50);
            loop {
                let (r, _) = sys::waitpid_eintr(self.pid, sys::WNOHANG);
                if r == self.pid || (r < 0 && sys::last_errno() == sys::ECHILD) {
                    reaped = true;
                    break;
                }
                let rem = deadline - sys::now_mono_ms();
                if rem <= 0 {
                    break;
                }
                sys::sleep_ms(rem.min(5));
            }
            if !reaped {
                sys::kill_pid(self.pid, sys::SIGTERM);
                let _ = sys::waitpid_eintr(self.pid, 0);
            }
            self.pid = -1;
        }
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_uri_decode_cases() {
        assert_eq!(
            decode_uri("file:///home/user/My%20Videos/").as_deref(),
            Some("/home/user/My Videos")
        );
        assert_eq!(
            decode_uri("file://localhost/tmp/test%2B1.png\n").as_deref(),
            Some("/tmp/test+1.png")
        );
        assert_eq!(decode_uri("file:///").as_deref(), Some("/"));
        assert!(decode_uri("-").is_none());
        assert!(decode_uri("file:///tmp/bad%00name").is_none());
        assert!(decode_uri("   ").is_none());
        assert!(decode_uri("file://remote/path").is_none());
    }

    #[test]
    fn picker_uri_rejects_embedded_nul() {
        assert!(decode_uri("/tmp/a\0b").is_none());
        assert!(decode_uri("file:///tmp/a\0b").is_none());
    }

    #[test]
    fn picker_uri_rejects_malformed_and_truncated_percent_escapes() {
        assert!(decode_uri("file:///tmp/a%").is_none());
        assert!(decode_uri("file:///tmp/a%2").is_none());
        assert!(decode_uri("file:///tmp/a%2G").is_none());
        assert!(decode_uri("file:///tmp/a%ZZ").is_none());
        assert!(decode_uri("file:///tmp/%2").is_none());
        assert_eq!(
            decode_uri("file:///tmp/100%25.txt").as_deref(),
            Some("/tmp/100%.txt")
        );
        assert_eq!(decode_uri("/tmp/100%.txt").as_deref(), Some("/tmp/100%.txt"));
    }

    #[test]
    fn picker_cancel_allows_pollhup_graceful_exit() {
        let (rfd, wfd) = sys::pipe2_cloexec_nonblock().expect("pipe");
        let pid = sys::fork_raw();
        assert!(pid >= 0);
        if pid == 0 {
            drop(rfd);
            let _ = sys::poll_one(wfd.raw(), 0, 500);
            drop(wfd);
            sys::child_exit(0);
        }
        drop(wfd);
        let mut p = Picker {
            pipe_fd: rfd.into_raw(),
            pid,
            buf: Vec::new(),
            multi: false,
        };
        p.cancel();
        assert_eq!(p.pipe_fd, -1);
        assert_eq!(p.pid, -1);
    }

    #[test]
    fn picker_uri_fuzz_invariants() {
        let alph = b"file://localhost/%0123456789abcdefABCDEF- _.\n\t";
        let mut rng: u64 = 0x1234_5678_9abc_def0;
        let mut buf = String::with_capacity(128);
        for _ in 0..2000 {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let len = (rng >> 33) as usize % 128;
            buf.clear();
            for _ in 0..len {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let ch = alph[(rng >> 33) as usize % alph.len()] as char;
                buf.push(ch);
            }
            if let Some(out) = decode_uri(&buf) {
                assert!(!out.is_empty());
                assert_ne!(out, "-");
                assert!(!out.as_bytes().contains(&0));
            }
        }
    }
}
