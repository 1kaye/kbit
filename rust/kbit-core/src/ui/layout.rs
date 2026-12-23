use crate::draw;
use crate::font;
use crate::types::{
    BTN_LEFT, BTN_RIGHT, CanvasState, Cursor, FONT_H, Grid, IdStr, Layout, LayoutDir, Rect,
    UI_MAX_STACK, WidgetKind,
};
use crate::ui::UiFrame;
use crate::ui::core::fmt_id_trunc_suffix;

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub fn vbox_begin(&mut self, id: &str, w: i32, h: i32, pad: i32, gap: i32) {
        self.push_box(id, w, h, pad, gap, LayoutDir::VBox, false, 0, false, 0);
    }

    pub fn vbox_end(&mut self) {
        self.pop_layout();
    }

    pub fn hbox_begin(&mut self, id: &str, w: i32, h: i32, pad: i32, gap: i32) {
        self.push_box(id, w, h, pad, gap, LayoutDir::HBox, false, 0, false, 0);
    }

    pub fn hbox_end(&mut self) {
        self.pop_layout();
    }

    pub fn topbar_begin(&mut self, id: &str, h_log: i32) {
        let h = self.sc_px(if h_log > 0 { h_log } else { 32 });
        let bar_bg = self.ui.theme.bar_bg;
        self.push_box(id, 0, h, 8, 8, LayoutDir::HBox, true, bar_bg, false, 0);
        if self.ui.stack_overflow_depth > 0 {
            return;
        }
        let sc = self.scale();
        let indent = self.sc_px(12);
        let hairline = self.ui.theme.hairline;
        if let Some(lay) = self.ui.stack.last_mut() {
            lay.cur_x = lay.bounds.x.saturating_add(indent);
            let b = lay.bounds;
            self.with_canvas(|c| {
                draw::hline(c, b.x, b.y + b.h - sc, b.w, hairline, sc);
            });
        }
    }

    pub fn topbar_end(&mut self) {
        self.pop_layout();
    }

    pub fn statusbar_begin(&mut self, id: &str, h_log: i32) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            return;
        }
        let meta = self.canvas_meta();
        let sc = meta.scale.max(1);
        let h = self.sc_px(if h_log > 0 { h_log } else { 24 });
        let r = Rect::new(0, meta.h - h, meta.w, h);
        let bar_bg = self.ui.theme.bar_bg;
        let hairline = self.ui.theme.hairline;
        self.with_canvas(|c| {
            draw::rect(c, r, bar_bg);
            draw::hline(c, r.x, r.y, r.w, hairline, sc);
        });
        let nidx = self
            .add_node(id, "", WidgetKind::Container, r, false)
            .map_or(-1, |i| i as i32);
        let pad = self.sc_px(4);
        let gap = self.sc_px(8);
        if self.push_layout(r, pad, gap, LayoutDir::HBox, nidx) {
            let indent = self.sc_px(12);
            if let Some(lay) = self.ui.stack.last_mut() {
                lay.cur_x = r.x.saturating_add(indent);
            }
        }
    }

    pub fn statusbar_end(&mut self) {
        self.pop_layout();
    }

    pub fn body_begin(&mut self, id: &str, reserve_bottom_log: i32, pad_log: i32, gap_log: i32) {
        let Some(&lay) = self.ui.stack.last() else {
            return;
        };
        let res = self.sc_px(reserve_bottom_log.max(0));
        let ah = ((lay.bounds.y as i64) + (lay.bounds.h as i64)
            - (lay.pad as i64)
            - (lay.cur_y as i64)
            - (res as i64))
            .clamp(1, (i32::MAX / 2) as i64) as i32;
        self.push_box(
            id,
            0,
            ah,
            pad_log,
            gap_log,
            LayoutDir::VBox,
            false,
            0,
            false,
            0,
        );
    }

    pub fn body_end(&mut self) {
        self.pop_layout();
    }

    pub fn row_begin(&mut self, id: &str, h_log: i32, gap_log: i32) {
        let h = self.sc_px(if h_log > 0 { h_log } else { 28 });
        self.push_box(id, 0, h, 0, gap_log, LayoutDir::HBox, false, 0, false, 0);
    }

    pub fn row_end(&mut self) {
        self.pop_layout();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn panel_begin(&mut self, id: &str, w: i32, h: i32, pad: i32, gap: i32, bg: u32, bdr: u32) {
        let bg_c = if bg != 0 { bg } else { self.ui.theme.panel_bg };
        let bdr_c = if bdr != 0 {
            bdr
        } else {
            self.ui.theme.hairline
        };
        self.push_box(id, w, h, pad, gap, LayoutDir::VBox, true, bg_c, true, bdr_c);
    }

    pub fn panel_end(&mut self) {
        self.pop_layout();
    }

    #[allow(clippy::too_many_arguments)]
    fn split_begin_impl(
        &mut self,
        id: &str,
        vertical: bool,
        ratio_ptr: Option<&mut f32>,
        init_ratio: f32,
        mut min_f: f32,
        mut max_f: f32,
        gap: i32,
    ) -> bool {
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            return false;
        }
        if !min_f.is_finite() || min_f < 0.05 {
            min_f = 0.05;
        }
        if !max_f.is_finite() || max_f > 0.95 {
            max_f = 0.95;
        }
        if max_f < min_f {
            max_f = min_f;
        }

        let is_drag = ratio_ptr.is_some();
        let old_r = ratio_ptr.as_deref().copied().unwrap_or(init_ratio);
        let mut cur_r = if old_r.is_finite() { old_r } else { 0.5 };
        cur_r = cur_r.clamp(min_f, max_f);

        let sc = self.scale();
        let g = self.sc_px(gap.max(0));
        let r = self.alloc_rect(0, 0);
        let nidx_opt = self.add_node(id, "", WidgetKind::Container, r, false);
        let nidx = nidx_opt.map_or(-1, |i| i as i32);
        let raw = (if vertical { r.h } else { r.w }) - g;
        let span = raw.max(0);

        let mut changed = false;
        let mut hov = false;
        let mut dragging = false;
        let mut hid = IdStr::new();

        if let Some(ratio_ref) = ratio_ptr {
            let cid = nidx_opt.map(|i| self.ui.nodes[i].id);
            hid = fmt_id_trunc_suffix(cid.as_deref().unwrap_or(id), 57, "_split");
            let hh = self.sc_px(3).max(g / 2);
            let mut p0 = ((span as f32) * cur_r) as i32;
            if span > 0 && p0 < 1 {
                p0 = 1;
            }
            if p0 > span {
                p0 = span;
            }
            let hhit = if vertical {
                Rect::new(r.x, r.y + p0 + g / 2 - hh, r.w, hh * 2)
            } else {
                Rect::new(r.x + p0 + g / 2 - hh, r.y, hh * 2, r.h)
            };
            hov = self.hit_visible(hhit.intersect(r));
            dragging = !self.ui.resize_id.is_empty()
                && !hid.is_empty()
                && self.ui.resize_id == hid
                && self.ui.mouse_down;

            if hov && self.ui.mouse_pressed(BTN_LEFT) {
                if self.ui.click_count >= 2 {
                    cur_r = 0.5f32.clamp(min_f, max_f);
                    self.ui.resize_id.clear();
                    dragging = false;
                } else {
                    self.ui.resize_id = hid;
                    self.ui.resize_start_val = cur_r;
                    self.ui.resize_start_px = if vertical {
                        self.ui.mouse_y
                    } else {
                        self.ui.mouse_x
                    };
                    dragging = true;
                }
                self.ui.wants_redraw = true;
            }
            if dragging && self.ui.mouse_down {
                let mc = if vertical {
                    self.ui.mouse_y
                } else {
                    self.ui.mouse_x
                };
                let nr = self.ui.resize_start_val
                    + ((mc - self.ui.resize_start_px) as f32) / (span.max(1) as f32);
                cur_r = nr.clamp(min_f, max_f);
                self.ui.wants_redraw = true;
            }
            if hov || dragging {
                self.ui.cursor = if vertical {
                    Cursor::RowResize
                } else {
                    Cursor::ColResize
                };
            }
            *ratio_ref = cur_r;
            changed = (cur_r - old_r).abs() > 1e-6;
        }

        let mut p1 = ((span as f32) * cur_r) as i32;
        if p1 < 1 {
            p1 = if is_drag {
                if span > 0 { 1 } else { 0 }
            } else {
                1
            };
        }
        if is_drag && p1 > span {
            p1 = span;
        }
        let p2 = ((if vertical { r.h } else { r.w }) - g - p1).max(0);

        let col = if dragging {
            self.ui.theme.accent
        } else if hov {
            self.ui.theme.text_dim
        } else {
            self.ui.theme.hairline
        };
        let th = if hov || dragging { sc * 2 } else { sc };
        let (first, second, hr) = if vertical {
            let f = Rect::new(r.x, r.y, r.w, p1);
            let s = Rect::new(r.x, r.y + p1 + g, r.w, p2);
            let hr = Rect::new(r.x, r.y + p1, r.w, if g > 0 { g } else { sc });
            if is_drag || g > 0 {
                self.with_canvas(|c| {
                    draw::hline(c, r.x, r.y + p1 + g / 2 - (th - sc) / 2, r.w, col, th);
                });
            }
            (f, s, hr)
        } else {
            let f = Rect::new(r.x, r.y, p1, r.h);
            let s = Rect::new(r.x + p1 + g, r.y, p2, r.h);
            let hr = Rect::new(r.x + p1, r.y, if g > 0 { g } else { sc }, r.h);
            if is_drag || g > 0 {
                self.with_canvas(|c| {
                    draw::vline(c, r.x + p1 + g / 2 - (th - sc) / 2, r.y, r.h, col, th);
                });
            }
            (f, s, hr)
        };

        if is_drag
            && let Some(hidx) = self.add_node(
                hid.as_str(),
                "",
                WidgetKind::SplitHandle,
                hr.intersect(r),
                true,
            )
        {
            let nd = &mut self.ui.nodes[hidx];
            nd.hovered = hov;
            nd.active = dragging;
            nd.parent_idx = nidx;
        }
        if self.push_layout(first, 0, 0, LayoutDir::VBox, nidx)
            && let Some(lay) = self.ui.stack.last_mut()
        {
            lay.is_split = true;
            lay.split_second = second;
        }
        changed
    }

    pub fn split_begin(&mut self, id: &str, vertical: bool, ratio: f32, gap: i32) {
        let _ = self.split_begin_impl(id, vertical, None, ratio, 0.05, 0.95, gap);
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
        let init = *ratio;
        self.split_begin_impl(id, vertical, Some(ratio), init, min_frac, max_frac, gap)
    }

    pub fn split_next(&mut self) {
        if self.ui.stack_overflow_depth > 0 {
            return;
        }
        let Some((prev_clip, second)) = self.ui.stack.last().and_then(|l| {
            if l.is_split {
                Some((l.prev_clip, l.split_second))
            } else {
                None
            }
        }) else {
            return;
        };
        self.unclip(prev_clip);
        let _ = self.clip(second);
        let clip = self.canvas_meta().clip;
        if let Some(lay) = self.ui.stack.last_mut() {
            lay.bounds = second;
            lay.clip = clip;
            lay.cur_x = second.x;
            lay.cur_y = second.y;
            lay.is_split = false;
        }
    }

    pub fn split_end(&mut self) {
        self.pop_layout();
    }

    pub fn grid_begin(&mut self, id: &str, g: &mut Grid, cols: i32, gap_log: i32, row_h_log: i32) {
        *g = Grid {
            bounds: Rect::ZERO,
            prev_clip: Rect::ZERO,
            cols: if cols > 0 { cols } else { 1 },
            gap: self.sc_px(gap_log.max(0)),
            row_h: self.sc_px(if row_h_log > 0 { row_h_log } else { 28 }),
            cur_col: 0,
            cur_row: 0,
        };
        let Some(&lay) = self.ui.stack.last() else {
            return;
        };
        let aw =
            ((lay.bounds.x as i64) + (lay.bounds.w as i64) - (lay.pad as i64) - (lay.cur_x as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        let ah =
            ((lay.bounds.y as i64) + (lay.bounds.h as i64) - (lay.pad as i64) - (lay.cur_y as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        g.bounds = Rect::new(lay.cur_x, lay.cur_y, aw, ah);
        g.prev_clip = self.clip(g.bounds);
        let _ = self.add_node(id, "", WidgetKind::Container, g.bounds, false);
    }

    pub fn grid_cell(&mut self, g: &mut Grid, mut colspan: i32) -> Rect {
        if g.cols <= 0 {
            return Rect::ZERO;
        }
        if colspan < 1 {
            colspan = 1;
        }
        if colspan > g.cols {
            colspan = g.cols;
        }
        if g.cur_col + colspan > g.cols {
            g.cur_col = 0;
            g.cur_row += 1;
        }
        let uw = ((g.bounds.w as i64) - (g.gap as i64) * ((g.cols - 1) as i64)).max(0);
        let ec = g.cur_col + colspan;
        let x0 = (g.bounds.x as i64)
            + (uw * (g.cur_col as i64)) / (g.cols as i64)
            + (g.gap as i64) * (g.cur_col as i64);
        let x1 = (g.bounds.x as i64)
            + (uw * (ec as i64)) / (g.cols as i64)
            + (g.gap as i64) * ((ec - 1) as i64);
        let y = (g.bounds.y as i64) + (g.cur_row as i64) * ((g.row_h as i64) + (g.gap as i64));
        let cell = Rect::new(
            x0.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            (x1 - x0).clamp(0, i32::MAX as i64) as i32,
            g.row_h,
        );
        g.cur_col = ec;
        if g.cur_col >= g.cols {
            g.cur_col = 0;
            g.cur_row += 1;
        }
        cell
    }

    pub fn grid_end(&mut self, g: &mut Grid) {
        self.unclip(g.prev_clip);
        let rows = g.cur_row + if g.cur_col > 0 { 1 } else { 0 };
        let th = if rows > 0 {
            rows.saturating_mul(g.row_h)
                .saturating_add((rows - 1).saturating_mul(g.gap))
        } else {
            0
        };
        if let Some(lay) = self.ui.stack.last_mut() {
            if lay.dir == LayoutDir::VBox {
                lay.cur_y =
                    lay.cur_y
                        .saturating_add(th)
                        .saturating_add(if th > 0 { lay.gap } else { 0 });
            } else {
                lay.cur_x = lay.cur_x.saturating_add(g.bounds.w).saturating_add(lay.gap);
            }
        }
    }

    pub fn canvas_begin(&mut self, id: &str, w: i32, h: i32) -> Option<CanvasState> {
        if self.ui.stack.len() >= UI_MAX_STACK {
            return None;
        }
        let r = self.alloc_rect(w, h);
        let nidx_opt = self.add_node(id, "", WidgetKind::Canvas, r, true);
        let nid = nidx_opt.map(|i| self.ui.nodes[i].id);
        let hov = self.hit_visible(r);
        let mut act = nid.is_some_and(|id_s| {
            !self.ui.active_id.is_empty() && !id_s.is_empty() && self.ui.active_id == id_s
        });
        let lp = hov && self.ui.mouse_pressed(BTN_LEFT);
        let rp = hov && self.ui.mouse_pressed(BTN_RIGHT);
        if lp || rp {
            if let Some(id_s) = nid {
                self.ui.active_id = id_s;
                if lp && !id_s.is_empty() {
                    self.ui.set_focus_id(id_s.as_str());
                }
            }
            act = true;
        }
        let drag = act && self.ui.mouse_down_mask != 0;
        let foc = nid.is_some_and(|id_s| self.ui.is_focused(id_s.as_str()));
        if let Some(i) = nidx_opt {
            let nd = &mut self.ui.nodes[i];
            nd.hovered = hov;
            nd.active = drag || lp || rp;
            nd.focused = foc;
        }
        let state = CanvasState {
            rect: r,
            local_mx: self.ui.mouse_x.saturating_sub(r.x),
            local_my: self.ui.mouse_y.saturating_sub(r.y),
            drag_dx: if drag { self.ui.drag_dx() } else { 0 },
            drag_dy: if drag { self.ui.drag_dy() } else { 0 },
            hovered: hov,
            pressed: lp || (act && self.ui.mouse_down(BTN_LEFT)),
            dragging: drag,
            clicked: lp,
            right_clicked: rp,
            double_clicked: lp && self.ui.click_count >= 2,
            scroll_x: if hov { self.ui.scroll_delta_x } else { 0.0 },
            scroll_y: if hov { self.ui.scroll_delta } else { 0.0 },
        };
        let nidx = nidx_opt.map_or(-1, |i| i as i32);
        if r.w > 0 && r.h > 0 && self.push_layout(r, 0, 0, LayoutDir::VBox, nidx) {
            Some(state)
        } else {
            None
        }
    }

    pub fn canvas_end(&mut self) {
        self.pop_layout();
    }

    pub fn spacer(&mut self, size_log: i32) {
        let px = self.sc_px(if size_log > 0 { size_log } else { 8 });
        if let Some(lay) = self.ui.stack.last_mut() {
            if lay.dir == LayoutDir::VBox {
                lay.cur_y = lay.cur_y.saturating_add(px);
            } else {
                lay.cur_x = lay.cur_x.saturating_add(px);
            }
        }
    }

    pub fn spacer_flex(&mut self, reserve_tail_px: i32) {
        let rt = reserve_tail_px.max(0);
        if let Some(lay) = self.ui.stack.last_mut() {
            if lay.dir == LayoutDir::HBox {
                let tx = (lay.bounds.x + lay.bounds.w - lay.pad) - rt;
                if tx > lay.cur_x {
                    lay.cur_x = tx;
                }
            } else {
                let ty = (lay.bounds.y + lay.bounds.h - lay.pad) - rt;
                if ty > lay.cur_y {
                    lay.cur_y = ty;
                }
            }
        }
    }

    pub fn divider(&mut self) {
        let Some(dir) = self.ui.stack.last().map(|l| l.dir) else {
            return;
        };
        let t = self.scale();
        let r = if dir == LayoutDir::VBox {
            self.alloc_rect(0, t)
        } else {
            self.alloc_rect(t, 0)
        };
        let hairline = self.ui.theme.hairline;
        self.with_canvas(|c| {
            if dir == LayoutDir::VBox {
                draw::hline(c, r.x, r.y, r.w, hairline, t);
            } else {
                draw::vline(c, r.x, r.y, r.h, hairline, t);
            }
        });
        let _ = self.add_node("", "", WidgetKind::Divider, r, false);
    }

    pub fn measure_button_w(&self, label: &str) -> i32 {
        let sc = self.scale();
        font::text_width(label, sc) + sc * 20
    }

    pub fn measure_badge_w(&self, text: &str) -> i32 {
        let sc = self.scale();
        font::text_width(text, sc) + sc * 14
    }

    pub fn available_rect(&self) -> Rect {
        let Some(lay) = self.ui.stack.last() else {
            return Rect::ZERO;
        };
        let aw =
            ((lay.bounds.x as i64) + (lay.bounds.w as i64) - (lay.pad as i64) - (lay.cur_x as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        let ah =
            ((lay.bounds.y as i64) + (lay.bounds.h as i64) - (lay.pad as i64) - (lay.cur_y as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        Rect::new(lay.cur_x, lay.cur_y, aw, ah)
    }

    pub fn remaining_w(&self) -> i32 {
        self.available_rect().w
    }

    pub fn remaining_h(&self) -> i32 {
        self.available_rect().h
    }

    pub fn alloc_rect(&mut self, w: i32, h: i32) -> Rect {
        let Some(lay) = self.ui.stack.last_mut() else {
            return Rect::ZERO;
        };
        let aw =
            ((lay.bounds.x as i64) + (lay.bounds.w as i64) - (lay.pad as i64) - (lay.cur_x as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        let ah =
            ((lay.bounds.y as i64) + (lay.bounds.h as i64) - (lay.pad as i64) - (lay.cur_y as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        let rw = if w <= 0 { aw } else { w };
        let rh = if h <= 0 { ah } else { h };
        let mut r = Rect::new(lay.cur_x, lay.cur_y, rw, rh);
        if lay.dir == LayoutDir::VBox {
            lay.cur_y = lay.cur_y.saturating_add(rh).saturating_add(lay.gap);
        } else {
            let ih = lay.bounds.h.saturating_sub(lay.pad.saturating_mul(2));
            if ih > rh {
                r.y = lay
                    .bounds
                    .y
                    .saturating_add(lay.pad)
                    .saturating_add((ih - rh) / 2);
            } else if lay.bounds.h > rh {
                r.y = lay.bounds.y.saturating_add((lay.bounds.h - rh) / 2);
            }
            lay.cur_x = lay.cur_x.saturating_add(rw).saturating_add(lay.gap);
        }
        r
    }

    pub fn register_custom(
        &mut self,
        id: &str,
        label: &str,
        r: Rect,
        interactive: bool,
    ) -> (Option<usize>, bool, bool) {
        let a = self.interact(id, label, WidgetKind::Custom, r, interactive, false, true);
        (a.node_idx, a.clicked, a.hovered)
    }

    pub(crate) fn push_layout(
        &mut self,
        r: Rect,
        pad: i32,
        gap: i32,
        dir: LayoutDir,
        node_idx: i32,
    ) -> bool {
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            return false;
        }
        let prev_clip = self.clip(r);
        let clip = self.canvas_meta().clip;
        self.ui.stack.push(Layout {
            bounds: r,
            clip,
            prev_clip,
            cur_x: r.x.saturating_add(pad),
            cur_y: r.y.saturating_add(pad),
            gap,
            pad,
            dir,
            node_idx,
            is_split: false,
            split_second: Rect::ZERO,
        });
        true
    }

    pub(crate) fn pop_layout(&mut self) {
        if self.ui.stack_overflow_depth > 0 {
            self.ui.stack_overflow_depth -= 1;
            return;
        }
        if self.ui.stack.len() <= 1 {
            return;
        }
        if let Some(lay) = self.ui.stack.pop() {
            self.unclip(lay.prev_clip);
        }
    }

    pub(crate) fn alloc_labeled_ctrl(
        &mut self,
        label: &str,
        ctrl_w: i32,
        ctrl_h: i32,
    ) -> (Rect, Rect) {
        let sc = self.scale();
        let lbl_w = if !label.is_empty() {
            font::text_width(label, sc)
        } else {
            0
        };
        let gap = if lbl_w > 0 { self.sc_px(10) } else { 0 };
        let is_vbox = self
            .ui
            .stack
            .last()
            .is_some_and(|l| l.dir == LayoutDir::VBox);
        let r = self.alloc_rect(if is_vbox { 0 } else { lbl_w + gap + ctrl_w }, ctrl_h);
        let cw = ctrl_w.min(r.w);
        let mut ctrl = if is_vbox {
            Rect::new(r.x + r.w - cw, r.y, cw, r.h)
        } else {
            Rect::new(r.x + lbl_w + gap, r.y, cw, r.h)
        };
        if ctrl.x < r.x {
            ctrl.x = r.x;
            ctrl.w = r.w;
        }
        if lbl_w > 0 && ctrl.x > r.x + self.sc_px(4) {
            let ty = r.y + (r.h - FONT_H * sc) / 2;
            let max_w = ctrl.x - r.x - self.sc_px(6);
            let fg = self.ui.theme.text_pri;
            self.with_canvas(|c| {
                draw::text_clipped(c, r.x, ty, max_w, label, fg);
            });
        }
        (r, ctrl)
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
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            return;
        }
        let r = self.alloc_rect(w, h);
        let sc = self.scale();
        if draw_bg || draw_bdr {
            self.with_canvas(|c| {
                if draw_bg {
                    draw::rect(c, r, bg);
                }
                if draw_bdr {
                    draw::rect_outline(c, r, bdr, sc);
                }
            });
        }
        let nidx = self
            .add_node(id, "", WidgetKind::Container, r, false)
            .map_or(-1, |i| i as i32);
        let pad = self.sc_px(pad_log);
        let gap = self.sc_px(gap_log);
        let _ = self.push_layout(r, pad, gap, dir, nidx);
    }

    #[allow(dead_code)]
    pub(crate) fn pop_box(&mut self) {
        self.pop_layout();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Canvas;
    use crate::ui::Ui;

    #[test]
    fn stack_overflow_guard_preserves_parent_clip() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 300];
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 0, |f| {
            f.vbox_begin("outer", 200, 150, 4, 4);
            let outer_clip = f.canvas_meta().clip;
            assert_eq!(outer_clip, Rect::new(0, 0, 200, 150));
            for _ in 0..40 {
                f.vbox_begin("", 0, 0, 0, 0);
            }
            assert!(f.ui.stack.len() <= UI_MAX_STACK);
            assert!(f.ui.stack_overflow_depth > 0);
            for _ in 0..40 {
                f.vbox_end();
            }
            assert_eq!(f.ui.stack_overflow_depth, 0);
            assert_eq!(f.canvas_meta().clip, outer_clip);
            f.vbox_end();
            assert_eq!(f.canvas_meta().clip, Rect::new(0, 0, 400, 300));
        });
    }

    #[test]
    fn split_grid_and_canvas_layout() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 300];
        let mut ratio = 0.25f32;
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 0, |f| {
            f.topbar_begin("tb", 30);
            f.spacer_flex(50);
            f.topbar_end();

            f.body_begin("body", 24, 0, 0);
            f.split_begin_drag("sp", false, &mut ratio, 0.1, 0.9, 4);
            let left = f.alloc_rect(0, 0);
            assert_eq!(left.w, 99);
            f.split_next();
            let mut g = Grid::default();
            f.grid_begin("grid", &mut g, 2, 4, 20);
            let c0 = f.grid_cell(&mut g, 1);
            let c1 = f.grid_cell(&mut g, 1);
            let c2 = f.grid_cell(&mut g, 2);
            f.grid_end(&mut g);
            assert_eq!(c0.y, c1.y);
            assert!(c1.x > c0.x);
            assert!(c2.y > c0.y);
            assert_eq!(c2.w, c0.w + c1.w + 4);
            f.split_end();
            f.body_end();

            f.statusbar_begin("sb", 24);
            f.statusbar_end();
        });
        assert!(ui.find_node("tb").is_some());
        assert!(ui.find_node("sp_split").is_some());
        assert_eq!(ui.find_node("sb").unwrap().rect, Rect::new(0, 276, 400, 24));

        ui.mouse_button_time(100, 100, BTN_LEFT, true, 10);
        let mut got_canvas = None;
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 10, |f| {
            if let Some(cs) = f.canvas_begin("cv", 200, 200) {
                got_canvas = Some(cs);
                f.canvas_end();
            }
        });
        let cs = got_canvas.unwrap();
        assert!(cs.clicked);
        assert_eq!(cs.local_mx, 100);
        assert_eq!(cs.local_my, 100);

        ui.mouse_button_time(100, 100, BTN_LEFT, false, 20);
        let mut split_r = 0.25f32;
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 30, |f| {
            f.split_begin_drag("sp2", false, &mut split_r, 0.1, 0.9, 4);
            f.split_next();
            f.split_end();
        });
        let hr = ui.find_node("sp2_split").unwrap().rect;
        let hx = hr.x + hr.w / 2;
        let hy = hr.y + hr.h / 2;
        ui.mouse_button_time(hx, hy, BTN_LEFT, true, 40);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 40, |f| {
            let _ = f.split_begin_drag("sp2", false, &mut split_r, 0.1, 0.9, 4);
            f.split_next();
            f.split_end();
        });
        ui.mouse_move(hx + 100, hy);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 50, |f| {
            assert!(f.split_begin_drag("sp2", false, &mut split_r, 0.1, 0.9, 4));
            f.split_next();
            f.split_end();
        });
        assert!(split_r > 0.45 && split_r < 0.55);

        ui.mouse_button_time(hx + 100, hy, BTN_LEFT, false, 60);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 60, |f| {
            let _ = f.split_begin_drag("sp2", false, &mut split_r, 0.1, 0.9, 4);
            f.split_next();
            f.split_end();
        });
        let hr2 = ui.find_node("sp2_split").unwrap().rect;
        split_r = 0.3;
        ui.mouse_button_time(hr2.x + 1, hr2.y + 1, BTN_LEFT, true, 100);
        ui.mouse_button_time(hr2.x + 1, hr2.y + 1, BTN_LEFT, false, 110);
        ui.mouse_button_time(hr2.x + 1, hr2.y + 1, BTN_LEFT, true, 120);
        assert_eq!(ui.click_count(), 2);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 120, |f| {
            let _ = f.split_begin_drag("sp2", false, &mut split_r, 0.1, 0.9, 4);
            f.split_next();
            f.split_end();
        });
        let hr3 = ui.find_node("sp2_split").unwrap().rect;
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, false, 130);
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, true, 140);
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, false, 150);
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, true, 160);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 160, |f| {
            assert!(f.split_begin_drag("sp2", false, &mut split_r, 0.1, 0.9, 4));
            f.split_next();
            f.split_end();
        });
        assert!((split_r - 0.5).abs() < 1e-5);
    }

    #[test]
    fn available_rect_and_remaining_track_cursor_and_pad() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 300];
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 0, |f| {
            assert_eq!(f.available_rect(), Rect::new(0, 0, 400, 300));
            assert_eq!(f.remaining_w(), 400);
            assert_eq!(f.remaining_h(), 300);

            f.vbox_begin("v", 200, 150, 10, 5);
            assert_eq!(f.available_rect(), Rect::new(10, 10, 180, 130));
            let _ = f.alloc_rect(50, 30);
            assert_eq!(f.available_rect(), Rect::new(10, 45, 180, 95));
            assert_eq!(f.remaining_w(), 180);
            assert_eq!(f.remaining_h(), 95);
            f.vbox_end();

            f.hbox_begin("h", 200, 40, 5, 6);
            let _ = f.alloc_rect(40, 20);
            assert_eq!(f.remaining_w(), 144);
            assert_eq!(f.remaining_h(), 30);
            f.hbox_end();
        });
    }
}
