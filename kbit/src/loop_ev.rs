use crate::sys;
use crate::wl::{WlWindow, csd_resize_cursor, csd_resize_edge};
#[cfg(feature = "inspect")]
use kbit_core::test_harness;
#[cfg(feature = "inspect")]
use kbit_core::{BTN_RIGHT, CanvasMeta, LintIssue, UI_MAX_NODES, VERSION_STR};
use kbit_core::{
    BTN_LEFT, Canvas, Clipboard, CsdAction, LOOP_MAX_FDS, LOOP_MAX_TIMERS, ResizeEdge, Ui,
    UiFrame, btn_bit, now_ms,
};
use std::cell::{Cell, RefCell};
#[cfg(feature = "inspect")]
use std::env;
#[cfg(feature = "inspect")]
use std::fmt::Write as _;
use std::os::fd::RawFd;
#[cfg(feature = "inspect")]
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

pub const POLLIN: i16 = sys::POLLIN;
pub const POLLOUT: i16 = sys::POLLOUT;
pub const POLLHUP: i16 = sys::POLLHUP;
pub const POLLERR: i16 = sys::POLLERR;

pub type FdCallback = Box<dyn FnMut(RawFd, i16)>;
pub type TimerCallback = Box<dyn FnMut(i32)>;
pub type SigchldCallback = Box<dyn FnMut()>;
pub type DrawCallback = Box<dyn FnMut(&mut UiFrame<'_, '_>)>;
pub type RenderCallback = Box<dyn FnMut()>;
pub type BeforePollCallback = Box<dyn FnMut(&mut EventLoop)>;

pub trait FdLoop {
    fn fd_watch(&mut self, fd: RawFd, events: i16, cb: FdCallback) -> bool;
    fn fd_unwatch(&mut self, fd: RawFd);
    fn fd_control(&self) -> LoopControl;
}

static QUIT_FLAG: AtomicBool = AtomicBool::new(false);
static SIGCHLD_FLAG: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn on_term_sig(_sig: std::ffi::c_int) {
    QUIT_FLAG.store(true, Ordering::Relaxed);
}

unsafe extern "C" fn on_chld_sig(_sig: std::ffi::c_int) {
    SIGCHLD_FLAG.store(true, Ordering::Relaxed);
}

#[derive(Clone)]
pub struct LoopControl {
    dirty: Rc<Cell<bool>>,
    running: Rc<Cell<bool>>,
}

impl Default for LoopControl {
    fn default() -> Self {
        Self::new()
    }
}

impl LoopControl {
    pub fn new() -> Self {
        Self {
            dirty: Rc::new(Cell::new(true)),
            running: Rc::new(Cell::new(true)),
        }
    }

    pub fn mark_dirty(&self) {
        self.dirty.set(true);
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.get()
    }

    pub fn quit(&self) {
        self.running.set(false);
    }

    pub fn running(&self) -> bool {
        self.running.get() && !QUIT_FLAG.load(Ordering::Relaxed)
    }
}

struct WlClipboard {
    wl: Rc<RefCell<WlWindow>>,
    primary: bool,
}

impl Clipboard for WlClipboard {
    fn read(&mut self, out: &mut String) -> bool {
        let mut wl = self.wl.borrow_mut();
        if self.primary {
            wl.primary_read(out)
        } else {
            wl.clipboard_read(out)
        }
    }

    fn write(&mut self, utf8: &str) -> bool {
        let mut wl = self.wl.borrow_mut();
        if self.primary {
            wl.primary_write(utf8)
        } else {
            wl.clipboard_write(utf8)
        }
    }
}

struct WatchFd {
    id: u64,
    fd: RawFd,
    events: i16,
    cb: FdCallback,
}

struct TimerSlot {
    id: i32,
    due_ms: i64,
    interval_ms: i64,
    cb: TimerCallback,
}

pub struct EventLoop {
    wl: Option<Rc<RefCell<WlWindow>>>,
    ui: Option<Rc<RefCell<Ui>>>,
    draw_cb: Option<DrawCallback>,
    render_cb: Option<RenderCallback>,
    before_poll_cb: Option<BeforePollCallback>,
    sigchld_cb: Option<SigchldCallback>,

    fds: Vec<WatchFd>,
    next_watch_id: u64,
    timers: [Option<TimerSlot>; LOOP_MAX_TIMERS],
    next_timer_id: i32,

    ctrl: LoopControl,
    #[cfg(feature = "inspect")]
    inspect_fd: RawFd,
    #[cfg(feature = "inspect")]
    inspect_path: PathBuf,
    #[cfg(feature = "inspect")]
    last_canvas_meta: CanvasMeta,
    last_frame_us: i64,
    frame_count: u64,
}

#[cfg(feature = "inspect")]
impl Drop for EventLoop {
    fn drop(&mut self) {
        self.close_inspect();
    }
}

#[cfg(feature = "inspect")]
fn parse_hex_u32(s: &str) -> Option<u32> {
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u32::from_str_radix(hex, 16).ok()
}

#[cfg(feature = "inspect")]
fn json_escape_into(out: &mut String, s: &str) {
    let bytes = s.as_bytes();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'"' => Some("\\\""),
            b'\\' => Some("\\\\"),
            0x08 => Some("\\b"),
            0x0C => Some("\\f"),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            b'\t' => Some("\\t"),
            0x00..=0x1F => None,
            _ => continue,
        };
        if start < i {
            out.push_str(&s[start..i]);
        }
        if let Some(lit) = esc {
            out.push_str(lit);
        } else {
            let _ = write!(out, "\\u{:04x}", b);
        }
        start = i + 1;
    }
    if start < bytes.len() {
        out.push_str(&s[start..]);
    }
}

#[cfg(feature = "inspect")]
fn poll_wait_ms(fd: RawFd, ev: i16, deadline: i64) -> i32 {
    loop {
        let rem = deadline - now_ms();
        if rem <= 0 {
            return 0;
        }
        let (pr, _) = sys::poll_one(fd, ev, rem.min(i32::MAX as i64) as i32);
        if pr < 0 && sys::last_errno() == sys::EINTR {
            continue;
        }
        return pr;
    }
}

