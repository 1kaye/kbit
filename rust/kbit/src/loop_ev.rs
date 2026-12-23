use crate::wl::WlWindow;
use kbit_core::{Ui, UiFrame};
use std::os::fd::RawFd;

pub type FdCallback = Box<dyn FnMut(RawFd, i16)>;
pub type TimerCallback = Box<dyn FnMut(i32)>;
pub type SigchldCallback = Box<dyn FnMut()>;
pub type DrawCallback = Box<dyn FnMut(&mut UiFrame<'_, '_>)>;

pub struct EventLoop {
    dirty: bool,
    running: bool,
    last_frame_us: i64,
    frame_count: u64,
}

impl EventLoop {
    pub fn new(wl: Option<WlWindow>) -> Self {
        let _ = wl;
        Self {
            dirty: true,
            running: true,
            last_frame_us: 0,
            frame_count: 0,
        }
    }

    pub fn watch_fd(&mut self, fd: RawFd, events: i16, cb: FdCallback) -> bool {
        let _ = (fd, events, cb);
        false
    }

    pub fn unwatch_fd(&mut self, fd: RawFd) {
        let _ = fd;
    }

    pub fn clear_fds(&mut self) {}

    pub fn add_timer(&mut self, delay_ms: i64, interval_ms: i64, cb: TimerCallback) -> i32 {
        let _ = (delay_ms, interval_ms, cb);
        0
    }

    pub fn cancel_timer(&mut self, timer_id: i32) {
        let _ = timer_id;
    }

    pub fn set_sigchld(&mut self, cb: Option<SigchldCallback>) {
        let _ = cb;
    }

    pub fn set_ui(&mut self, ui: Ui, draw_cb: DrawCallback) {
        let _ = (ui, draw_cb);
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn quit(&mut self) {
        self.running = false;
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn last_frame_us(&self) -> i64 {
        self.last_frame_us
    }

    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    pub fn step(&mut self, max_timeout_ms: i32) -> i32 {
        let _ = max_timeout_ms;
        0
    }

    pub fn run(&mut self) -> i32 {
        0
    }
}

pub fn handle_csd(frame: &mut UiFrame<'_, '_>, wl: &mut WlWindow, ev_loop: &mut EventLoop, title: &str) {
    let _ = (frame, wl, ev_loop, title);
}
