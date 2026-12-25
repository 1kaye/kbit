use crate::draw;
use crate::font;
use crate::types::{
    BTN_LEFT, BTN_RIGHT, BtnStyle, CanvasState, Cursor, FONT_H, Grid, IdStr, Layout, LayoutDir,
    Rect, UI_MAX_STACK, WidgetKind,
};
use crate::ui::UiFrame;
use crate::ui::core::fmt_id_trunc_suffix;

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    #[inline]
    pub fn col(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        pad: i32,
        gap: i32,
        body: impl FnOnce(&mut Self),
    ) {
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        self.push_box_px(id, (w_px, h_px), (pad, gap), LayoutDir::VBox, None, None);
        body(self);
        self.pop_layout();
    }

    #[inline]
    pub fn hbox(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        pad: i32,
        gap: i32,
        body: impl FnOnce(&mut Self),
    ) {
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        self.push_box_px(id, (w_px, h_px), (pad, gap), LayoutDir::HBox, None, None);
        body(self);
        self.pop_layout();
    }

    #[inline]
    pub fn topbar(&mut self, id: &str, h: i32, body: impl FnOnce(&mut Self)) {
        let h_px = self.sc_px(if h > 0 { h } else { 32 });
        let bar_bg = self.ui.theme.bar_bg;
        self.push_box_px(id, (0, h_px), (8, 8), LayoutDir::HBox, Some(bar_bg), None);
        if self.ui.stack_overflow_depth == 0 {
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
        body(self);
        self.pop_layout();
    }

    #[inline]
    pub fn statusbar(&mut self, id: &str, h: i32, body: impl FnOnce(&mut Self)) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            body(self);
            self.pop_layout();
            return;
        }
        let meta = self.canvas_meta();
        let sc = meta.scale.max(1);
        let h_px = self.sc_px(if h > 0 { h } else { 24 });
        let r = Rect::new(0, meta.h - h_px, meta.w, h_px);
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
        body(self);
        self.pop_layout();
    }

    #[inline]
    pub fn body(
        &mut self,
        id: &str,
        reserve_bottom: i32,
        pad: i32,
        gap: i32,
        content: impl FnOnce(&mut Self),
    ) {
        let Some(&lay) = self.ui.stack.last() else {
            return;
        };
        let res = self.sc_px(reserve_bottom.max(0));
        let ah = ((lay.bounds.y as i64) + (lay.bounds.h as i64)
            - (lay.pad as i64)
            - (lay.cur_y as i64)
            - (res as i64))
            .clamp(1, (i32::MAX / 2) as i64) as i32;
        self.push_box_px(id, (0, ah), (pad, gap), LayoutDir::VBox, None, None);
        content(self);
        self.pop_layout();
    }

    #[inline]
    pub fn row(&mut self, id: &str, h: i32, gap: i32, body: impl FnOnce(&mut Self)) {
        let h_px = self.sc_px(if h > 0 { h } else { 28 });
        self.push_box_px(id, (0, h_px), (0, gap), LayoutDir::HBox, None, None);
        body(self);
        self.pop_layout();
    }

    #[inline]
    pub fn panel(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        pad: i32,
        gap: i32,
        body: impl FnOnce(&mut Self),
    ) {
        let bg = self.ui.theme.panel_bg;
        let bdr = self.ui.theme.hairline;
        self.panel_styled(id, w, h, pad, gap, bg, bdr, body);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn panel_styled(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        pad: i32,
        gap: i32,
        bg: u32,
        bdr: u32,
        body: impl FnOnce(&mut Self),
    ) {
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let bg_c = if bg != 0 { bg } else { self.ui.theme.panel_bg };
        let bdr_c = if bdr != 0 {
            bdr
        } else {
            self.ui.theme.hairline
        };
        self.push_box_px(
            id,
            (w_px, h_px),
            (pad, gap),
            LayoutDir::VBox,
            Some(bg_c),
            Some(bdr_c),
        );
        body(self);
        self.pop_layout();
    }

    fn split_begin_impl(
        &mut self,
        id: &str,
        vertical: bool,
        ratio: &mut f32,
        is_drag: bool,
        (mut min_f, mut max_f): (f32, f32),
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

        let old_r = *ratio;
        let mut cur_r = if old_r.is_finite() { old_r } else { 0.5 };
        cur_r = cur_r.clamp(min_f, max_f);

        let sc = self.scale();
        let g = self.sc_px(gap.max(0));
        let r = self.alloc_rect_px(0, 0);
        let nidx_opt = self.add_node(id, "", WidgetKind::Container, r, false);
        let nidx = nidx_opt.map_or(-1, |i| i as i32);
        let raw = (if vertical { r.h } else { r.w }) - g;
        let span = raw.max(0);

        let mut changed = false;
        let mut hov = false;
        let mut dragging = false;
        let mut hid = IdStr::new();

        if is_drag {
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
            *ratio = cur_r;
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

    fn split_next_internal(&mut self) {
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

    #[inline]
    pub fn split(
        &mut self,
        id: &str,
        vertical: bool,
        mut ratio: f32,
        gap: i32,
        mut body: impl FnMut(&mut Self, usize),
    ) {
        let _ = self.split_begin_impl(id, vertical, &mut ratio, false, (0.05, 0.95), gap);
        body(self, 0);
        self.split_next_internal();
        body(self, 1);
        self.pop_layout();
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn split_drag(
        &mut self,
        id: &str,
        vertical: bool,
        mut ratio: f32,
        min: f32,
        max: f32,
        gap: i32,
        mut body: impl FnMut(&mut Self, usize),
    ) -> crate::types::SplitOutcome {
        let dragged = self.split_begin_impl(id, vertical, &mut ratio, true, (min, max), gap);
        body(self, 0);
        self.split_next_internal();
        body(self, 1);
        self.pop_layout();
        crate::types::SplitOutcome { ratio, dragged }
    }

    #[inline]
    pub fn grid(
        &mut self,
        id: &str,
        cols: i32,
        gap: i32,
        row_h: i32,
        body: impl FnOnce(&mut Self, &mut Grid),
    ) {
        let mut g = Grid {
            bounds: Rect::ZERO,
            prev_clip: Rect::ZERO,
            cols: if cols > 0 { cols } else { 1 },
            gap: self.sc_px(gap.max(0)),
            row_h: self.sc_px(if row_h > 0 { row_h } else { 28 }),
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

        body(self, &mut g);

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

    #[inline]
    pub fn grid_cell(&mut self, g: &mut Grid, colspan: i32) -> Rect {
        g.cell(colspan)
    }

    #[inline]
    pub fn canvas(
        &mut self,
        id: &str,
        w: i32,
        h: i32,
        body: impl FnOnce(&mut Self, CanvasState),
    ) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            return;
        }
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let r = self.alloc_rect_px(w_px, h_px);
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
            delta_x: self.ui.mouse_x.saturating_sub(self.ui.mouse_prev_x),
            delta_y: self.ui.mouse_y.saturating_sub(self.ui.mouse_prev_y),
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
            body(self, state);
            self.pop_layout();
        }
    }

    #[inline]
    pub fn form_row(
        &mut self,
        id: &str,
        label: &str,
        label_w: i32,
        ctrl: impl FnOnce(&mut Self),
    ) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            return;
        }
        let sc = self.scale();
        let h_px = FONT_H * sc + self.sc_px(12);
        let gap_px = self.sc_px(10);
        let r = self.alloc_rect_px(0, h_px);
        let nidx = self
            .add_node(id, "", WidgetKind::Container, r, false)
            .map_or(-1, |i| i as i32);
        let lw = if label_w > 0 {
            self.sc_px(label_w)
        } else {
            (r.w / 3).max(font::text_width(label, sc).min(r.w / 2))
        }
        .clamp(0, r.w);
        if !label.is_empty() && lw > 0 {
            let ty = r.y + (r.h - FONT_H * sc) / 2;
            let fg = self.ui.theme.text_pri;
            self.with_canvas(|c| {
                draw::text_clipped(c, r.x, ty, lw, label, fg);
            });
        }
        let ctrl_x = r
            .x
            .saturating_add(lw)
            .saturating_add(if lw > 0 { gap_px } else { 0 });
        let ctrl_w = r.x.saturating_add(r.w).saturating_sub(ctrl_x).max(0);
        let ctrl_r = Rect::new(ctrl_x, r.y, ctrl_w, r.h);
        if self.push_layout(ctrl_r, 0, self.sc_px(8), LayoutDir::HBox, nidx) {
            ctrl(self);
            self.pop_layout();
        }
    }

    #[inline]
    pub fn wrap_row(&mut self, id: &str, gap: i32, body: impl FnOnce(&mut Self)) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            return;
        }
        let avail = self.available_rect();
        let gap_px = self.sc_px(gap.max(0));
        let nidx_opt = self.add_node(id, "", WidgetKind::Container, avail, false);
        let nidx = nidx_opt.map_or(-1, |i| i as i32);
        if !self.push_layout(avail, 0, gap_px, LayoutDir::Wrap, nidx) {
            return;
        }
        body(self);
        let used_h = if let Some(lay) = self.ui.stack.last() {
            if lay.row_h > 0 {
                lay.cur_y
                    .saturating_sub(lay.bounds.y)
                    .saturating_add(lay.row_h)
            } else if lay.cur_y > lay.bounds.y {
                lay.cur_y
                    .saturating_sub(lay.bounds.y)
                    .saturating_sub(lay.gap)
                    .max(0)
            } else {
                0
            }
        } else {
            0
        };
        self.pop_layout();
        if used_h > 0
            && let Some(ni) = nidx_opt
        {
            self.ui.nodes[ni].rect.h = used_h;
        }
        if let Some(p) = self.ui.stack.last_mut() {
            match p.dir {
                LayoutDir::VBox => {
                    p.cur_y = p
                        .cur_y
                        .saturating_add(used_h)
                        .saturating_add(if used_h > 0 { p.gap } else { 0 });
                }
                LayoutDir::HBox => {
                    p.cur_x = p.cur_x.saturating_add(avail.w).saturating_add(p.gap);
                }
                LayoutDir::Wrap => {
                    p.cur_x = p.bounds.x.saturating_add(p.pad);
                    p.cur_y = p
                        .cur_y
                        .saturating_add(used_h)
                        .saturating_add(if used_h > 0 { p.gap } else { 0 });
                    p.row_h = 0;
                }
            }
        }
    }

    #[inline]
    pub fn right(&mut self, tail_w: i32, body: impl FnOnce(&mut Self)) {
        self.spacer_flex(tail_w);
        body(self);
    }

    #[inline]
    pub fn right_button(&mut self, id: &str, label: &str, style: BtnStyle) -> bool {
        let w = self.measure_button_w(label);
        self.spacer_flex(w);
        self.button(id, label, style)
    }

    #[inline]
    pub fn right_badge(
        &mut self,
        id: &str,
        text: &str,
        fg: u32,
        bg: u32,
        bdr: u32,
        clickable: bool,
    ) -> bool {
        let w = self.measure_badge_w(text);
        self.spacer_flex(w);
        self.badge(id, text, fg, bg, bdr, clickable)
    }

    #[inline]
    pub fn right_label(&mut self, id: &str, text: &str, color: u32) {
        let w = self.measure_text_w(text);
        self.spacer_flex(w);
        self.label(id, text, color);
    }

    #[inline]
    pub fn cell_text(&mut self, r: Rect, text: &str, color: u32) {
        let sc = self.scale();
        let fg = if color != 0 {
            color
        } else {
            self.ui.theme.text_pri
        };
        let ty = r.y + (r.h - FONT_H * sc) / 2;
        self.with_canvas(|c| {
            draw::text_clipped(c, r.x, ty, r.w, text, fg);
        });
    }

    #[inline]
    pub fn cell_text_right(&mut self, r: Rect, text: &str, color: u32) {
        let sc = self.scale();
        let fg = if color != 0 {
            color
        } else {
            self.ui.theme.text_pri
        };
        let tw = font::text_width(text, sc);
        let x = if tw < r.w { r.x + r.w - tw } else { r.x };
        let ty = r.y + (r.h - FONT_H * sc) / 2;
        self.with_canvas(|c| {
            draw::text_clipped(c, x, ty, r.w, text, fg);
        });
    }

    pub fn spacer(&mut self, size: i32) {
        let px = self.sc_px(if size > 0 { size } else { 8 });
        if let Some(lay) = self.ui.stack.last_mut() {
            if lay.dir == LayoutDir::VBox {
                lay.cur_y = lay.cur_y.saturating_add(px);
            } else {
                lay.cur_x = lay.cur_x.saturating_add(px);
            }
        }
    }

    pub fn spacer_flex(&mut self, reserve_tail: i32) {
        let rt = self.sc_px(reserve_tail.max(0));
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
        let r = if dir == LayoutDir::HBox {
            self.alloc_rect_px(t, 0)
        } else {
            self.alloc_rect_px(0, t)
        };
        let hairline = self.ui.theme.hairline;
        self.with_canvas(|c| {
            if dir == LayoutDir::HBox {
                draw::vline(c, r.x, r.y, r.h, hairline, t);
            } else {
                draw::hline(c, r.x, r.y, r.w, hairline, t);
            }
        });
        let _ = self.add_node("", "", WidgetKind::Divider, r, false);
    }

    pub fn measure_text_w(&self, text: &str) -> i32 {
        let sc = self.scale();
        (font::text_width(text, sc) + sc - 1) / sc
    }

    pub fn measure_button_w(&self, label: &str) -> i32 {
        let sc = self.scale();
        (font::text_width(label, sc) + sc - 1) / sc + 20
    }

    pub fn measure_badge_w(&self, text: &str) -> i32 {
        let sc = self.scale();
        (font::text_width(text, sc) + sc - 1) / sc + 14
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
        self.available_rect().w / self.scale()
    }

    pub fn remaining_h(&self) -> i32 {
        self.available_rect().h / self.scale()
    }

    #[inline]
    pub fn alloc_rect(&mut self, w: i32, h: i32) -> Rect {
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        self.alloc_rect_px(w_px, h_px)
    }

    pub(crate) fn alloc_rect_px(&mut self, w: i32, h: i32) -> Rect {
        let Some(lay) = self.ui.stack.last_mut() else {
            return Rect::ZERO;
        };
        let aw =
            ((lay.bounds.x as i64) + (lay.bounds.w as i64) - (lay.pad as i64) - (lay.cur_x as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        let ah =
            ((lay.bounds.y as i64) + (lay.bounds.h as i64) - (lay.pad as i64) - (lay.cur_y as i64))
                .clamp(0, (i32::MAX / 2) as i64) as i32;
        match lay.dir {
            LayoutDir::VBox => {
                let rw = if w <= 0 { aw } else { w };
                let rh = if h <= 0 { ah } else { h };
                let r = Rect::new(lay.cur_x, lay.cur_y, rw, rh);
                lay.cur_y = lay.cur_y.saturating_add(rh).saturating_add(lay.gap);
                r
            }
            LayoutDir::HBox => {
                let rw = if w <= 0 { aw } else { w };
                let rh = if h <= 0 { ah } else { h };
                let mut r = Rect::new(lay.cur_x, lay.cur_y, rw, rh);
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
                r
            }
            LayoutDir::Wrap => {
                let line_x0 = lay.bounds.x.saturating_add(lay.pad);
                let line_x1 = (lay.bounds.x as i64) + (lay.bounds.w as i64) - (lay.pad as i64);
                let full_w = (line_x1 - (line_x0 as i64)).clamp(0, (i32::MAX / 2) as i64) as i32;
                let rw = if w <= 0 { full_w } else { w.min(full_w) };
                let rh = if h <= 0 { ah } else { h };
                if lay.cur_x > line_x0 && (lay.cur_x as i64) + (rw as i64) > line_x1 {
                    lay.cur_x = line_x0;
                    lay.cur_y = lay
                        .cur_y
                        .saturating_add(lay.row_h)
                        .saturating_add(lay.gap);
                    lay.row_h = 0;
                }
                let r = Rect::new(lay.cur_x, lay.cur_y, rw, rh);
                lay.cur_x = lay.cur_x.saturating_add(rw).saturating_add(lay.gap);
                if rh > lay.row_h {
                    lay.row_h = rh;
                }
                r
            }
        }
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
            row_h: 0,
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
        let r = self.alloc_rect_px(if is_vbox { 0 } else { lbl_w + gap + ctrl_w }, ctrl_h);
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

    fn push_box_px(
        &mut self,
        id: &str,
        (w, h): (i32, i32),
        (pad_log, gap_log): (i32, i32),
        dir: LayoutDir,
        bg: Option<u32>,
        bdr: Option<u32>,
    ) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            return;
        }
        let r = self.alloc_rect_px(w, h);
        let sc = self.scale();
        if bg.is_some() || bdr.is_some() {
            self.with_canvas(|c| {
                if let Some(bg_c) = bg {
                    draw::rect(c, r, bg_c);
                }
                if let Some(bdr_c) = bdr {
                    draw::rect_outline(c, r, bdr_c, sc);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Canvas;
    use crate::ui::Ui;

    fn nest_cols(f: &mut UiFrame<'_, '_>, depth: usize) {
        if depth == 0 {
            assert!(f.ui.stack.len() <= UI_MAX_STACK);
            assert!(f.ui.stack_overflow_depth > 0);
            return;
        }
        f.col("", 0, 0, 0, 0, |f| nest_cols(f, depth - 1));
    }

    #[test]
    fn stack_overflow_guard_preserves_parent_clip() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 300];
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 0, |f| {
            f.col("outer", 200, 150, 4, 4, |f| {
                let outer_clip = f.canvas_meta().clip;
                assert_eq!(outer_clip, Rect::new(0, 0, 200, 150));
                nest_cols(f, 40);
                assert_eq!(f.ui.stack_overflow_depth, 0);
                assert_eq!(f.canvas_meta().clip, outer_clip);
            });
            assert_eq!(f.canvas_meta().clip, Rect::new(0, 0, 400, 300));
        });
    }

    #[test]
    fn split_grid_and_canvas_layout() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 300];
        let mut ratio = 0.25f32;
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 0, |f| {
            f.topbar("tb", 30, |f| {
                f.spacer_flex(50);
            });

            f.body("body", 24, 0, 0, |f| {
                ratio = f
                    .split_drag("sp", false, ratio, 0.1, 0.9, 4, |f, pane| {
                        if pane == 0 {
                            let left = f.alloc_rect(0, 0);
                            assert_eq!(left.w, 99);
                        } else {
                            f.grid("grid", 2, 4, 20, |_f, g| {
                                let c0 = g.cell(1);
                                let c1 = g.cell(1);
                                let c2 = g.cell(2);
                                assert_eq!(c0.y, c1.y);
                                assert!(c1.x > c0.x);
                                assert!(c2.y > c0.y);
                                assert_eq!(c2.w, c0.w + c1.w + 4);
                            });
                        }
                    })
                    .ratio;
            });

            f.statusbar("sb", 24, |_f| {});
        });
        assert!(ui.find_node("tb").is_some());
        assert!(ui.find_node("sp_split").is_some());
        assert_eq!(ui.find_node("sb").unwrap().rect, Rect::new(0, 276, 400, 24));

        ui.mouse_button_time(100, 100, BTN_LEFT, true, 10);
        let mut got_canvas = None;
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 10, |f| {
            f.canvas("cv", 200, 200, |_f, cs| {
                got_canvas = Some(cs);
            });
        });
        let cs = got_canvas.unwrap();
        assert!(cs.clicked);
        assert_eq!(cs.local_mx, 100);
        assert_eq!(cs.local_my, 100);

        ui.mouse_button_time(100, 100, BTN_LEFT, false, 20);
        let mut split_r = 0.25f32;
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 30, |f| {
            split_r = f.split_drag("sp2", false, split_r, 0.1, 0.9, 4, |_, _| {}).ratio;
        });
        let hr = ui.find_node("sp2_split").unwrap().rect;
        let hx = hr.x + hr.w / 2;
        let hy = hr.y + hr.h / 2;
        ui.mouse_button_time(hx, hy, BTN_LEFT, true, 40);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 40, |f| {
            split_r = f.split_drag("sp2", false, split_r, 0.1, 0.9, 4, |_, _| {}).ratio;
        });
        ui.mouse_move(hx + 100, hy);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 50, |f| {
            let res = f.split_drag("sp2", false, split_r, 0.1, 0.9, 4, |_, _| {});
            assert!(res.dragged);
            split_r = res.ratio;
        });
        assert!(split_r > 0.45 && split_r < 0.55);

        ui.mouse_button_time(hx + 100, hy, BTN_LEFT, false, 60);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 60, |f| {
            split_r = f.split_drag("sp2", false, split_r, 0.1, 0.9, 4, |_, _| {}).ratio;
        });
        let hr2 = ui.find_node("sp2_split").unwrap().rect;
        split_r = 0.3;
        ui.mouse_button_time(hr2.x + 1, hr2.y + 1, BTN_LEFT, true, 100);
        ui.mouse_button_time(hr2.x + 1, hr2.y + 1, BTN_LEFT, false, 110);
        ui.mouse_button_time(hr2.x + 1, hr2.y + 1, BTN_LEFT, true, 120);
        assert_eq!(ui.click_count(), 2);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 120, |f| {
            split_r = f.split_drag("sp2", false, split_r, 0.1, 0.9, 4, |_, _| {}).ratio;
        });
        let hr3 = ui.find_node("sp2_split").unwrap().rect;
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, false, 130);
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, true, 140);
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, false, 150);
        ui.mouse_button_time(hr3.x + 1, hr3.y + 1, BTN_LEFT, true, 160);
        ui.frame(Canvas::new(&mut fb, 400, 300, 400, 1), 160, |f| {
            let res = f.split_drag("sp2", false, split_r, 0.1, 0.9, 4, |_, _| {});
            assert!(res.dragged);
            split_r = res.ratio;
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

            f.col("v", 200, 150, 10, 5, |f| {
                assert_eq!(f.available_rect(), Rect::new(10, 10, 180, 130));
                let _ = f.alloc_rect(50, 30);
                assert_eq!(f.available_rect(), Rect::new(10, 45, 180, 95));
                assert_eq!(f.remaining_w(), 180);
                assert_eq!(f.remaining_h(), 95);
            });

            f.hbox("h", 200, 40, 5, 6, |f| {
                let _ = f.alloc_rect(40, 20);
                assert_eq!(f.remaining_w(), 144);
                assert_eq!(f.remaining_h(), 30);
            });
        });
    }

    #[test]
    fn hidpi_logical_pixels_and_ergonomic_helpers() {
        use crate::test_harness::TestHarness;
        use crate::types::{Image, ImgFmt, ScrollState, TableCol};

        let img_px = [0xFF33_6699u32; 16];
        let img = Image::new(&img_px, 4, 4, 4, ImgFmt::Xrgb8888);

        for scale in [1, 2] {
            let mut h = TestHarness::new(480 * scale, 460 * scale, scale).unwrap();
            let mut name = String::from("alice");
            let mut list_st = ScrollState::default();
            let mut tbl_scroll = 0i32;
            let mut tbl_scroll_x = 0i32;
            let mut cols = [
                TableCol {
                    label: "Name",
                    width: 120.0,
                    min_width: 40.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Val",
                    width: 0.0,
                    min_width: 40.0,
                    resizable: false,
                    sortable: false,
                },
            ];

            h.frame(|f| {
                let th = f.theme;
                f.topbar("tb", 32, |f| {
                    f.label("title", "App", 0);
                    let _ = f.right_button("save", "Save", BtnStyle::Primary);
                });
                f.body("body", 26, 10, 8, |f| {
                    f.panel("pnl", 300, 170, 8, 6, |f| {
                        f.form_row("fr", "Name", 80, |f| {
                            let _ = f.text_input("ti", &mut name, 64, Some("Name"), 0);
                        });
                        f.wrap_row("tags", 6, |f| {
                            for i in 0..8 {
                                let id = crate::kfmt!("c{i}");
                                let _ = f.chip(id.as_str(), "tag-item", i == 0, false);
                            }
                        });
                        f.image("img", &img, 24, 16, true, 255);
                    });
                    f.scroll_section("Items");
                    list_st = f.scroll_list("sl", list_st, 6, 22, 66, |f, idx, item| {
                        let lbl = crate::kfmt!("Item {idx}");
                        f.list_item_text(&item, lbl.as_str(), th.text_pri);
                    });
                    f.table(
                        "tbl",
                        &mut cols,
                        &mut tbl_scroll,
                        Some(&mut tbl_scroll_x),
                        96,
                        None,
                        72,
                        |f, tb| {
                            for r in 0..4usize {
                                let _ = f.table_row(tb, r, 22, r == 0, |f, row| {
                                    f.cell_text(row.cell(0), "Row", th.text_pri);
                                    f.cell_text(row.cell(1), "OK", th.green);
                                });
                            }
                        },
                    );
                });
                f.statusbar("sb", 26, |f| {
                    f.label("sb_l", "Ready", th.text_sec);
                    let _ = f.right_badge("sb_b", "OK", th.green, th.green_bg, th.green_bdr, false);
                });
            });

            h.assert_clean();
            assert_eq!(h.find("tb").unwrap().rect, Rect::new(0, 0, 480 * scale, 32 * scale));
            let save_r = h.find("save").unwrap().rect;
            assert!(save_r.x + save_r.w <= 480 * scale - 8 * scale);
            let pnl_r = h.find("pnl").unwrap().rect;
            assert_eq!(pnl_r.w, 300 * scale);
            assert_eq!(pnl_r.h, 170 * scale);
            let c0 = h.find("c0").unwrap().rect;
            let c7 = h.find("c7").unwrap().rect;
            assert!(c7.y > c0.y);
            assert!(c7.x + c7.w <= pnl_r.x + pnl_r.w);
            let img_r = h.find("img").unwrap().rect;
            assert_eq!(img_r.w, 24 * scale);
            assert_eq!(img_r.h, 16 * scale);
        }
    }
}
