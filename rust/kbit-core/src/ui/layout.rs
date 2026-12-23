use crate::types::{CanvasState, Grid, LayoutDir, Rect};
use crate::ui::UiFrame;

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub fn vbox_begin(&mut self, id: &str, w: i32, h: i32, pad: i32, gap: i32) {
        self.push_box(id, w, h, pad, gap, LayoutDir::VBox, false, 0, false, 0);
    }

    pub fn vbox_end(&mut self) {
        self.pop_box();
    }

    pub fn hbox_begin(&mut self, id: &str, w: i32, h: i32, pad: i32, gap: i32) {
        self.push_box(id, w, h, pad, gap, LayoutDir::HBox, false, 0, false, 0);
    }

    pub fn hbox_end(&mut self) {
        self.pop_box();
    }

    pub fn topbar_begin(&mut self, id: &str, h_log: i32) {
        let _ = (id, h_log);
    }

    pub fn topbar_end(&mut self) {}

    pub fn statusbar_begin(&mut self, id: &str, h_log: i32) {
        let _ = (id, h_log);
    }

    pub fn statusbar_end(&mut self) {}

    pub fn body_begin(&mut self, id: &str, reserve_bottom_log: i32, pad_log: i32, gap_log: i32) {
        let _ = (id, reserve_bottom_log, pad_log, gap_log);
    }

    pub fn body_end(&mut self) {}

    pub fn row_begin(&mut self, id: &str, h_log: i32, gap_log: i32) {
        let _ = (id, h_log, gap_log);
    }

    pub fn row_end(&mut self) {}

    #[allow(clippy::too_many_arguments)]
    pub fn panel_begin(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        pad: i32,
        gap: i32,
        bg: u32,
        bdr: u32,
    ) {
        self.push_box(id, w, h, pad, gap, LayoutDir::VBox, true, bg, true, bdr);
    }

    pub fn panel_end(&mut self) {
        self.pop_box();
    }

    pub fn split_begin(&mut self, id: &str, vertical: bool, ratio: f32, gap: i32) {
        let _ = (id, vertical, ratio, gap);
    }

    pub fn split_begin_drag(
        &mut self,
        id: &str,
        vertical: bool,
        ratio: &mut f32,
        min_frac: f32,
        max_frac: f32,
        gap: i32,
    ) -> bool {
        let _ = (id, vertical, ratio, min_frac, max_frac, gap);
        false
    }

    pub fn split_next(&mut self) {}

    pub fn split_end(&mut self) {}

    pub fn grid_begin(
        &mut self,
        id: &str,
        g: &mut Grid,
        cols: i32,
        gap_log: i32,
        row_h_log: i32,
    ) {
        let _ = (id, g, cols, gap_log, row_h_log);
    }

    pub fn grid_cell(&mut self, g: &mut Grid, colspan: i32) -> Rect {
        let _ = (g, colspan);
        Rect::ZERO
    }

    pub fn grid_end(&mut self, g: &mut Grid) {
        let _ = g;
    }

    pub fn canvas_begin(&mut self, id: &str, w: i32, h: i32) -> Option<CanvasState> {
        let _ = (id, w, h);
        None
    }

    pub fn canvas_end(&mut self) {}

    pub fn spacer(&mut self, size_log: i32) {
        let _ = size_log;
    }

    pub fn spacer_flex(&mut self, reserve_tail_px: i32) {
        let _ = reserve_tail_px;
    }

    pub fn divider(&mut self) {}

    pub fn measure_button_w(&self, label: &str) -> i32 {
        let _ = label;
        0
    }

    pub fn measure_badge_w(&self, text: &str) -> i32 {
        let _ = text;
        0
    }

    pub fn alloc_rect(&mut self, w: i32, h: i32) -> Rect {
        let _ = (w, h);
        Rect::ZERO
    }

    pub fn register_custom(
        &mut self,
        id: &str,
        label: &str,
        r: Rect,
        interactive: bool,
    ) -> (Option<usize>, bool, bool) {
        let _ = (id, label, r, interactive);
        (None, false, false)
    }

    #[allow(dead_code)]
    pub(crate) fn push_layout(
        &mut self,
        r: Rect,
        pad: i32,
        gap: i32,
        dir: LayoutDir,
        node_idx: i32,
    ) -> bool {
        let _ = (r, pad, gap, dir, node_idx);
        false
    }

    #[allow(dead_code)]
    pub(crate) fn pop_layout(&mut self) {}

    #[allow(dead_code)]
    pub(crate) fn alloc_labeled_ctrl(&mut self, label: &str, ctrl_w: i32, ctrl_h: i32) -> (Rect, Rect) {
        let _ = (label, ctrl_w, ctrl_h);
        (Rect::ZERO, Rect::ZERO)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_box(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        pad_log: i32,
        gap_log: i32,
        dir: LayoutDir,
        draw_bg: bool,
        bg: u32,
        draw_bdr: bool,
        bdr: u32,
    ) {
        let _ = (id, w, h, pad_log, gap_log, dir, draw_bg, bg, draw_bdr, bdr);
    }

    pub(crate) fn pop_box(&mut self) {}
}
