use kbit_core::{Cursor, PixFmt, ResizeEdge};
use std::os::fd::RawFd;

#[derive(Clone, Debug, Default)]
pub struct WlConfig {
    pub app_id: String,
    pub title: String,
    pub init_w: i32,
    pub init_h: i32,
    pub min_w: i32,
    pub min_h: i32,
    pub fullscreen: bool,
    pub enable_dnd: bool,
    pub enable_clipboard: bool,
    pub subsurface_mode: bool,
}

#[derive(Default)]
pub struct WlCallbacks {
    pub on_key: Option<Box<dyn FnMut(u32, u32, u32, &str)>>,
    pub on_pointer_move: Option<Box<dyn FnMut(i32, i32)>>,
    pub on_pointer_button: Option<Box<dyn FnMut(i32, i32, u32, bool)>>,
    pub on_pointer_button_time: Option<Box<dyn FnMut(i32, i32, u32, bool, u32)>>,
    pub on_pointer_leave: Option<Box<dyn FnMut()>>,
    pub on_pointer_drag: Option<Box<dyn FnMut(f64, f64)>>,
    pub on_scroll: Option<Box<dyn FnMut(f64, f64, f64)>>,
    pub on_scroll_xy: Option<Box<dyn FnMut(f64, f64, f64, f64)>>,
    pub on_resize: Option<Box<dyn FnMut(i32, i32, i32, i32)>>,
    pub on_drop: Option<Box<dyn FnMut(&[u8])>>,
    pub on_close: Option<Box<dyn FnMut()>>,
    pub on_text_commit: Option<Box<dyn FnMut(&str)>>,
    pub on_text_preedit: Option<Box<dyn FnMut(&str, i32, i32)>>,
}

#[derive(Clone, Copy, Debug)]
pub struct WlContent<'a> {
    pub gen_id: u64,
    pub shm_fd: RawFd,
    pub pixels: Option<&'a [u32]>,
    pub bytes: usize,
    pub buf_w: i32,
    pub buf_h: i32,
    pub fmt: PixFmt,
    pub wl_transform: i32,
    pub src_x: f64,
    pub src_y: f64,
    pub src_w: f64,
    pub src_h: f64,
    pub dst_x: i32,
    pub dst_y: i32,
    pub dst_w: i32,
    pub dst_h: i32,
    pub visible: bool,
}

pub struct WlFrameMeta {
    pub phys_w: i32,
    pub phys_h: i32,
    pub stride_px: i32,
    pub ui_scale: i32,
}

pub struct WlPopup {
    _private: (),
}

impl WlPopup {
    pub fn pixels(&mut self) -> Option<(&mut [u32], WlFrameMeta)> {
        None
    }

    pub fn present(&mut self) -> bool {
        false
    }

    pub fn resize(&mut self, w: i32, h: i32) -> bool {
        let _ = (w, h);
        false
    }
}

pub struct WlWindow {
    _private: (),
}

impl WlWindow {
    pub fn create(cfg: &WlConfig, cbs: WlCallbacks) -> Option<Self> {
        let _ = (cfg, cbs);
        None
    }

    pub fn fd(&self) -> RawFd {
        -1
    }

    pub fn is_configured(&self) -> bool {
        false
    }

    pub fn can_draw(&self) -> bool {
        false
    }

    pub fn needs_flush(&self) -> bool {
        false
    }

    pub fn flush(&mut self) -> bool {
        false
    }

    pub fn prepare_read(&mut self) -> bool {
        false
    }

    pub fn finish_read(&mut self, readable: bool, writable: bool) -> bool {
        let _ = (readable, writable);
        false
    }

    pub fn repeat_next_ms(&self) -> i64 {
        -1
    }

    pub fn repeat_timeout_ms(&self) -> i32 {
        -1
    }

    pub fn repeat_tick(&mut self) {}

    pub fn get_size(&self) -> (i32, i32, i32, i32) {
        (0, 0, 120, 1)
    }

    pub fn logical_size(&self) -> (i32, i32) {
        (0, 0)
    }

    pub fn uses_csd(&self) -> bool {
        false
    }

    pub fn is_fullscreen(&self) -> bool {
        false
    }

    pub fn is_maximized(&self) -> bool {
        false
    }

    pub fn set_title(&mut self, title: &str) {
        let _ = title;
    }

    pub fn set_min_size(&mut self, w: i32, h: i32) {
        let _ = (w, h);
    }

    pub fn set_max_size(&mut self, w: i32, h: i32) {
        let _ = (w, h);
    }

    pub fn set_fullscreen(&mut self, fs: bool) {
        let _ = fs;
    }

    pub fn toggle_fullscreen(&mut self) {}

    pub fn toggle_maximize(&mut self) {}

    pub fn minimize(&mut self) {}

    pub fn start_move(&mut self) {}

    pub fn start_resize(&mut self, edge: ResizeEdge) {
        let _ = edge;
    }

    pub fn set_cursor(&mut self, cursor: Cursor) {
        let _ = cursor;
    }

    pub fn clipboard_read(&mut self, out: &mut String) -> bool {
        let _ = out;
        false
    }

    pub fn clipboard_write(&mut self, utf8: &str) -> bool {
        let _ = utf8;
        false
    }

    pub fn primary_read(&mut self, out: &mut String) -> bool {
        let _ = out;
        false
    }

    pub fn primary_write(&mut self, utf8: &str) -> bool {
        let _ = utf8;
        false
    }

    pub fn export_toplevel(&mut self) -> Option<String> {
        None
    }

    pub fn unexport_toplevel(&mut self) {}

    pub fn text_input_enable(&mut self, enable: bool, x: i32, y: i32, w: i32, h: i32) {
        let _ = (enable, x, y, w, h);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn popup_create(
        &mut self,
        anchor_x: i32,
        anchor_y: i32,
        anchor_w: i32,
        anchor_h: i32,
        w: i32,
        h: i32,
    ) -> Option<WlPopup> {
        let _ = (anchor_x, anchor_y, anchor_w, anchor_h, w, h);
        None
    }

    pub fn begin_frame(&mut self) -> Option<(&mut [u32], WlFrameMeta)> {
        None
    }

    pub fn end_frame(&mut self) -> bool {
        false
    }

    pub fn has_subsurface(&self) -> bool {
        false
    }

    pub fn sub_begin_cpu(&mut self) -> Option<(&mut [u32], i32, i32, i32)> {
        None
    }

    pub fn sub_end_cpu(&mut self) -> bool {
        false
    }

    pub fn sub_set_bg(&mut self, checks: bool, bg_rgb: u32) -> bool {
        let _ = (checks, bg_rgb);
        false
    }

    pub fn sub_overlay_attached(&self, idx: usize) -> bool {
        let _ = idx;
        false
    }

    pub fn sub_begin_overlay(
        &mut self,
        idx: usize,
        pw: i32,
        ph: i32,
    ) -> Option<(&mut [u32], i32)> {
        let _ = (idx, pw, ph);
        None
    }

    pub fn sub_commit_overlay(
        &mut self,
        idx: usize,
        log_x: i32,
        log_y: i32,
        log_w: i32,
        log_h: i32,
    ) -> bool {
        let _ = (idx, log_x, log_y, log_w, log_h);
        false
    }

    pub fn sub_hide_overlay(&mut self, idx: usize) {
        let _ = idx;
    }

    pub fn sub_present(&mut self, content: &WlContent<'_>) -> bool {
        let _ = content;
        false
    }
}