#[cfg(feature = "inspect")]
fn write_all_fd(fd: RawFd, data: &[u8]) {
    let mut off = 0usize;
    let deadline = now_ms().saturating_add(250);
    while off < data.len() {
        let n = sys::send_nosigpipe(fd, &data[off..]);
        if n > 0 {
            off += n as usize;
            continue;
        }
        if n < 0 {
            let err = sys::last_errno();
            if err == sys::EINTR {
                continue;
            }
            if (err == sys::EAGAIN || err == sys::EWOULDBLOCK)
                && poll_wait_ms(fd, sys::POLLOUT, deadline) > 0
            {
                continue;
            }
        }
        break;
    }
}

#[cfg(feature = "inspect")]
fn read_inspect_cmd(cfd: RawFd) -> Option<String> {
    let mut buf = Vec::with_capacity(128);
    let mut tmp = [0u8; 512];
    let deadline = now_ms().saturating_add(250);
    while buf.len() + 1 < 512 && poll_wait_ms(cfd, sys::POLLIN, deadline) > 0 {
        let cap = (511 - buf.len()).min(tmp.len());
        let n = sys::read_fd(cfd, &mut tmp[..cap]);
        if n > 0 {
            buf.extend_from_slice(&tmp[..n as usize]);
            if buf.contains(&b'\n') {
                break;
            }
        } else if n == 0 {
            break;
        } else {
            let err = sys::last_errno();
            if err != sys::EINTR && err != sys::EAGAIN && err != sys::EWOULDBLOCK {
                return None;
            }
        }
    }
    if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        buf.truncate(pos);
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    if buf.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

impl EventLoop {
    pub fn new(wl: Option<WlWindow>) -> Self {
        Self::with_shared(wl.map(|w| Rc::new(RefCell::new(w))), LoopControl::new())
    }

    pub fn with_shared(wl: Option<Rc<RefCell<WlWindow>>>, ctrl: LoopControl) -> Self {
        #[allow(unused_mut)]
        let mut ev = Self {
            wl,
            ui: None,
            draw_cb: None,
            render_cb: None,
            before_poll_cb: None,
            sigchld_cb: None,
            fds: Vec::new(),
            next_watch_id: 1,
            timers: core::array::from_fn(|_| None),
            next_timer_id: 1,
            ctrl,
            #[cfg(feature = "inspect")]
            inspect_fd: -1,
            #[cfg(feature = "inspect")]
            inspect_path: PathBuf::new(),
            #[cfg(feature = "inspect")]
            last_canvas_meta: CanvasMeta::default(),
            last_frame_us: 0,
            frame_count: 0,
        };
        #[cfg(feature = "inspect")]
        ev.inspect_open();
        ev
    }

    pub fn control(&self) -> LoopControl {
        self.ctrl.clone()
    }

    #[cfg(feature = "inspect")]
    fn inspect_open(&mut self) {
        if env::var("KBIT_INSPECT").as_deref() != Ok("1") {
            return;
        }
        let path_str = match env::var("XDG_RUNTIME_DIR") {
            Ok(rt) if !rt.is_empty() => format!("{rt}/kbit-inspect-{}.sock", sys::pid()),
            _ => format!("/tmp/kbit-inspect-{}.sock", sys::pid()),
        };
        let path = PathBuf::from(&path_str);
        let Some(c_path) = sys::path_to_cstring(&path) else {
            return;
        };
        let Some(fd) = sys::unix_listen(&c_path, 4) else {
            return;
        };
        self.inspect_fd = fd.into_raw();
        self.inspect_path = path;
    }

    #[cfg(feature = "inspect")]
    fn close_inspect(&mut self) {
        if self.inspect_fd >= 0 {
            sys::close_raw_fd(self.inspect_fd);
            self.inspect_fd = -1;
        }
        if !self.inspect_path.as_os_str().is_empty() {
            if let Some(c_path) = sys::path_to_cstring(&self.inspect_path) {
                sys::unlink_cstr(&c_path);
            }
            self.inspect_path.clear();
        }
    }

    pub fn watch_fd(&mut self, fd: RawFd, events: i16, cb: FdCallback) -> bool {
        if fd < 0 {
            return false;
        }
        if let Some(existing) = self.fds.iter_mut().find(|w| w.fd == fd) {
            existing.events = events;
            existing.cb = cb;
            existing.id = self.next_watch_id;
            self.next_watch_id = self.next_watch_id.wrapping_add(1).max(1);
            return true;
        }
        if self.fds.len() >= LOOP_MAX_FDS {
            return false;
        }
        let id = self.next_watch_id;
        self.next_watch_id = self.next_watch_id.wrapping_add(1).max(1);
        self.fds.push(WatchFd {
            id,
            fd,
            events,
            cb,
        });
        true
    }

    pub fn unwatch_fd(&mut self, fd: RawFd) {
        if fd < 0 {
            return;
        }
        if let Some(pos) = self.fds.iter().position(|w| w.fd == fd) {
            self.fds.swap_remove(pos);
        }
    }

    pub fn clear_fds(&mut self) {
        self.fds.clear();
    }

    pub fn add_timer(&mut self, delay_ms: i64, interval_ms: i64, cb: TimerCallback) -> i32 {
        if delay_ms < 0 {
            return -1;
        }
        for slot in &mut self.timers {
            if slot.is_some() {
                continue;
            }
            let id = if self.next_timer_id > 0 {
                self.next_timer_id
            } else {
                1
            };
            self.next_timer_id = if id == i32::MAX { 1 } else { id + 1 };
            *slot = Some(TimerSlot {
                id,
                due_ms: now_ms().saturating_add(delay_ms),
                interval_ms: interval_ms.max(0),
                cb,
            });
            return id;
        }
        -1
    }

    pub fn cancel_timer(&mut self, timer_id: i32) {
        if timer_id <= 0 {
            return;
        }
        for slot in &mut self.timers {
            if slot.as_ref().is_some_and(|t| t.id == timer_id) {
                *slot = None;
                return;
            }
        }
    }

    pub fn set_sigchld(&mut self, cb: Option<SigchldCallback>) {
        self.sigchld_cb = cb;
    }

    pub fn set_render_cb(&mut self, cb: RenderCallback) {
        self.render_cb = Some(cb);
    }

    pub fn set_before_poll_cb(&mut self, cb: BeforePollCallback) {
        self.before_poll_cb = Some(cb);
    }

    pub fn set_ui(&mut self, ui: Ui, draw_cb: DrawCallback) {
        self.set_ui_shared(Rc::new(RefCell::new(ui)), draw_cb);
    }

    pub fn set_ui_shared(&mut self, ui: Rc<RefCell<Ui>>, draw_cb: DrawCallback) {
        if let Some(ref wl) = self.wl {
            let mut u = ui.borrow_mut();
            if u.clipboard.is_none() {
                u.set_clipboard(Some(Box::new(WlClipboard {
                    wl: wl.clone(),
                    primary: false,
                })));
            }
            if u.primary.is_none() {
                u.set_primary(Some(Box::new(WlClipboard {
                    wl: wl.clone(),
                    primary: true,
                })));
            }
        }
        self.ui = Some(ui);
        self.draw_cb = Some(draw_cb);
    }

    pub fn mark_dirty(&mut self) {
        self.ctrl.mark_dirty();
    }

    pub fn is_dirty(&self) -> bool {
        self.ctrl.is_dirty()
    }

    pub fn quit(&mut self) {
        self.ctrl.quit();
    }

    pub fn running(&self) -> bool {
        self.ctrl.running()
    }

    pub fn last_frame_us(&self) -> i64 {
        self.last_frame_us
    }

    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    #[cfg(feature = "inspect")]
    fn inspect_dummy_frame(&mut self) {
        let (Some(ui_rc), Some(draw_cb)) = (self.ui.as_ref(), self.draw_cb.as_mut()) else {
            return;
        };
        let meta = self.last_canvas_meta;
        let mut empty = [];
        let canvas = Canvas::new(&mut empty, meta.w, meta.h, meta.stride, meta.scale.max(1));
        let mut ui = ui_rc.borrow_mut();
        let mut frame = ui.begin(canvas, now_ms());
        draw_cb(&mut frame);
        frame.end();
    }

    #[cfg(feature = "inspect")]
    fn inspect_resolve_xy(&self, arg: &str) -> Option<(i32, i32)> {
        let mut parts = arg.split_whitespace();
        if let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next())
            && let (Ok(x), Ok(y)) = (a.parse::<i32>(), b.parse::<i32>())
        {
            return Some((x, y));
        }
        let ui_rc = self.ui.as_ref()?;
        let ui = ui_rc.borrow();
        let node = ui.find_node(arg)?;
        Some((node.rect.x + node.rect.w / 2, node.rect.y + node.rect.h / 2))
    }

    #[cfg(feature = "inspect")]
    fn inspect_click(&mut self, x: i32, y: i32, btn: u32, count: i32) {
        let Some(ui_rc) = self.ui.clone() else {
            return;
        };
        {
            let mut ui = ui_rc.borrow_mut();
            if count > 1 {
                ui.set_time(now_ms());
            }
            ui.mouse_move(x, y);
        }
        for _ in 0..count {
            ui_rc.borrow_mut().mouse_button(x, y, btn, true);
            self.inspect_dummy_frame();
            ui_rc.borrow_mut().mouse_button(x, y, btn, false);
            if count > 1 || btn != BTN_LEFT {
                self.inspect_dummy_frame();
            }
        }
        self.ctrl.mark_dirty();
    }

    #[cfg(feature = "inspect")]
    fn inspect_send_info(&self, cfd: RawFd) {
        let (pw, ph, s120, sc, lw, lh, uses_csd) = if let Some(ref wl_rc) = self.wl {
            let wl = wl_rc.borrow();
            let (pw, ph, s120, sc) = wl.get_size();
            let (lw, lh) = wl.logical_size();
            (pw, ph, s120, sc, lw, lh, wl.uses_csd())
        } else if self.ui.is_some() {
            let m = self.last_canvas_meta;
            let sc = m.scale.max(1);
            (m.w, m.h, sc * 120, sc, m.w / sc, m.h / sc, false)
        } else {
            (0, 0, 120, 1, 0, 0, false)
        };

        let (node_count, overflow_count, focus_id, modal_depth, overlay_depth, wants_redraw) =
            if let Some(ref ui_rc) = self.ui {
                let ui = ui_rc.borrow();
                (
                    ui.nodes().len(),
                    ui.overflow_count(),
                    ui.focused_id().to_string(),
                    ui.modal_depth,
                    ui.overlay_depth,
                    ui.wants_redraw(),
                )
            } else {
                (0, 0, String::new(), 0, 0, false)
            };

        let mut out = String::with_capacity(512);
        let _ = write!(
            out,
            "{{\"version\":\"{}\",\"pid\":{},\"width\":{},\"height\":{},\"logical_width\":{},\"logical_height\":{},\"scale_120\":{},\"scale\":{},\"uses_csd\":{},\"node_count\":{},\"max_nodes\":{},\"node_overflow_count\":{},\"focus_id\":\"",
            VERSION_STR,
            sys::pid(),
            pw,
            ph,
            lw,
            lh,
            s120,
            sc,
            if uses_csd { "true" } else { "false" },
            node_count,
            UI_MAX_NODES,
            overflow_count
        );
        json_escape_into(&mut out, &focus_id);
        let _ = writeln!(
            out,
            "\",\"modal_depth\":{},\"overlay_depth\":{},\"wants_redraw\":{},\"frame_count\":{},\"last_frame_us\":{}}}",
            modal_depth,
            overlay_depth,
            if wants_redraw { "true" } else { "false" },
            self.frame_count,
            self.last_frame_us
        );
        write_all_fd(cfd, out.as_bytes());
    }

    #[cfg(feature = "inspect")]
    fn inspect_send_lint(&self, cfd: RawFd) {
        let Some(ref ui_rc) = self.ui else {
            return;
        };
        let ui = ui_rc.borrow();
        let mut issues: Vec<LintIssue> = Vec::with_capacity(32);
        let total = test_harness::lint_into(&ui, &mut issues, 32);
        let mut out = String::with_capacity(1024);
        let _ = write!(out, "{{\"count\":{},\"issues\":[", total);
        for (i, iss) in issues.iter().take(32).enumerate() {
            let saved = out.len();
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"kind\":{},\"a\":\"", iss.kind as i32);
            json_escape_into(&mut out, iss.id_a.as_str());
            out.push_str("\",\"b\":\"");
            json_escape_into(&mut out, iss.id_b.as_str());
            out.push_str("\",\"detail\":\"");
            json_escape_into(&mut out, iss.detail.as_str());
            out.push_str("\"}");
            if out.len() + 4 > 8192 {
                out.truncate(saved);
                break;
            }
        }
        out.push_str("]}\n");
        write_all_fd(cfd, out.as_bytes());
    }

    #[cfg(feature = "inspect")]
    fn handle_inspect_client(&mut self, cfd: sys::OwnedFd) {
        let fd = cfd.raw();
        let Some(cmd) = read_inspect_cmd(fd) else {
            return;
        };

        let mut resp: Option<&'static str> = Some("ERR unknown\n");
        if cmd == "INFO" {
            self.inspect_send_info(fd);
            resp = None;
        } else if cmd == "TREE" && self.ui.is_some() {
            let mut json = {
                let ui = self.ui.as_ref().unwrap().borrow();
                test_harness::tree_json(&ui)
            };
            json.push('\n');
            write_all_fd(fd, json.as_bytes());
            resp = None;
        } else if cmd == "LINT" {
            if self.ui.is_some() {
                self.inspect_send_lint(fd);
            } else {
                write_all_fd(fd, b"{\"count\":0,\"issues\":[]}\n");
            }
            resp = None;
        } else if cmd == "QUIT" {
            self.ctrl.quit();
            resp = Some("OK\n");
        } else if self.ui.is_some()
            && (cmd.starts_with("CLICK ")
                || cmd.starts_with("DBLCLICK ")
                || cmd.starts_with("RCLICK ")
                || cmd.starts_with("MOVE "))
        {
            let arg = cmd.split_once(' ').map_or("", |(_, r)| r);
            if let Some((x, y)) = self.inspect_resolve_xy(arg) {
                if cmd.starts_with("MOVE ") {
                    self.ui.as_ref().unwrap().borrow_mut().mouse_move(x, y);
                    self.inspect_dummy_frame();
                    self.ctrl.mark_dirty();
                } else {
                    let btn = if cmd.starts_with("RCLICK ") {
                        BTN_RIGHT
                    } else {
                        BTN_LEFT
                    };
                    let count = if cmd.starts_with("DBLCLICK ") { 2 } else { 1 };
                    self.inspect_click(x, y, btn, count);
                }
                resp = Some("OK\n");
            } else {
                resp = Some("ERR not_found\n");
            }
        } else if let Some(rest) = cmd.strip_prefix("DRAG ")
            && self.ui.is_some()
        {
            let nums: Vec<i32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<i32>().ok())
                .collect();
            if nums.len() >= 4 {
                let (x0, y0, x1, y1) = (nums[0], nums[1], nums[2], nums[3]);
                let steps = nums.get(4).copied().unwrap_or(8).clamp(1, 256);
                {
                    let mut ui = self.ui.as_ref().unwrap().borrow_mut();
                    ui.mouse_move(x0, y0);
                    ui.mouse_button(x0, y0, BTN_LEFT, true);
                }
                self.inspect_dummy_frame();
                for i in 1..=steps {
                    let cx = (x0 as i64 + ((x1 as i64 - x0 as i64) * i as i64) / steps as i64) as i32;
                    let cy = (y0 as i64 + ((y1 as i64 - y0 as i64) * i as i64) / steps as i64) as i32;
                    self.ui.as_ref().unwrap().borrow_mut().mouse_move(cx, cy);
                    self.inspect_dummy_frame();
                }
                self.ui
                    .as_ref()
                    .unwrap()
                    .borrow_mut()
                    .mouse_button(x1, y1, BTN_LEFT, false);
                self.inspect_dummy_frame();
                self.ctrl.mark_dirty();
                resp = Some("OK\n");
            } else {
                resp = Some("ERR bad_drag\n");
            }
        } else if (cmd.starts_with("HSCROLL ") || cmd.starts_with("SCROLL ")) && self.ui.is_some() {
            let horiz = cmd.starts_with("HSCROLL ");
            let arg = if horiz { &cmd[8..] } else { &cmd[7..] };
            let toks: Vec<&str> = arg.split_whitespace().collect();
            let parsed = if horiz {
                if toks.len() == 4 {
                    match (
                        toks[0].parse::<i32>(),
                        toks[1].parse::<i32>(),
                        toks[2].parse::<f64>(),
                        toks[3].parse::<f64>(),
                    ) {
                        (Ok(x), Ok(y), Ok(dx), Ok(dy)) => Some((x, y, dx, dy)),
                        _ => None,
                    }
                } else if toks.len() == 3 {
                    match (
                        self.inspect_resolve_xy(toks[0]),
                        toks[1].parse::<f64>(),
                        toks[2].parse::<f64>(),
                    ) {
                        (Some((x, y)), Ok(dx), Ok(dy)) => Some((x, y, dx, dy)),
                        _ => None,
                    }
                } else {
                    None
                }
            } else if toks.len() == 3 {
                match (
                    toks[0].parse::<i32>(),
                    toks[1].parse::<i32>(),
                    toks[2].parse::<f64>(),
                ) {
                    (Ok(x), Ok(y), Ok(dy)) => Some((x, y, 0.0, dy)),
                    _ => None,
                }
            } else if toks.len() == 2 {
                match (self.inspect_resolve_xy(toks[0]), toks[1].parse::<f64>()) {
                    (Some((x, y)), Ok(dy)) => Some((x, y, 0.0, dy)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some((x, y, dx, dy)) = parsed {
                {
                    let mut ui = self.ui.as_ref().unwrap().borrow_mut();
                    ui.mouse_move(x, y);
                    if horiz {
                        ui.scroll_xy(dx, dy);
                    } else {
                        ui.scroll(dy);
                    }
                }
                self.inspect_dummy_frame();
                self.ctrl.mark_dirty();
                resp = Some("OK\n");
            } else {
                resp = Some(if horiz {
                    "ERR bad_hscroll\n"
                } else {
                    "ERR bad_scroll\n"
                });
            }
        } else if let Some(rest) = cmd.strip_prefix("KEY ")
            && self.ui.is_some()
        {
            let mut toks = rest.split_whitespace();
            let sym = toks.next().and_then(parse_hex_u32);
            let mods = toks.next().and_then(parse_hex_u32).unwrap_or(0);
            if let Some(sym) = sym {
                self.ui.as_ref().unwrap().borrow_mut().key(sym, mods, "");
                self.ctrl.mark_dirty();
                resp = Some("OK\n");
            } else {
                resp = Some("ERR bad_key\n");
            }
        } else if let Some(rest) = cmd.strip_prefix("TYPE ")
            && self.ui.is_some()
        {
            let mut buf = [0u8; 4];
            for ch in rest.chars() {
                let s = ch.encode_utf8(&mut buf);
                self.ui
                    .as_ref()
                    .unwrap()
                    .borrow_mut()
                    .key(ch as u32, 0, s);
                self.inspect_dummy_frame();
            }
            self.ctrl.mark_dirty();
            resp = Some("OK\n");
        } else if let Some(path_str) = cmd.strip_prefix("SNAP ")
            && self.ui.is_some()
            && self.draw_cb.is_some()
        {
            let (pw, ph, sc) = if let Some(ref wl_rc) = self.wl {
                let (pw, ph, _, sc) = wl_rc.borrow().get_size();
                (pw, ph, sc)
            } else if self.last_canvas_meta.w > 0 && self.last_canvas_meta.h > 0 {
                (
                    self.last_canvas_meta.w,
                    self.last_canvas_meta.h,
                    self.last_canvas_meta.scale.max(1),
                )
            } else {
                (800, 600, 1)
            };
            let mut ok = false;
            if pw > 0 && ph > 0 && pw <= 16384 && ph <= 16384 {
                let mut tmp = vec![0u32; (pw as usize) * (ph as usize)];
                {
                    let ui_rc = self.ui.as_ref().unwrap();
                    let draw_cb = self.draw_cb.as_mut().unwrap();
                    let mut ui = ui_rc.borrow_mut();
                    let mut frame = ui.begin(Canvas::new(&mut tmp, pw, ph, pw, sc), now_ms());
                    draw_cb(&mut frame);
                    frame.end();
                }
                ok = test_harness::png_write(Path::new(path_str), &tmp, pw, ph, pw);
            }
            resp = Some(if ok { "OK\n" } else { "ERR snap_failed\n" });
        }

        if let Some(r) = resp {
            write_all_fd(fd, r.as_bytes());
        }
    }

    fn render_ui_frame(&mut self) {
        let (Some(wl_rc), Some(ui_rc), Some(draw_cb)) =
            (self.wl.as_ref(), self.ui.as_ref(), self.draw_cb.as_mut())
        else {
            return;
        };
        let Some((slot_idx, mut shm_map, meta)) = wl_rc.borrow_mut().begin_frame_take() else {
            return;
        };

        let t0 = sys::now_mono_us();
        let (cursor, ime_active, ime_rect, wants_redraw) = {
            let canvas = Canvas::new(
                shm_map.as_mut_slice(),
                meta.phys_w,
                meta.phys_h,
                meta.stride_px,
                meta.ui_scale,
            );
            #[cfg(feature = "inspect")]
            {
                self.last_canvas_meta = canvas.meta();
            }
            let mut ui = ui_rc.borrow_mut();
            let mut frame = ui.begin(canvas, now_ms());
            draw_cb(&mut frame);
            frame.end();
            (
                ui.cursor(),
                ui.ime_want_active,
                ui.ime_rect,
                ui.wants_redraw(),
            )
        };

        {
            let mut wl = wl_rc.borrow_mut();
            wl.set_cursor(cursor);
            if ime_active {
                let (lw, lh) = wl.logical_size();
                let (mut ix, mut iy, mut iw, mut ih) =
                    (ime_rect.x, ime_rect.y, ime_rect.w, ime_rect.h);
                if meta.phys_w > 0 && meta.phys_h > 0 && lw > 0 && lh > 0 {
                    ix = (((ix as i64) * (lw as i64) + (meta.phys_w as i64) / 2)
                        / (meta.phys_w as i64)) as i32;
                    iy = (((iy as i64) * (lh as i64) + (meta.phys_h as i64) / 2)
                        / (meta.phys_h as i64)) as i32;
                    iw = (((iw as i64) * (lw as i64) + (meta.phys_w as i64) / 2)
                        / (meta.phys_w as i64)) as i32;
                    ih = (((ih as i64) * (lh as i64) + (meta.phys_h as i64) / 2)
                        / (meta.phys_h as i64)) as i32;
                    if ime_rect.w > 0 && iw < 1 {
                        iw = 1;
                    }
                    if ime_rect.h > 0 && ih < 1 {
                        ih = 1;
                    }
                }
                wl.text_input_enable(true, ix, iy, iw, ih);
            } else {
                wl.text_input_enable(false, 0, 0, 0, 0);
            }
            let _ = wl.end_frame_restore(slot_idx, shm_map);
        }

        let dt = sys::now_mono_us() - t0;
        self.last_frame_us = dt.max(0);
        self.frame_count = self.frame_count.wrapping_add(1);
        self.ctrl.dirty.set(wants_redraw);
    }

    fn compute_timeout(&self, mut timeout: i32, now: i64) -> (i32, Option<i64>) {
        let mut ui_wake: Option<i64> = None;
        let can_draw_ui = self.wl.as_ref().is_none_or(|w| w.borrow().can_draw());
        if let Some(ref wl_rc) = self.wl {
            let rep = wl_rc.borrow().repeat_timeout_ms();
            if rep >= 0 && (timeout < 0 || rep < timeout) {
                timeout = rep;
            }
        }
        if can_draw_ui
            && let Some(ref ui_rc) = self.ui
        {
            let ut = ui_rc.borrow().next_timer_ms();
            if ut >= 0 {
                ui_wake = Some(now.saturating_add(ut));
                let uti = ut.min(i32::MAX as i64) as i32;
                if timeout < 0 || uti < timeout {
                    timeout = uti;
                }
            }
        }
        for t in self.timers.iter().flatten() {
            let rem = t.due_ms - now;
            let r = if rem <= 0 {
                0
            } else {
                rem.min(i32::MAX as i64) as i32
            };
            if timeout < 0 || r < timeout {
                timeout = r;
            }
        }
        (timeout, ui_wake)
    }

    fn fire_timers(&mut self) {
        let now = now_ms();
        if let Some(ref ui_rc) = self.ui {
            let mut ui = ui_rc.borrow_mut();
            if !ui.toast_msg.is_empty() && ui.toast_until_ms > 0 && now >= ui.toast_until_ms {
                ui.toast_msg.clear();
                ui.toast_until_ms = 0;
                self.ctrl.mark_dirty();
            }
        }
        for timer_slot in &mut self.timers {
            let due = timer_slot.as_ref().is_some_and(|t| now >= t.due_ms);
            if !due {
                continue;
            }
            if let Some(mut slot) = timer_slot.take() {
                let tid = slot.id;
                if slot.interval_ms > 0 {
                    slot.due_ms = now.saturating_add(slot.interval_ms);
                    (slot.cb)(tid);
                    if timer_slot.is_none() {
                        *timer_slot = Some(slot);
                    }
                } else {
                    (slot.cb)(tid);
                }
            }
        }
    }

    fn dispatch_sigchld(&mut self) {
        if SIGCHLD_FLAG.swap(false, Ordering::Relaxed)
            && let Some(ref mut cb) = self.sigchld_cb
        {
            cb();
        }
    }

    fn loop_needs_draw(&self) -> bool {
        let Some(wl_rc) = self.wl.as_ref() else {
            return false;
        };
        if let (Some(ui_rc), Some(_)) = (&self.ui, &self.draw_cb) {
            return (self.ctrl.is_dirty() || ui_rc.borrow().wants_redraw())
                && wl_rc.borrow().can_draw();
        }
        if self.render_cb.is_some() {
            return self.ctrl.is_dirty() && wl_rc.borrow().can_draw();
        }
        false
    }

    fn render_custom_frame(&mut self) {
        let Some(mut cb) = self.render_cb.take() else {
            return;
        };
        self.ctrl.dirty.set(false);
        let t0 = sys::now_mono_us();
        cb();
        let dt = sys::now_mono_us() - t0;
        self.last_frame_us = dt.max(0);
        self.frame_count = self.frame_count.wrapping_add(1);
        self.render_cb = Some(cb);
    }

    fn step_inner(
        &mut self,
        max_timeout_ms: i32,
        after_draw: Option<&mut dyn FnMut(&mut Self)>,
    ) -> i32 {
        if !self.running() {
            return 0;
        }
        self.dispatch_sigchld();
        let mut drew = false;
        if self.loop_needs_draw() {
            if self.ui.is_some() && self.draw_cb.is_some() {
                self.render_ui_frame();
            } else {
                self.render_custom_frame();
            }
            drew = true;
        }
        if drew && let Some(cb) = after_draw {
            cb(self);
        }
        if let Some(mut cb) = self.before_poll_cb.take() {
            cb(self);
            self.before_poll_cb = Some(cb);
        }
        if !self.running() {
            return 0;
        }
        if let Some(ref wl_rc) = self.wl {
            if !wl_rc.borrow_mut().prepare_read() {
                self.ctrl.quit();
                return -1;
            }
            if self.loop_needs_draw() {
                if !wl_rc.borrow_mut().finish_read(false, false) {
                    self.ctrl.quit();
                    return -1;
                }
                return 2;
            }
        }

        let mut pfds = [sys::PollFd::default(); LOOP_MAX_FDS + 2];
        let mut nfds = 0usize;
        let mut wl_idx: Option<usize> = None;
        #[cfg(feature = "inspect")]
        let mut insp_idx: Option<usize> = None;

        if let Some(ref wl_rc) = self.wl {
            let wl = wl_rc.borrow();
            wl_idx = Some(nfds);
            pfds[nfds] = sys::PollFd {
                fd: wl.fd(),
                events: sys::POLLIN | if wl.needs_flush() { sys::POLLOUT } else { 0 },
                revents: 0,
            };
            nfds += 1;
        }
        #[cfg(feature = "inspect")]
        if self.inspect_fd >= 0 {
            insp_idx = Some(nfds);
            pfds[nfds] = sys::PollFd {
                fd: self.inspect_fd,
                events: sys::POLLIN,
                revents: 0,
            };
            nfds += 1;
        }

        let custom_base = nfds;
        let mut snap = [(0u64, -1 as RawFd); LOOP_MAX_FDS];
        let snap_n = self.fds.len().min(LOOP_MAX_FDS);
        for (i, w) in self.fds.iter().take(snap_n).enumerate() {
            snap[i] = (w.id, w.fd);
            pfds[nfds] = sys::PollFd {
                fd: w.fd,
                events: w.events,
                revents: 0,
            };
            nfds += 1;
        }

        let (timeout, ui_wake_at) = self.compute_timeout(max_timeout_ms, now_ms());
        let pr = sys::poll_slice(&mut pfds[..nfds], timeout);
        if pr < 0 {
            if let Some(ref wl_rc) = self.wl {
                let _ = wl_rc.borrow_mut().finish_read(false, false);
            }
            if sys::last_errno() == sys::EINTR {
                self.dispatch_sigchld();
                return if QUIT_FLAG.load(Ordering::Relaxed) { 0 } else { 1 };
            }
            self.ctrl.quit();
            return -1;
        }

        if self.ui.is_some()
            && let Some(wake) = ui_wake_at
            && now_ms() >= wake
        {
            self.ctrl.mark_dirty();
        }
        if let Some(ref wl_rc) = self.wl {
            let (rd, wr) = if let Some(idx) = wl_idx
                && pr > 0
            {
                let rev = pfds[idx].revents;
                (
                    (rev & (sys::POLLIN | sys::POLLHUP | sys::POLLERR)) != 0,
                    (rev & sys::POLLOUT) != 0,
                )
            } else {
                (false, false)
            };
            if !wl_rc.borrow_mut().finish_read(rd, wr) {
                self.ctrl.quit();
                return -1;
            }
            wl_rc.borrow_mut().repeat_tick();
        }
        #[cfg(feature = "inspect")]
        if pr > 0
            && let Some(idx) = insp_idx
            && (pfds[idx].revents & sys::POLLIN) != 0
        {
            loop {
                match sys::unix_accept_nonblock(self.inspect_fd) {
                    Ok(cfd) => self.handle_inspect_client(cfd),
                    Err(e) if e == sys::EINTR => continue,
                    Err(_) => break,
                }
            }
        }
        if pr > 0 {
            for (i, &(watch_id, fd)) in snap.iter().take(snap_n).enumerate() {
                let rev = pfds[custom_base + i].revents;
                if rev == 0 {
                    continue;
                }
                if let Some(w) = self.fds.iter_mut().find(|w| w.id == watch_id) {
                    (w.cb)(fd, rev);
                }
            }
        }
        self.dispatch_sigchld();
        self.fire_timers();
        if self.running() { 1 } else { 0 }
    }

    pub fn step(&mut self, max_timeout_ms: i32) -> i32 {
        self.step_inner(max_timeout_ms, None).min(1)
    }

    pub fn run_with<F: FnMut(&mut Self)>(&mut self, mut on_step: F) -> i32 {
        QUIT_FLAG.store(false, Ordering::Relaxed);
        SIGCHLD_FLAG.store(false, Ordering::Relaxed);

        let sigs = [sys::SIGTERM, sys::SIGINT, sys::SIGCHLD, sys::SIGPIPE];
        let mut old_sa = [None; 4];
        for (i, &sig) in sigs.iter().enumerate() {
            let handler = match i {
                0 | 1 => on_term_sig as *const () as usize,
                2 => on_chld_sig as *const () as usize,
                _ => sys::SIG_IGN,
            };
            let flags = if i == 2 { sys::SA_NOCLDSTOP } else { 0 };
            old_sa[i] = sys::install_sigaction(sig, handler, flags);
        }

        let mut rc = 0;
        while self.running() {
            let s = self.step_inner(-1, Some(&mut on_step));
            if s <= 0 {
                if s < 0 {
                    rc = -1;
                }
                break;
            }
            if s == 1 {
                on_step(self);
            }
        }

        for (i, &sig) in sigs.iter().enumerate() {
            if let Some(ref old) = old_sa[i] {
                sys::restore_sigaction(sig, old);
            }
        }
        rc
    }

    pub fn run(&mut self) -> i32 {
        self.run_with(|_| {})
    }
}

impl FdLoop for EventLoop {
    fn fd_watch(&mut self, fd: RawFd, events: i16, cb: FdCallback) -> bool {
        self.watch_fd(fd, events, cb)
    }

    fn fd_unwatch(&mut self, fd: RawFd) {
        self.unwatch_fd(fd);
    }

    fn fd_control(&self) -> LoopControl {
        self.control()
    }
}

pub fn handle_csd_resize(frame: &mut UiFrame<'_, '_>, wl: &mut WlWindow) -> ResizeEdge {
    if !wl.uses_csd() || wl.is_fullscreen() || wl.is_maximized() {
        return ResizeEdge::None;
    }
    if !frame.ui.mouse_in
        || !frame.ui.active_id.is_empty()
        || !frame.ui.scroll_drag_id.is_empty()
        || !frame.ui.resize_id.is_empty()
        || frame.ui.dnd_active
        || frame.ui.prev_modal_active
        || frame.ui.prev_overlay_active
    {
        return ResizeEdge::None;
    }
    let meta = frame.canvas_meta();
    let border = frame.sc_px(5);
    let edge = csd_resize_edge(frame.ui.mouse_x, frame.ui.mouse_y, meta.w, meta.h, border);
    if edge != ResizeEdge::None {
        frame.ui.cursor = csd_resize_cursor(edge);
        if frame.ui.mouse_pressed {
            wl.start_resize(edge);
            frame.ui.mouse_pressed = false;
            frame.ui.mouse_pressed_mask &= !btn_bit(BTN_LEFT);
        }
    }
    edge
}

pub fn handle_csd_control(
    frame: &mut UiFrame<'_, '_>,
    wl: &mut WlWindow,
    ctrl: &LoopControl,
    title: &str,
) {
    if !wl.uses_csd() || wl.is_fullscreen() {
        return;
    }
    let edge = handle_csd_resize(frame, wl);
    match frame.csd_titlebar(title, wl.is_maximized()) {
        CsdAction::Close => ctrl.quit(),
        CsdAction::Maximize => wl.toggle_maximize(),
        CsdAction::Minimize => wl.minimize(),
        CsdAction::Move => wl.start_move(),
        CsdAction::None => {}
    }
    if edge != ResizeEdge::None {
        frame.ui.cursor = csd_resize_cursor(edge);
    }
}

pub fn handle_csd(
    frame: &mut UiFrame<'_, '_>,
    wl: &mut WlWindow,
    ev_loop: &mut EventLoop,
    title: &str,
) {
    let ctrl = ev_loop.control();
    handle_csd_control(frame, wl, &ctrl, title);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_and_fd_watch_dispatch() {
        let mut ev = EventLoop::new(None);
        let fired = Rc::new(Cell::new(0i32));
        let fired_c = fired.clone();
        let tid = ev.add_timer(
            0,
            0,
            Box::new(move |id| {
                assert!(id > 0);
                fired_c.set(fired_c.get() + 1);
            }),
        );
        assert!(tid > 0);

        let (rfd, wfd) = sys::pipe2_cloexec_nonblock().expect("pipe");
        let got_pipe = Rc::new(Cell::new(false));
        let got_pipe_c = got_pipe.clone();
        assert!(ev.watch_fd(
            rfd.raw(),
            sys::POLLIN,
            Box::new(move |fd, rev| {
                if (rev & sys::POLLIN) != 0 {
                    let mut b = [0u8; 8];
                    let n = sys::read_fd(fd, &mut b);
                    if n > 0 {
                        got_pipe_c.set(true);
                    }
                }
            })
        ));
        assert_eq!(sys::write_fd(wfd.raw(), b"hi"), 2);

        assert_eq!(ev.step(50), 1);
        assert_eq!(fired.get(), 1);
        assert!(got_pipe.get());

        ev.unwatch_fd(rfd.raw());
        ev.quit();
        assert!(!ev.running());
    }

    #[test]
    fn timer_cancel_and_overflow_safe() {
        let mut ev = EventLoop::new(None);
        let fired = Rc::new(Cell::new(false));
        let fired_c = fired.clone();
        let tid = ev.add_timer(
            i64::MAX,
            0,
            Box::new(move |_| fired_c.set(true)),
        );
        assert!(tid > 0);
        ev.cancel_timer(tid);
        assert_eq!(ev.step(0), 1);
        assert!(!fired.get());
    }

    #[test]
    fn expired_toast_clears_without_rendered_frame() {
        let mut ev = EventLoop::new(None);
        let ui = Rc::new(RefCell::new(Ui::new()));
        {
            let mut u = ui.borrow_mut();
            u.set_time(now_ms());
            u.toast("expired", 5);
        }
        ev.set_ui_shared(ui.clone(), Box::new(|_| {}));
        sys::sleep_ms(12);
        assert_eq!(ev.step(0), 1);
        assert!(ui.borrow().toast_msg.is_empty());
        assert_eq!(ui.borrow().toast_until_ms, 0);
        assert_eq!(ui.borrow().next_timer_ms(), -1);
    }

    #[cfg(feature = "inspect")]
    #[test]
    fn inspect_socket_info_and_quit() {
        let mut ev = EventLoop::new(None);
        let spath = PathBuf::from(format!("/tmp/kbit-rs-inspect-test-{}.sock", sys::pid()));
        let c_path = sys::path_to_cstring(&spath).expect("cstr");
        let lfd = sys::unix_listen(&c_path, 4).expect("listen");
        ev.inspect_fd = lfd.into_raw();
        ev.inspect_path = spath.clone();

        let cli = sys::unix_connect(&c_path).expect("connect");
        assert!(sys::send_nosigpipe(cli.raw(), b"INFO\n") > 0);
        assert_eq!(ev.step(50), 1);
        let mut resp = [0u8; 512];
        let n = sys::read_fd(cli.raw(), &mut resp);
        assert!(n > 0);
        let txt = String::from_utf8_lossy(&resp[..n as usize]);
        assert!(txt.contains("\"version\":\"0.5.0\""));
        drop(cli);

        let cli2 = sys::unix_connect(&c_path).expect("connect quit");
        assert!(sys::send_nosigpipe(cli2.raw(), b"QUIT\n") > 0);
        assert_eq!(ev.step(50), 0);
        assert!(!ev.running());
    }

    #[cfg(feature = "inspect")]
    #[test]
    fn json_escape_preserves_utf8_and_escapes_control_chars() {
        let mut out = String::new();
        json_escape_into(&mut out, "café 日本語 🚀 \"a\\b\"\n\t\x01");
        assert_eq!(out, "café 日本語 🚀 \\\"a\\\\b\\\"\\n\\t\\u0001");
    }

    #[cfg(feature = "inspect")]
    #[test]
    fn inspect_key_accepts_0x_prefix_and_mods() {
        let mut ev = EventLoop::new(None);
        let ui = Rc::new(RefCell::new(Ui::new()));
        ev.set_ui_shared(ui.clone(), Box::new(|_| {}));
        let spath = PathBuf::from(format!("/tmp/kbit-rs-inspect-key-{}.sock", sys::pid()));
        let c_path = sys::path_to_cstring(&spath).expect("cstr");
        let lfd = sys::unix_listen(&c_path, 4).expect("listen");
        ev.inspect_fd = lfd.into_raw();
        ev.inspect_path = spath;

        let cli = sys::unix_connect(&c_path).expect("connect");
        assert!(sys::send_nosigpipe(cli.raw(), b"KEY 0xff0d 0x4\n") > 0);
        assert_eq!(ev.step(50), 1);
        let mut resp = [0u8; 64];
        let n = sys::read_fd(cli.raw(), &mut resp);
        assert!(n > 0);
        assert_eq!(&resp[..n as usize], b"OK\n");
        assert_eq!(ui.borrow().key_sym, 0xff0d);
        assert_eq!(ui.borrow().key_mods, 0x4);
    }

    #[cfg(feature = "inspect")]
    #[test]
    fn inspect_lint_without_ui_returns_zero_issues() {
        let mut ev = EventLoop::new(None);
        let spath = PathBuf::from(format!("/tmp/kbit-rs-inspect-mode2-{}.sock", sys::pid()));
        let c_path = sys::path_to_cstring(&spath).expect("cstr");
        let lfd = sys::unix_listen(&c_path, 4).expect("listen");
        ev.inspect_fd = lfd.into_raw();
        ev.inspect_path = spath;

        let cli = sys::unix_connect(&c_path).expect("connect");
        assert!(sys::send_nosigpipe(cli.raw(), b"LINT\n") > 0);
        assert_eq!(ev.step(50), 1);
        let mut resp = [0u8; 64];
        let n = sys::read_fd(cli.raw(), &mut resp);
        assert!(n > 0);
        assert_eq!(&resp[..n as usize], b"{\"count\":0,\"issues\":[]}\n");
    }
}
