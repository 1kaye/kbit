use crate::draw;
use crate::font;
use crate::types::{
    BtnStyle, ChipOutcome, CsdAction, Cursor, FONT_H, FONT_W, IdStr, Image, KEY_BACKSPACE,
    KEY_DELETE, KEY_DOWN, KEY_END, KEY_ESCAPE, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_SPACE, KEY_UP,
    LayoutDir, MOD_ALT, MOD_CTRL, MOD_LOGO, MOD_SHIFT, Rect, SmallStr, UI_MAX_STACK, ValueStr,
    WidgetKind, is_enter_key,
};
use crate::ui::UiFrame;
use crate::ui::core::{fmt_f32_2, fmt_i32, fmt_id_trunc_suffix, push_i32, push_u64};

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    fn label_impl(&mut self, id: &str, text: &str, color: u32, centered: bool) {
        let sc = self.scale();
        let tw = font::text_width(text, sc);
        let th = FONT_H * sc;
        let rw = match self.ui.stack.last() {
            Some(lay) => match lay.dir {
                LayoutDir::VBox => (lay.bounds.x + lay.bounds.w - lay.pad) - lay.cur_x,
                LayoutDir::HBox => tw.min((lay.bounds.x + lay.bounds.w - lay.pad) - lay.cur_x),
                LayoutDir::Wrap => tw.min((lay.bounds.w - lay.pad * 2).max(0)),
            },
            None => tw,
        };
        let r = self.alloc_rect_px(rw.max(0), th);
        let dx = if centered && tw < r.w {
            r.x + (r.w - tw) / 2
        } else {
            r.x
        };
        let fg = if color != 0 {
            color
        } else {
            self.ui.theme.text_pri
        };
        self.with_canvas(|c| {
            draw::text_clipped(c, dx, r.y, r.w, text, fg);
        });
        if let Some(idx) = self.add_node(id, text, WidgetKind::Label, r, false) {
            self.ui.nodes[idx].clipped_label = tw > r.w && r.w > 0;
        }
    }

    pub fn label(&mut self, id: &str, text: &str, color: u32) {
        self.label_impl(id, text, color, false);
    }

    pub fn label_centered(&mut self, id: &str, text: &str, color: u32) {
        self.label_impl(id, text, color, true);
    }

    pub fn badge(
        &mut self,
        id: &str,
        text: &str,
        fg: u32,
        bg: u32,
        bdr: u32,
        clickable: bool,
    ) -> bool {
        let sc = self.scale();
        let px = self.sc_px(7);
        let py = self.sc_px(2);
        let tw = font::text_width(text, sc);
        let r = self.alloc_rect_px(tw + px * 2, FONT_H * sc + py * 2);
        let a = self.interact(id, text, WidgetKind::Badge, r, clickable, true, true);
        let t = self.ui.theme;
        let bg_c = if a.hovered {
            t.pill_hover
        } else if bg != 0 {
            bg
        } else {
            t.pill_bg
        };
        let bdr_c = if a.focused {
            t.accent
        } else if bdr != 0 {
            bdr
        } else {
            t.pill_bdr
        };
        let fg_c = if fg != 0 { fg } else { t.text_pri };
        self.with_canvas(|c| {
            draw::rect(c, r, bg_c);
            draw::rect_outline(c, r, bdr_c, sc);
            draw::text_clipped(c, r.x + px, r.y + py, r.w - px * 2, text, fg_c);
        });
        if let Some(idx) = a.node_idx {
            self.ui.nodes[idx].clipped_label = tw > r.w - px * 2;
        }
        a.activated
    }

    pub fn button(&mut self, id: &str, label: &str, style: BtnStyle) -> bool {
        let sc = self.scale();
        let px = self.sc_px(10);
        let py = self.sc_px(4);
        let tw = font::text_width(label, sc);
        let r = self.alloc_rect_px(tw + px * 2, FONT_H * sc + py * 2);
        let dis = style == BtnStyle::Disabled;
        let a = self.interact(id, label, WidgetKind::Button, r, !dis, true, true);

        let t = self.ui.theme;
        let (bg, fg, mut bdr) = match style {
            BtnStyle::Disabled => (t.btn_dis_bg, t.btn_dis_fg, t.hairline),
            BtnStyle::Primary | BtnStyle::Active => {
                let c = if a.hovered { 0xFFFFFF } else { t.pill_act_bg };
                (c, t.pill_act_fg, c)
            }
            BtnStyle::Danger => (
                if a.hovered { 0x2B1111 } else { t.red_bg },
                t.red,
                t.red_bdr,
            ),
            BtnStyle::Ghost => {
                let b = if a.hovered { t.hover_bg } else { t.bg };
                (b, t.text_pri, if a.hovered { t.pill_bdr } else { b })
            }
            BtnStyle::Normal => (
                if a.hovered { t.pill_hover } else { t.pill_bg },
                t.text_pri,
                t.pill_bdr,
            ),
        };
        if a.focused {
            bdr = t.accent;
        }

        self.with_canvas(|c| {
            draw::rect(c, r, bg);
            draw::rect_outline(c, r, bdr, sc);
            draw::text_clipped(c, r.x + px, r.y + py, r.w - px * 2, label, fg);
        });
        if let Some(idx) = a.node_idx {
            let nd = &mut self.ui.nodes[idx];
            nd.disabled = dis;
            nd.clipped_label = tw > r.w - px * 2;
        }
        a.activated
    }

    #[allow(clippy::too_many_arguments)]
    fn choice_control(
        &mut self,
        id: &str,
        label: &str,
        kind: WidgetKind,
        cw_log: i32,
        on_io: Option<&mut bool>,
        radio_io: Option<&mut usize>,
        radio_opt: usize,
    ) -> bool {
        let sc = self.scale();
        let cw = self.sc_px(cw_log);
        let gap = self.sc_px(8);
        let tw = font::text_width(label, sc);
        let r = self.alloc_rect_px(
            cw + if tw > 0 { gap + tw } else { 0 },
            FONT_H * sc + self.sc_px(4),
        );
        let a = self.interact(id, label, kind, r, true, true, true);
        let mut changed = false;
        let on = match kind {
            WidgetKind::Radio => {
                if let Some(rv) = radio_io {
                    let mut is_on = *rv == radio_opt;
                    if a.activated && !is_on {
                        *rv = radio_opt;
                        is_on = true;
                        changed = true;
                    }
                    is_on
                } else {
                    false
                }
            }
            _ => {
                if let Some(bv) = on_io {
                    if a.activated {
                        *bv = !*bv;
                        changed = true;
                    }
                    *bv
                } else {
                    false
                }
            }
        };

        let t = self.ui.theme;
        let sh = self.sc_px(16);
        self.with_canvas(|c| {
            match kind {
                WidgetKind::Toggle => {
                    let trk = Rect::new(r.x, r.y + (r.h - sh) / 2, cw, sh);
                    draw::rect(c, trk, if on { t.green_bg } else { t.pill_bg });
                    draw::rect_outline(
                        c,
                        trk,
                        if a.focused {
                            t.accent
                        } else if on {
                            t.green
                        } else {
                            t.pill_bdr
                        },
                        sc,
                    );
                    let kb = (sh - sc * 4).max(sc * 2);
                    let kx = if on {
                        trk.x + trk.w - kb - sc * 2
                    } else {
                        trk.x + sc * 2
                    };
                    draw::rect(
                        c,
                        Rect::new(kx, trk.y + sc * 2, kb, kb),
                        if on { t.green } else { t.text_sec },
                    );
                }
                WidgetKind::Checkbox => {
                    let b = Rect::new(r.x, r.y + (r.h - cw) / 2, cw, cw);
                    draw::rect(c, b, if on { t.pill_act_bg } else { t.input_bg });
                    draw::rect_outline(
                        c,
                        b,
                        if a.focused {
                            t.accent
                        } else if on {
                            t.pill_act_bg
                        } else {
                            t.input_bdr
                        },
                        sc,
                    );
                    if on {
                        draw::rect(
                            c,
                            Rect::new(b.x + sc * 3, b.y + sc * 3, cw - sc * 6, cw - sc * 6),
                            t.pill_act_fg,
                        );
                    }
                }
                _ => {
                    let rad = cw / 2;
                    let cx = r.x + rad;
                    let cy = r.y + r.h / 2;
                    draw::circle(
                        c,
                        cx,
                        cy,
                        rad,
                        if a.focused {
                            t.accent
                        } else if on {
                            t.pill_act_bg
                        } else {
                            t.input_bdr
                        },
                    );
                    draw::circle(c, cx, cy, rad - sc, t.input_bg);
                    if on {
                        draw::circle(c, cx, cy, (rad - sc * 3).max(1), t.pill_act_bg);
                    }
                }
            }
            if tw > 0 {
                draw::text(
                    c,
                    r.x + cw + gap,
                    r.y + (r.h - FONT_H * sc) / 2,
                    label,
                    if a.hovered { t.accent } else { t.text_pri },
                );
            }
        });

        if let Some(idx) = a.node_idx {
            let nd = &mut self.ui.nodes[idx];
            nd.active = on;
            if kind == WidgetKind::Radio {
                let mut v = ValueStr::new();
                push_u64(&mut v, radio_opt as u64);
                nd.value = v;
            } else {
                nd.value.set(if on { "true" } else { "false" });
            }
        }
        changed
    }

    pub fn toggle(&mut self, id: &str, label: &str, val: &mut bool) -> bool {
        self.choice_control(id, label, WidgetKind::Toggle, 30, Some(val), None, 0)
    }

    pub fn checkbox(&mut self, id: &str, label: &str, val: &mut bool) -> bool {
        self.choice_control(id, label, WidgetKind::Checkbox, 14, Some(val), None, 0)
    }

    pub fn radio(&mut self, id: &str, label: &str, val: &mut usize, option_val: usize) -> bool {
        self.choice_control(
            id,
            label,
            WidgetKind::Radio,
            14,
            None,
            Some(val),
            option_val,
        )
    }

    fn draw_stepper_btn(&mut self, r: Rect, sym: &str, en: bool, hov: bool, ty: i32) {
        let sc = self.scale();
        let t = self.ui.theme;
        let bg = if !en {
            t.btn_dis_bg
        } else if hov {
            t.pill_hover
        } else {
            t.pill_bg
        };
        let bdr = if en { t.pill_bdr } else { t.hairline };
        let fg = if en { t.text_pri } else { t.btn_dis_fg };
        self.with_canvas(|c| {
            draw::rect(c, r, bg);
            draw::rect_outline(c, r, bdr, sc);
            draw::text(c, r.x + (r.w - FONT_W * sc) / 2, ty, sym, fg);
        });
    }

    pub fn stepper_i(
        &mut self,
        id: &str,
        label: &str,
        val: &mut i32,
        min_v: i32,
        max_v: i32,
        mut step: i32,
    ) -> bool {
        if max_v < min_v {
            return false;
        }
        if step <= 0 {
            step = 1;
        }
        *val = (*val).clamp(min_v, max_v);
        let old_val = *val;
        let sc = self.scale();
        let px = self.sc_px(8);
        let h = FONT_H * sc + self.sc_px(8);
        let mut btn_w = h;

        let min_s = fmt_i32::<32>(min_v);
        let max_s = fmt_i32::<32>(max_v);
        let w1 = font::text_width(min_s.as_str(), sc);
        let w2 = font::text_width(max_s.as_str(), sc);
        let vi = w1.max(w2).max(FONT_W * sc * 4);
        let mut val_w = vi + px * 2;
        let ctrl_w = btn_w * 2 + val_w;
        let (_, ctrl) = self.alloc_labeled_ctrl(label, ctrl_w, h);
        if ctrl.w < ctrl_w {
            btn_w = (ctrl.w / 3).min(h);
            val_w = (ctrl.w - btn_w * 2).max(0);
        }

        let r_dec = Rect::new(ctrl.x, ctrl.y, btn_w, ctrl.h);
        let r_val = Rect::new(ctrl.x + btn_w, ctrl.y, val_w, ctrl.h);
        let r_inc = Rect::new(r_val.x + val_w, ctrl.y, ctrl.w - btn_w - val_w, ctrl.h);

        let nidx = self.add_node(id, label, WidgetKind::Stepper, ctrl, true);
        let nid = nidx.map_or_else(IdStr::new, |i| self.ui.nodes[i].id);
        let mut foc = self.ui.is_focused(nid.as_str());
        let can_dec = *val > min_v;
        let can_inc = *val < max_v;
        let hov_ctrl = self.hit_visible(ctrl);
        let hov_dec = can_dec && self.hit_visible(r_dec);
        let hov_inc = can_inc && self.hit_visible(r_inc);
        let hov_val = self.hit_visible(r_val);
        if hov_dec || hov_inc {
            self.ui.cursor = Cursor::Pointer;
        } else if hov_val {
            self.ui.cursor = Cursor::Text;
        }

        let dec_id = fmt_id_trunc_suffix(nid.as_str(), 58, ":dec");
        let inc_id = fmt_id_trunc_suffix(nid.as_str(), 58, ":inc");

        let mut editing = !nid.is_empty() && self.ui.core_rt.stepper_edit_id == nid;
        let mut next_v = *val as i64;

        let text_origin_x = |s: &str| -> i32 {
            let vtw = font::text_width(s, sc);
            if vtw < r_val.w {
                r_val.x + (r_val.w - vtw) / 2
            } else {
                r_val.x
            }
        };

        let clear_edit = |ui: &mut crate::ui::Ui, editing: &mut bool| {
            ui.core_rt.stepper_edit_id.clear();
            ui.core_rt.stepper_edit_buf.clear();
            ui.core_rt.stepper_edit_cur = 0;
            ui.core_rt.stepper_edit_sel = 0;
            ui.core_rt.stepper_edit_drag = false;
            ui.core_rt.stepper_edit_drag_moved = false;
            *editing = false;
        };

        let commit_edit = |ui: &mut crate::ui::Ui, next_v: &mut i64, editing: &mut bool| {
            if let Ok(parsed) = ui.core_rt.stepper_edit_buf.as_str().parse::<i64>() {
                *next_v = parsed;
            }
            clear_edit(ui, editing);
        };

        let replace_sel = |buf: &mut SmallStr<24>, cur: &mut usize, sel: &mut usize, ins: &str| {
            let len = buf.len();
            let lo = (*cur).min(*sel).min(len);
            let hi = (*cur).max(*sel).min(len);
            let s = buf.as_str();
            let mut out = SmallStr::<24>::new();
            out.push_str(&s[..lo]);
            let room = 11usize.saturating_sub(lo + (len - hi));
            let take = ins.len().min(room);
            out.push_str(&ins[..take]);
            out.push_str(&s[hi..]);
            let valid = out
                .as_bytes()
                .iter()
                .enumerate()
                .all(|(i, &b)| b.is_ascii_digit() || (i == 0 && b == b'-' && min_v < 0));
            if !valid {
                return;
            }
            *buf = out;
            let npos = lo + take;
            *cur = npos;
            *sel = npos;
        };

        if self.ui.mouse_pressed && hov_ctrl {
            self.ui.set_focus_id(nid.as_str());
            foc = true;
            if hov_dec || hov_inc {
                if editing {
                    commit_edit(self.ui, &mut next_v, &mut editing);
                }
                let aid = if hov_dec { dec_id } else { inc_id };
                next_v += if hov_dec { -(step as i64) } else { step as i64 };
                self.ui.active_id = aid;
                self.ui.core_rt.stepper_rep_id = aid;
                self.ui.core_rt.stepper_rep_next_ms = self.ui.now_ms.saturating_add(400);
                self.ui.schedule_timer(400);
            } else if hov_val && !nid.is_empty() {
                let was_editing = editing;
                if !was_editing {
                    let cur_s = fmt_i32::<24>(*val);
                    let len = cur_s.len();
                    self.ui.core_rt.stepper_edit_id = nid;
                    self.ui.core_rt.stepper_edit_buf = cur_s;
                    self.ui.core_rt.stepper_edit_sel = 0;
                    self.ui.core_rt.stepper_edit_cur = len;
                    editing = true;
                } else if self.ui.click_count >= 2 {
                    let len = self.ui.core_rt.stepper_edit_buf.len();
                    self.ui.core_rt.stepper_edit_sel = 0;
                    self.ui.core_rt.stepper_edit_cur = len;
                } else {
                    let tx0 = text_origin_x(self.ui.core_rt.stepper_edit_buf.as_str());
                    let pos = font::byte_for_x(
                        self.ui.core_rt.stepper_edit_buf.as_str(),
                        self.ui.mouse_x - tx0,
                        sc,
                    ) as usize;
                    self.ui.core_rt.stepper_edit_cur = pos;
                    self.ui.core_rt.stepper_edit_sel = pos;
                }
                self.ui.core_rt.stepper_edit_drag = self.ui.click_count < 2;
                self.ui.core_rt.stepper_edit_drag_moved = was_editing;
                self.ui.core_rt.stepper_edit_drag_x0 = self.ui.mouse_x;
                self.ui.wants_redraw = true;
            }
        } else if self.ui.mouse_pressed && editing {
            commit_edit(self.ui, &mut next_v, &mut editing);
            self.ui.wants_redraw = true;
        } else if editing && self.ui.core_rt.stepper_edit_drag {
            if self.ui.mouse_down {
                let dx = (self.ui.mouse_x - self.ui.core_rt.stepper_edit_drag_x0).abs();
                if self.ui.core_rt.stepper_edit_drag_moved || dx >= (sc * 2).max(2) {
                    let s = self.ui.core_rt.stepper_edit_buf;
                    let tx0 = text_origin_x(s.as_str());
                    if !self.ui.core_rt.stepper_edit_drag_moved {
                        self.ui.core_rt.stepper_edit_drag_moved = true;
                        let anchor = font::byte_for_x(
                            s.as_str(),
                            self.ui.core_rt.stepper_edit_drag_x0 - tx0,
                            sc,
                        ) as usize;
                        self.ui.core_rt.stepper_edit_sel = anchor;
                    }
                    let pos = font::byte_for_x(s.as_str(), self.ui.mouse_x - tx0, sc) as usize;
                    self.ui.core_rt.stepper_edit_cur = pos;
                    self.ui.wants_redraw = true;
                }
            } else {
                self.ui.core_rt.stepper_edit_drag = false;
            }
        } else if self.ui.mouse_down && !self.ui.active_id.is_empty() {
            let dir = if can_dec
                && hov_dec
                && self.ui.active_id == dec_id
                && self.ui.core_rt.stepper_rep_id == dec_id
            {
                -1i64
            } else if can_inc
                && hov_inc
                && self.ui.active_id == inc_id
                && self.ui.core_rt.stepper_rep_id == inc_id
            {
                1i64
            } else {
                0i64
            };
            if dir != 0 {
                if self.ui.now_ms >= self.ui.core_rt.stepper_rep_next_ms {
                    next_v += dir * (step as i64);
                    self.ui.core_rt.stepper_rep_next_ms = self.ui.now_ms.saturating_add(80);
                    self.ui.wants_redraw = true;
                }
                let rem = self
                    .ui
                    .core_rt
                    .stepper_rep_next_ms
                    .saturating_sub(self.ui.now_ms);
                self.ui.schedule_timer(rem.clamp(1, 1000) as i32);
            }
        } else if self.ui.mouse_released
            && (self.ui.core_rt.stepper_rep_id == dec_id
                || self.ui.core_rt.stepper_rep_id == inc_id)
        {
            self.ui.core_rt.stepper_rep_id.clear();
            self.ui.core_rt.stepper_rep_next_ms = 0;
        }

        if editing && !foc {
            commit_edit(self.ui, &mut next_v, &mut editing);
        }

        if foc && self.ui.has_key && (self.ui.key_mods & (MOD_ALT | MOD_LOGO)) == 0 {
            let k = self.ui.key_sym;
            let ctrl_mod = (self.ui.key_mods & MOD_CTRL) != 0;
            let shift_mod = (self.ui.key_mods & MOD_SHIFT) != 0;
            let utf8_byte = self.ui.key_utf8.as_str().as_bytes().first().copied();
            let digit_ch: Option<u8> = if ctrl_mod {
                None
            } else if let Some(b) = utf8_byte
                && b.is_ascii_digit()
            {
                Some(b)
            } else if (b'0' as u32..=b'9' as u32).contains(&k) {
                Some(k as u8)
            } else if (0xFFB0..=0xFFB9).contains(&k) {
                Some(b'0' + (k - 0xFFB0) as u8)
            } else {
                None
            };
            let is_minus_sign =
                !ctrl_mod && min_v < 0 && (utf8_byte == Some(b'-') || k == b'-' as u32);
            let mut ok = true;

            if ctrl_mod && (k == b'a' as u32 || k == b'A' as u32) && !nid.is_empty() {
                if !editing {
                    let cur_s = fmt_i32::<24>(*val);
                    self.ui.core_rt.stepper_edit_id = nid;
                    self.ui.core_rt.stepper_edit_buf = cur_s;
                    editing = true;
                }
                self.ui.core_rt.stepper_edit_sel = 0;
                self.ui.core_rt.stepper_edit_cur = self.ui.core_rt.stepper_edit_buf.len();
            } else if ctrl_mod && (k == b'c' as u32 || k == b'C' as u32 || k == b'x' as u32 || k == b'X' as u32) {
                let is_cut = k == b'x' as u32 || k == b'X' as u32;
                let s = if editing {
                    self.ui.core_rt.stepper_edit_buf
                } else {
                    fmt_i32::<24>(*val)
                };
                let (lo, hi) = if editing {
                    let a = self.ui.core_rt.stepper_edit_cur.min(s.len());
                    let b = self.ui.core_rt.stepper_edit_sel.min(s.len());
                    if a == b { (0, s.len()) } else { (a.min(b), a.max(b)) }
                } else {
                    (0, s.len())
                };
                let _ = self.ui.clipboard_write(&s.as_str()[lo..hi]);
                if is_cut && editing && lo != hi {
                    let mut buf = self.ui.core_rt.stepper_edit_buf;
                    let mut cur = hi;
                    let mut sel = lo;
                    replace_sel(&mut buf, &mut cur, &mut sel, "");
                    self.ui.core_rt.stepper_edit_buf = buf;
                    self.ui.core_rt.stepper_edit_cur = cur;
                    self.ui.core_rt.stepper_edit_sel = sel;
                }
            } else if ctrl_mod && (k == b'v' as u32 || k == b'V' as u32) && !nid.is_empty() {
                let mut clip = String::new();
                if self.ui.clipboard_read(&mut clip) {
                    if !editing {
                        let cur_s = fmt_i32::<24>(*val);
                        let len = cur_s.len();
                        self.ui.core_rt.stepper_edit_id = nid;
                        self.ui.core_rt.stepper_edit_buf = cur_s;
                        self.ui.core_rt.stepper_edit_sel = 0;
                        self.ui.core_rt.stepper_edit_cur = len;
                        editing = true;
                    }
                    let cur_len = self.ui.core_rt.stepper_edit_buf.len();
                    let cur_lo = self
                        .ui
                        .core_rt
                        .stepper_edit_cur
                        .min(self.ui.core_rt.stepper_edit_sel)
                        .min(cur_len);
                    let cur_hi = self
                        .ui
                        .core_rt
                        .stepper_edit_cur
                        .max(self.ui.core_rt.stepper_edit_sel)
                        .min(cur_len);
                    let allow_lead_minus = min_v < 0
                        && cur_lo == 0
                        && !self.ui.core_rt.stepper_edit_buf.as_bytes()[cur_hi..].contains(&b'-');
                    let mut filtered = SmallStr::<24>::new();
                    for (ci, b) in clip.trim().bytes().enumerate() {
                        if b.is_ascii_digit() || (ci == 0 && b == b'-' && allow_lead_minus) {
                            let arr = [b];
                            if let Ok(ch_str) = core::str::from_utf8(&arr) {
                                filtered.push_str(ch_str);
                            }
                        }
                    }
                    if !filtered.is_empty() {
                        let mut buf = self.ui.core_rt.stepper_edit_buf;
                        let mut cur = self.ui.core_rt.stepper_edit_cur;
                        let mut sel = self.ui.core_rt.stepper_edit_sel;
                        replace_sel(&mut buf, &mut cur, &mut sel, filtered.as_str());
                        self.ui.core_rt.stepper_edit_buf = buf;
                        self.ui.core_rt.stepper_edit_cur = cur;
                        self.ui.core_rt.stepper_edit_sel = sel;
                    }
                }
            } else if let Some(d) = digit_ch
                && !nid.is_empty()
            {
                if !editing {
                    let cur_s = fmt_i32::<24>(*val);
                    let len = cur_s.len();
                    self.ui.core_rt.stepper_edit_id = nid;
                    self.ui.core_rt.stepper_edit_buf = cur_s;
                    self.ui.core_rt.stepper_edit_sel = 0;
                    self.ui.core_rt.stepper_edit_cur = len;
                    editing = true;
                }
                let arr = [d];
                if let Ok(ch_str) = core::str::from_utf8(&arr) {
                    let mut buf = self.ui.core_rt.stepper_edit_buf;
                    let mut cur = self.ui.core_rt.stepper_edit_cur;
                    let mut sel = self.ui.core_rt.stepper_edit_sel;
                    replace_sel(&mut buf, &mut cur, &mut sel, ch_str);
                    self.ui.core_rt.stepper_edit_buf = buf;
                    self.ui.core_rt.stepper_edit_cur = cur;
                    self.ui.core_rt.stepper_edit_sel = sel;
                }
            } else if editing && is_minus_sign {
                let len = self.ui.core_rt.stepper_edit_buf.len();
                let lo = self
                    .ui
                    .core_rt
                    .stepper_edit_cur
                    .min(self.ui.core_rt.stepper_edit_sel)
                    .min(len);
                let hi = self
                    .ui
                    .core_rt
                    .stepper_edit_cur
                    .max(self.ui.core_rt.stepper_edit_sel)
                    .min(len);
                if lo == 0 && !self.ui.core_rt.stepper_edit_buf.as_bytes()[hi..].contains(&b'-') {
                    let mut buf = self.ui.core_rt.stepper_edit_buf;
                    let mut cur = self.ui.core_rt.stepper_edit_cur;
                    let mut sel = self.ui.core_rt.stepper_edit_sel;
                    replace_sel(&mut buf, &mut cur, &mut sel, "-");
                    self.ui.core_rt.stepper_edit_buf = buf;
                    self.ui.core_rt.stepper_edit_cur = cur;
                    self.ui.core_rt.stepper_edit_sel = sel;
                }
            } else if (k == KEY_BACKSPACE || k == KEY_DELETE) && !nid.is_empty() {
                if !editing {
                    let cur_s = fmt_i32::<24>(*val);
                    let len = cur_s.len();
                    self.ui.core_rt.stepper_edit_id = nid;
                    self.ui.core_rt.stepper_edit_buf = cur_s;
                    self.ui.core_rt.stepper_edit_cur = len;
                    self.ui.core_rt.stepper_edit_sel = len;
                    editing = true;
                }
                let mut buf = self.ui.core_rt.stepper_edit_buf;
                let mut cur = self.ui.core_rt.stepper_edit_cur.min(buf.len());
                let mut sel = self.ui.core_rt.stepper_edit_sel.min(buf.len());
                if cur != sel {
                    replace_sel(&mut buf, &mut cur, &mut sel, "");
                } else if k == KEY_BACKSPACE && cur > 0 {
                    sel = cur - 1;
                    replace_sel(&mut buf, &mut cur, &mut sel, "");
                } else if k == KEY_DELETE && cur < buf.len() {
                    sel = cur + 1;
                    replace_sel(&mut buf, &mut cur, &mut sel, "");
                }
                self.ui.core_rt.stepper_edit_buf = buf;
                self.ui.core_rt.stepper_edit_cur = cur;
                self.ui.core_rt.stepper_edit_sel = sel;
            } else if editing && is_enter_key(k) {
                commit_edit(self.ui, &mut next_v, &mut editing);
            } else if editing && k == KEY_ESCAPE {
                clear_edit(self.ui, &mut editing);
            } else if editing && (k == KEY_LEFT || k == KEY_RIGHT || k == KEY_HOME || k == KEY_END) {
                let len = self.ui.core_rt.stepper_edit_buf.len();
                let mut cur = self.ui.core_rt.stepper_edit_cur.min(len);
                let mut sel = self.ui.core_rt.stepper_edit_sel.min(len);
                let next_pos = match k {
                    KEY_LEFT => {
                        if !shift_mod && cur != sel {
                            cur.min(sel)
                        } else {
                            cur.saturating_sub(1)
                        }
                    }
                    KEY_RIGHT => {
                        if !shift_mod && cur != sel {
                            cur.max(sel)
                        } else {
                            (cur + 1).min(len)
                        }
                    }
                    KEY_HOME => 0,
                    _ => len,
                };
                cur = next_pos;
                if !shift_mod {
                    sel = next_pos;
                }
                self.ui.core_rt.stepper_edit_cur = cur;
                self.ui.core_rt.stepper_edit_sel = sel;
            } else if k == KEY_DOWN || (!editing && (k == KEY_LEFT || k == b'-' as u32)) {
                if editing {
                    commit_edit(self.ui, &mut next_v, &mut editing);
                }
                next_v -= step as i64;
            } else if k == KEY_UP || (!editing && (k == KEY_RIGHT || k == b'+' as u32)) {
                if editing {
                    commit_edit(self.ui, &mut next_v, &mut editing);
                }
                next_v += step as i64;
            } else if !editing && k == KEY_HOME {
                next_v = min_v as i64;
            } else if !editing && k == KEY_END {
                next_v = max_v as i64;
            } else {
                ok = false;
            }
            if ok {
                self.ui.has_key = false;
                self.ui.key_consumed = true;
                self.ui.wants_redraw = true;
            }
        }

        *val = next_v.clamp(min_v as i64, max_v as i64) as i32;
        let changed = *val != old_val;
        let cur_s = fmt_i32::<64>(*val);
        let edit_s = self.ui.core_rt.stepper_edit_buf;
        let disp_s = if editing {
            edit_s.as_str()
        } else {
            cur_s.as_str()
        };
        let ty = ctrl.y + (ctrl.h - FONT_H * sc) / 2;
        let tx = text_origin_x(disp_s);
        let edit_cur = self.ui.core_rt.stepper_edit_cur.min(disp_s.len());
        let edit_sel = self.ui.core_rt.stepper_edit_sel.min(disp_s.len());
        let t = self.ui.theme;
        self.with_canvas(|c| {
            draw::rect(c, r_val, t.input_bg);
            let vbdr = if editing { t.input_focus } else { t.pill_bdr };
            draw::hline(c, r_val.x, r_val.y, r_val.w, vbdr, sc);
            draw::hline(c, r_val.x, r_val.y + r_val.h - sc, r_val.w, vbdr, sc);
            let prev = c.clip;
            c.clip = prev.intersect(r_val);
            if editing && edit_cur != edit_sel {
                let slo = edit_cur.min(edit_sel) as i32;
                let shi = edit_cur.max(edit_sel) as i32;
                draw::text_selected(
                    c,
                    tx,
                    ty,
                    disp_s,
                    slo,
                    shi,
                    t.text_pri,
                    t.pill_act_bg,
                    t.pill_act_fg,
                );
            } else {
                draw::text_clipped(c, tx, ty, r_val.w, disp_s, t.text_pri);
            }
            if editing {
                let cx = (tx + font::x_for_byte(disp_s, edit_cur as i32, sc))
                    .clamp(r_val.x + sc, r_val.x + r_val.w - sc * 2);
                draw::rect(c, Rect::new(cx, ty, sc.max(1), FONT_H * sc), t.accent);
            }
            c.clip = prev;
        });
        self.draw_stepper_btn(r_dec, "-", *val > min_v, hov_dec, ty);
        self.draw_stepper_btn(r_inc, "+", *val < max_v, hov_inc, ty);
        if foc {
            self.with_canvas(|c| draw::focus_ring(c, ctrl, t.accent));
        }
        if let Some(i) = nidx {
            let nd = &mut self.ui.nodes[i];
            nd.hovered = hov_ctrl;
            nd.focused = foc;
            nd.active = changed;
            nd.value = cur_s;
        }
        changed
    }

    pub fn chip(&mut self, id: &str, label: &str, selected: bool, removable: bool) -> ChipOutcome {
        let sc = self.scale();
        let px = self.sc_px(9);
        let py = self.sc_px(3);
        let tw = font::text_width(label, sc);
        let cg = if removable { self.sc_px(6) } else { 0 };
        let cw = if removable {
            FONT_W * sc + self.sc_px(4)
        } else {
            0
        };
        let r = self.alloc_rect_px(px * 2 + tw + cg + cw, FONT_H * sc + py * 2);
        let rc = if removable {
            let xw = (px + cw).min(r.w);
            Rect::new(r.x + r.w - xw, r.y, xw, r.h)
        } else {
            Rect::ZERO
        };

        let nidx = self.add_node(id, label, WidgetKind::Chip, r, true);
        let nid = nidx.map_or_else(IdStr::new, |i| self.ui.nodes[i].id);
        let hov = self.hit_visible(r);
        let hc = removable && self.hit_visible(rc);
        let mut foc = self.ui.is_focused(nid.as_str());
        let mut clicked = false;
        let mut removed = false;

        if hov {
            self.ui.cursor = Cursor::Pointer;
            if self.ui.mouse_pressed {
                if hc {
                    removed = true;
                } else {
                    clicked = true;
                    self.ui.set_focus_id(nid.as_str());
                    foc = true;
                }
            }
        }
        if foc && self.ui.has_key {
            if is_enter_key(self.ui.key_sym) || self.ui.key_sym == KEY_SPACE {
                clicked = true;
                self.ui.has_key = false;
                self.ui.key_consumed = true;
            } else if removable
                && (self.ui.key_sym == KEY_DELETE || self.ui.key_sym == KEY_BACKSPACE)
            {
                removed = true;
                self.ui.has_key = false;
                self.ui.key_consumed = true;
            }
        }

        let bh = hov && !hc;
        let t = self.ui.theme;
        let bg = if selected {
            if bh { 0xFFFFFF } else { t.pill_act_bg }
        } else if bh {
            t.pill_hover
        } else {
            t.pill_bg
        };
        let bdr = if selected { t.pill_act_bg } else { t.pill_bdr };
        let mlw = r.w - px * 2 - cg - cw;
        let ty = r.y + (r.h - FONT_H * sc) / 2;
        self.with_canvas(|c| {
            draw::rect(c, r, bg);
            draw::rect_outline(c, r, bdr, sc);
            if mlw > 0 {
                draw::text_clipped(
                    c,
                    r.x + px,
                    ty,
                    mlw,
                    label,
                    if selected { t.pill_act_fg } else { t.text_pri },
                );
            }
            if removable && rc.w > 0 {
                if hc {
                    draw::rect(
                        c,
                        Rect::new(rc.x + sc, rc.y + sc, rc.w - sc * 2, rc.h - sc * 2),
                        if selected { t.pill_bdr } else { t.red_bg },
                    );
                }
                draw::text(
                    c,
                    rc.x + (rc.w - FONT_W * sc) / 2,
                    ty,
                    "x",
                    if hc {
                        t.red
                    } else if selected {
                        t.pill_act_fg
                    } else {
                        t.text_sec
                    },
                );
            }
            if foc {
                draw::focus_ring(c, r, t.accent);
            }
        });
        if let Some(i) = nidx {
            let nd = &mut self.ui.nodes[i];
            nd.hovered = hov;
            nd.focused = foc;
            nd.active = selected || clicked;
            nd.clipped_label = mlw > 0 && tw > mlw;
            nd.value.set(if selected { "selected" } else { "" });
        }
        ChipOutcome { clicked, removed }
    }

    fn accordion_begin_internal(&mut self, id: &str, title: &str, open: &mut bool) -> bool {
        let sc = self.scale();
        let px = self.sc_px(10);
        let hdr = self.alloc_rect_px(0, FONT_H * sc + self.sc_px(10));
        let a = self.interact(id, title, WidgetKind::Accordion, hdr, true, true, true);
        if a.activated {
            *open = !*open;
            self.ui.wants_redraw = true;
        }
        let is_open = *open;
        let t = self.ui.theme;
        let ty = hdr.y + (hdr.h - FONT_H * sc) / 2;
        let tx = hdr.x + px + FONT_W * sc + self.sc_px(8);
        let atw = (hdr.x + hdr.w - px) - tx;
        let tw = font::text_width(title, sc);
        self.with_canvas(|c| {
            draw::rect(
                c,
                hdr,
                if a.hovered {
                    t.row_hover
                } else if is_open {
                    t.sub_bg
                } else {
                    t.panel_bg
                },
            );
            draw::rect_outline(c, hdr, t.hairline, sc);
            if a.focused {
                draw::focus_ring(c, hdr, t.accent);
            }
            draw::text(
                c,
                hdr.x + px,
                ty,
                if is_open { "v" } else { ">" },
                if is_open { t.accent } else { t.text_sec },
            );
            if atw > 0 {
                draw::text_clipped(
                    c,
                    tx,
                    ty,
                    atw,
                    title,
                    if a.hovered || is_open {
                        t.text_pri
                    } else {
                        t.text_sec
                    },
                );
            }
        });
        if let Some(idx) = a.node_idx {
            let nd = &mut self.ui.nodes[idx];
            nd.active = is_open;
            nd.clipped_label = atw > 0 && tw > atw;
            nd.value.set(if is_open { "open" } else { "closed" });
        }
        if !is_open || self.ui.stack.len() >= UI_MAX_STACK {
            return false;
        }
        let (ah, parent_node) = match self.ui.stack.last() {
            Some(p) => (
                (p.bounds.y + p.bounds.h - p.pad) - (hdr.y + hdr.h),
                p.node_idx,
            ),
            None => (0, -1),
        };
        let ind = self.sc_px(12);
        let by = hdr.y + hdr.h;
        let bw = (hdr.w - ind).max(0);
        let pad = self.sc_px(8);
        let gap = self.sc_px(6);
        self.push_layout(
            Rect::new(hdr.x + ind, by, bw, ah.max(0)),
            pad,
            gap,
            LayoutDir::VBox,
            parent_node,
        )
    }

    fn accordion_end_internal(&mut self) {
        if self.ui.stack_overflow_depth > 0 || self.ui.stack.len() <= 1 {
            return;
        }
        let sc = self.scale();
        let Some(&lay) = self.ui.stack.last() else {
            return;
        };
        self.pop_layout();
        let mut uh = (lay.cur_y - lay.bounds.y) + lay.pad
            - if lay.cur_y > lay.bounds.y + lay.pad {
                lay.gap
            } else {
                0
            };
        if uh < lay.pad * 2 {
            uh = lay.pad * 2;
        }
        if lay.bounds.h > 0 && uh > lay.bounds.h {
            uh = lay.bounds.h;
        }
        if uh > 0 {
            let hairline = self.ui.theme.hairline;
            self.with_canvas(|c| {
                draw::vline(c, lay.bounds.x, lay.bounds.y, uh, hairline, sc);
                draw::hline(
                    c,
                    lay.bounds.x,
                    lay.bounds.y + uh - sc,
                    lay.bounds.w,
                    hairline,
                    sc,
                );
            });
        }
        if let Some(p) = self.ui.stack.last_mut()
            && p.dir == LayoutDir::VBox
        {
            p.cur_y = lay.bounds.y.saturating_add(uh).saturating_add(p.gap);
        }
    }

    #[inline]
    pub fn accordion(
        &mut self,
        id: &str,
        title: &str,
        mut open: bool,
        body: impl FnOnce(&mut Self),
    ) -> bool {
        if self.accordion_begin_internal(id, title, &mut open) {
            body(self);
            self.accordion_end_internal();
        }
        open
    }

    fn draw_choice_strip(
        &mut self,
        id: &str,
        labels: &[&str],
        active_idx: &mut usize,
        is_tabs: bool,
    ) -> bool {
        if labels.is_empty() {
            return false;
        }
        let sc = self.scale();
        let px = self.sc_px(10);
        let py = self.sc_px(4);
        let gap = self.sc_px(if is_tabs { 2 } else { 6 });
        let h = FONT_H * sc + py * 2;
        let mut total_w = 0i32;
        for (i, &lbl) in labels.iter().enumerate() {
            total_w += font::text_width(lbl, sc) + px * 2;
            if i + 1 < labels.len() {
                total_w += gap;
            }
        }
        let strip = self.alloc_rect_px(total_w, h);
        let base = if !id.is_empty() {
            id
        } else if is_tabs {
            "tab"
        } else {
            "pill"
        };
        let mut cx = strip.x;
        let mut changed = false;
        let count = labels.len();
        let t = self.ui.theme;

        for (i, &lbl) in labels.iter().enumerate() {
            let bw = font::text_width(lbl, sc) + px * 2;
            let r = Rect::new(cx, strip.y, bw, h);
            cx += bw + gap;

            let mut iid = IdStr::new();
            iid.push_str(base);
            iid.push_str("_");
            push_u64(&mut iid, i as u64);

            let a = self.interact(
                iid.as_str(),
                lbl,
                if is_tabs {
                    WidgetKind::Tab
                } else {
                    WidgetKind::Pill
                },
                r,
                true,
                true,
                true,
            );
            if a.activated && *active_idx != i {
                *active_idx = i;
                changed = true;
            }
            if a.focused && self.ui.has_key {
                let target = if self.ui.key_sym == KEY_RIGHT && i + 1 < count {
                    Some(i + 1)
                } else if self.ui.key_sym == KEY_LEFT && i > 0 {
                    Some(i - 1)
                } else {
                    None
                };
                if let Some(next_i) = target {
                    *active_idx = next_i;
                    changed = true;
                    let mut nid = IdStr::new();
                    nid.push_str(base);
                    nid.push_str("_");
                    push_u64(&mut nid, next_i as u64);
                    self.ui.set_focus_id(nid.as_str());
                    self.ui.has_key = false;
                    self.ui.key_consumed = true;
                }
            }
            let sel = *active_idx == i;
            self.with_canvas(|c| {
                if is_tabs {
                    draw::rect(
                        c,
                        r,
                        if sel {
                            t.row_sel
                        } else if a.hovered {
                            t.hover_bg
                        } else {
                            t.bar_bg
                        },
                    );
                    if sel {
                        draw::hline(c, r.x, r.y + r.h - sc * 2, r.w, t.accent, sc * 2);
                    } else if a.focused {
                        draw::rect_outline(c, r, t.accent, sc);
                    }
                    draw::text(
                        c,
                        r.x + px,
                        r.y + py,
                        lbl,
                        if sel {
                            t.accent
                        } else if a.hovered {
                            t.text_pri
                        } else {
                            t.text_sec
                        },
                    );
                } else {
                    draw::rect(
                        c,
                        r,
                        if sel {
                            t.pill_act_bg
                        } else if a.hovered {
                            t.pill_hover
                        } else {
                            t.pill_bg
                        },
                    );
                    draw::rect_outline(
                        c,
                        r,
                        if a.focused {
                            t.accent
                        } else if sel {
                            t.pill_act_bg
                        } else {
                            t.pill_bdr
                        },
                        sc,
                    );
                    draw::text(
                        c,
                        r.x + px,
                        r.y + py,
                        lbl,
                        if sel { t.pill_act_fg } else { t.text_pri },
                    );
                }
            });
            if let Some(idx) = a.node_idx {
                self.ui.nodes[idx].active = sel;
            }
        }
        changed
    }

    pub fn tabs(&mut self, id: &str, labels: &[&str], active_idx: &mut usize) -> bool {
        self.draw_choice_strip(id, labels, active_idx, true)
    }

    pub fn pills(&mut self, id: &str, labels: &[&str], active_idx: &mut usize) -> bool {
        self.draw_choice_strip(id, labels, active_idx, false)
    }

    pub fn select(&mut self, id: &str, label: &str, options: &[&str], idx: &mut usize) -> bool {
        if options.is_empty() {
            return false;
        }
        let count = options.len();
        if *idx >= count {
            *idx = count - 1;
        }
        let sc = self.scale();
        let px = self.sc_px(10);
        let py = self.sc_px(4);
        let mut max_ow = 0i32;
        for &opt in options {
            let ow = font::text_width(opt, sc);
            if ow > max_ow {
                max_ow = ow;
            }
        }
        let (_, box_r) = self.alloc_labeled_ctrl(
            label,
            max_ow + FONT_W * sc * 4 + px * 2,
            FONT_H * sc + py * 2,
        );
        let a = self.interact(id, label, WidgetKind::Select, box_r, true, true, true);
        let mut changed = false;
        if a.activated {
            *idx = (*idx + 1) % count;
            changed = true;
        } else if a.focused
            && self.ui.has_key
            && (self.ui.key_sym == KEY_RIGHT || self.ui.key_sym == KEY_LEFT)
        {
            *idx = if self.ui.key_sym == KEY_RIGHT {
                (*idx + 1) % count
            } else {
                (*idx + count - 1) % count
            };
            changed = true;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
        }

        let cur = options[*idx];
        let t = self.ui.theme;
        let ty = box_r.y + (box_r.h - FONT_H * sc) / 2;
        let rx = box_r.x + box_r.w - px - FONT_W * sc;
        let ox0 = box_r.x + px + FONT_W * sc * 2;
        let ow = rx - ox0 - FONT_W * sc;
        let tw = font::text_width(cur, sc);
        self.with_canvas(|c| {
            draw::rect(c, box_r, if a.hovered { t.pill_hover } else { t.pill_bg });
            draw::rect_outline(c, box_r, if a.focused { t.accent } else { t.pill_bdr }, sc);
            draw::text(c, box_r.x + px, ty, "<", t.text_sec);
            draw::text(c, rx, ty, ">", t.text_sec);
            if ow > 0 {
                let tx = if tw < ow { ox0 + (ow - tw) / 2 } else { ox0 };
                draw::text_clipped(c, tx, ty, ow, cur, t.text_pri);
            }
        });
        if let Some(nidx) = a.node_idx {
            let nd = &mut self.ui.nodes[nidx];
            nd.active = changed;
            nd.clipped_label = ow > 0 && tw > ow;
            nd.value.set(cur);
        }
        changed
    }

    pub fn kv_row(
        &mut self,
        id: &str,
        key: &str,
        val: &str,
        val_color: u32,
        clickable: bool,
    ) -> bool {
        let sc = self.scale();
        let px = self.sc_px(8);
        let r = self.alloc_rect_px(0, FONT_H * sc + self.sc_px(8));
        let a = self.interact(id, key, WidgetKind::KvRow, r, clickable, true, true);
        let t = self.ui.theme;
        let ty = r.y + (r.h - FONT_H * sc) / 2;
        let iw = r.w - px * 2;
        let gap = self.sc_px(12);
        let kw = font::text_width(key, sc);
        let vw = font::text_width(val, sc);
        let mvw = if iw > gap { iw - gap } else { iw };
        let mut uvw = vw.min(mvw);
        let mut mkw = iw - uvw - gap;
        if mkw < iw / 3 && kw > 0 {
            mkw = iw / 3;
            uvw = (iw - mkw - gap).max(0);
        }
        let vfg = if val_color != 0 {
            val_color
        } else {
            t.text_pri
        };
        self.with_canvas(|c| {
            if a.hovered {
                draw::rect(c, r, t.row_hover);
            }
            if a.focused {
                draw::rect_outline(c, r, t.accent, sc);
            }
            draw::hline(c, r.x, r.y + r.h - sc, r.w, t.row_sep, sc);
            if mkw > 0 && !key.is_empty() {
                draw::text_clipped(
                    c,
                    r.x + px,
                    ty,
                    mkw,
                    key,
                    if a.hovered { t.text_pri } else { t.text_sec },
                );
            }
            if uvw > 0 && !val.is_empty() {
                draw::text_clipped(c, r.x + r.w - px - vw.min(uvw), ty, uvw, val, vfg);
            }
        });
        if let Some(idx) = a.node_idx {
            let nd = &mut self.ui.nodes[idx];
            nd.clipped_label = mkw > 0 && kw > mkw;
            nd.value.set(val);
        }
        a.activated
    }

    fn slider_core(
        &mut self,
        id: &str,
        label: &str,
        norm: &mut f32,
        val_text: &str,
        width_log: i32,
        step_norm: f32,
    ) -> (bool, Option<usize>) {
        let sc = self.scale();
        let trk_h = self.sc_px(18);
        let lbl_h = if !label.is_empty() {
            FONT_H * sc + self.sc_px(4)
        } else {
            0
        };
        let r = self.alloc_rect_px(
            self.sc_px(if width_log > 0 { width_log } else { 180 }),
            lbl_h + trk_h,
        );
        let thit = Rect::new(r.x, r.y + lbl_h, r.w, trk_h);
        let idx = self.add_node(id, label, WidgetKind::Slider, thit, true);
        let nid = idx.map_or_else(IdStr::new, |i| self.ui.nodes[i].id);
        let hov = self.hit_visible(thit);
        let mut drag = !self.ui.active_id.is_empty()
            && !nid.is_empty()
            && self.ui.active_id == nid
            && self.ui.mouse_down;
        let mut foc = self.ui.is_focused(nid.as_str());
        let mut changed = false;

        if hov || drag {
            self.ui.cursor = Cursor::EwResize;
        }
        if hov && self.ui.mouse_pressed {
            self.ui.active_id = nid;
            self.ui.set_focus_id(nid.as_str());
            drag = true;
            foc = true;
        }
        if drag && thit.w > 1 {
            let nf = (((self.ui.mouse_x as i64 - thit.x as i64) as f64) / ((thit.w - 1) as f64))
                .clamp(0.0, 1.0) as f32;
            if (nf - *norm).abs() > 1e-6 {
                *norm = nf;
                changed = true;
            }
        } else if foc && self.ui.has_key {
            let d = if self.ui.key_sym == KEY_LEFT {
                -step_norm
            } else if self.ui.key_sym == KEY_RIGHT {
                step_norm
            } else if self.ui.key_sym == KEY_HOME {
                -*norm
            } else if self.ui.key_sym == KEY_END {
                1.0 - *norm
            } else {
                0.0
            };
            if d != 0.0 {
                let nf = (*norm + d).clamp(0.0, 1.0);
                if nf != *norm {
                    *norm = nf;
                    changed = true;
                }
                self.ui.has_key = false;
                self.ui.key_consumed = true;
            }
        }

        let t = self.ui.theme;
        let vw = if lbl_h > 0 {
            font::text_width(val_text, sc)
        } else {
            0
        };
        let gap6 = self.sc_px(6);
        let bh = self.sc_px(6);
        let tw = self.sc_px(8);
        let th = self.sc_px(14);
        let norm_v = *norm;
        self.with_canvas(|c| {
            if lbl_h > 0 {
                draw::text_clipped(c, r.x, r.y, r.w - vw - gap6, label, t.text_pri);
                draw::text(c, r.x + r.w - vw, r.y, val_text, t.text_sec);
            }
            draw::progress(
                c,
                Rect::new(thit.x, thit.y + (thit.h - bh) / 2, thit.w, bh),
                norm_v,
                t.track_bg,
                if hov || drag { t.accent } else { t.prog_run },
            );
            draw::rect(
                c,
                Rect::new(
                    thit.x + (((thit.w - tw) as f32) * norm_v + 0.5) as i32,
                    thit.y + (thit.h - th) / 2,
                    tw,
                    th,
                ),
                if drag || foc { t.accent } else { t.pill_act_bg },
            );
            if foc {
                draw::rect_outline(c, thit, t.input_focus, sc);
            }
        });
        if let Some(i) = idx {
            let nd = &mut self.ui.nodes[i];
            nd.hovered = hov;
            nd.focused = foc;
            nd.active = drag;
            nd.value.set(val_text);
        }
        (changed, idx)
    }

    pub fn slider_f(
        &mut self,
        id: &str,
        label: &str,
        val: &mut f32,
        min_v: f32,
        max_v: f32,
        width_log: i32,
    ) -> bool {
        if !min_v.is_finite() || !max_v.is_finite() || max_v <= min_v {
            return false;
        }
        if !val.is_finite() || *val < min_v {
            *val = min_v;
        }
        if *val > max_v {
            *val = max_v;
        }
        let span = (max_v as f64) - (min_v as f64);
        let mut norm = (((*val as f64) - (min_v as f64)) / span) as f32;
        let vbuf = fmt_f32_2(*val);
        let (changed, nidx) =
            self.slider_core(id, label, &mut norm, vbuf.as_str(), width_log, 0.05);
        if !changed {
            return false;
        }
        let nv = (min_v as f64) + (norm as f64) * span;
        *val = nv.clamp(min_v as f64, max_v as f64) as f32;
        if let Some(i) = nidx {
            self.ui.nodes[i].value = fmt_f32_2(*val);
        }
        true
    }

    pub fn slider_i(
        &mut self,
        id: &str,
        label: &str,
        val: &mut i32,
        min_v: i32,
        max_v: i32,
        width_log: i32,
    ) -> bool {
        if max_v <= min_v {
            return false;
        }
        *val = (*val).clamp(min_v, max_v);
        let span = ((max_v as i64) - (min_v as i64)) as f64;
        let mut norm = ((((*val as i64) - (min_v as i64)) as f64) / span) as f32;
        let vbuf = fmt_i32::<32>(*val);
        let (changed, nidx) = self.slider_core(
            id,
            label,
            &mut norm,
            vbuf.as_str(),
            width_log,
            (1.0 / span) as f32,
        );
        if !changed {
            return false;
        }
        let nv = ((min_v as i64) + ((norm as f64) * span + 0.5) as i64)
            .clamp(min_v as i64, max_v as i64) as i32;
        let actually = nv != *val;
        *val = nv;
        if let Some(i) = nidx {
            self.ui.nodes[i].value = fmt_i32(*val);
        }
        actually
    }

    pub fn progress(
        &mut self,
        id: &str,
        frac: f32,
        h: i32,
        fill_rgb: u32,
        label: Option<&str>,
    ) {
        let sc = self.scale();
        let bh = self.sc_px(if h > 0 { h } else { 6 });
        let lbl = label.unwrap_or("");
        let lh = if !lbl.is_empty() {
            FONT_H * sc + self.sc_px(3)
        } else {
            0
        };
        let r = self.alloc_rect_px(0, lh + bh);
        let bar = Rect::new(r.x, r.y + lh, r.w, bh);
        let t = self.ui.theme;
        let fill = if fill_rgb != 0 { fill_rgb } else { t.prog_run };
        self.with_canvas(|c| {
            if lh > 0 {
                draw::text_clipped(c, r.x, r.y, r.w, lbl, t.text_sec);
            }
            draw::progress(c, bar, frac, t.track_bg, fill);
        });
        if let Some(idx) = self.add_node(id, lbl, WidgetKind::Progress, bar, false) {
            let cl = if !frac.is_finite() || frac < 0.0 {
                0.0
            } else {
                frac.min(1.0)
            };
            let pct = (cl * 100.0 + 0.5) as i32;
            let mut v = ValueStr::new();
            push_i32(&mut v, pct);
            v.push_str("%");
            self.ui.nodes[idx].value = v;
        }
    }

    pub fn image(
        &mut self,
        id: &str,
        img: &Image<'_>,
        w: i32,
        h: i32,
        bilinear: bool,
        alpha: u8,
    ) {
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let r = self.alloc_rect_px(w_px, h_px);
        if r.w > 0 && r.h > 0 && img.is_valid() {
            self.with_canvas(|c| {
                if r.w == img.w && r.h == img.h {
                    draw::image(c, r.x, r.y, img, alpha);
                } else {
                    draw::image_scaled(c, r, img, bilinear, alpha);
                }
            });
        }
        let _ = self.add_node(id, "", WidgetKind::Custom, r, false);
    }

    pub fn csd_titlebar(&mut self, title: &str, maximized: bool) -> CsdAction {
        let sc = self.scale();
        let bar = self.alloc_rect_px(0, self.sc_px(28));
        let bw = self.sc_px(28);
        let bh = bar.h - sc;
        let ty = bar.y + (bh - FONT_H * sc) / 2;
        let rc = Rect::new(bar.x + bar.w - bw, bar.y, bw, bh);
        let rx = Rect::new(rc.x - bw, bar.y, bw, bh);
        let rm = Rect::new(rx.x - bw, bar.y, bw, bh);
        let rd = Rect::new(bar.x, bar.y, rm.x - bar.x, bh);

        let hc = self.hit_visible(rc);
        let hx = self.hit_visible(rx);
        let hm = self.hit_visible(rm);
        let hd = self.hit_visible(rd);
        let ml = if maximized { "=" } else { "+" };
        let t = self.ui.theme;
        let pad10 = self.sc_px(10);
        let pad16 = self.sc_px(16);

        self.with_canvas(|c| {
            draw::rect(c, bar, t.bar_bg);
            draw::hline(c, bar.x, bar.y + bar.h - sc, bar.w, t.hairline, sc);
            draw::text_clipped(c, bar.x + pad10, ty, rd.w - pad16, title, t.text_pri);

            draw::rect(c, rm, if hm { t.hover_bg } else { t.bar_bg });
            draw::text(c, rm.x + (bw - FONT_W * sc) / 2, ty, "-", t.text_pri);
            draw::rect(c, rx, if hx { t.hover_bg } else { t.bar_bg });
            draw::text(c, rx.x + (bw - FONT_W * sc) / 2, ty, ml, t.text_pri);
            draw::rect(c, rc, if hc { t.red_bg } else { t.bar_bg });
            draw::text(
                c,
                rc.x + (bw - FONT_W * sc) / 2,
                ty,
                "x",
                if hc { t.red } else { t.text_pri },
            );
        });

        if hc || hx || hm {
            self.ui.cursor = Cursor::Pointer;
        }
        let _ = self.add_node("_csd_min", "-", WidgetKind::Button, rm, true);
        let _ = self.add_node("_csd_max", ml, WidgetKind::Button, rx, true);
        let _ = self.add_node("_csd_close", "x", WidgetKind::Button, rc, true);

        if !self.ui.mouse_pressed {
            return CsdAction::None;
        }
        if hc {
            CsdAction::Close
        } else if hx {
            CsdAction::Maximize
        } else if hm {
            CsdAction::Minimize
        } else if hd {
            CsdAction::Move
        } else {
            CsdAction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BTN_LEFT, Canvas, KEY_RETURN};
    use crate::ui::Ui;

    #[test]
    fn widgets_interaction_and_stepper_repeat() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 480 * 800];
        let mut tog = false;
        let mut chk = false;
        let mut rad = 0usize;
        let mut tab = 0usize;
        let mut sel = 0usize;
        let mut sf = 0.5f32;
        let mut si = 5i32;
        let mut step_v = 10i32;
        let mut acc_open = false;

        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 0, |f| {
            f.col("root", 0, 0, 8, 6, |f| {
                f.label("lbl", "Hello", 0);
                f.label_centered("lblc", "Center", 0);
                let _ = f.badge("bdg", "NEW", 0, 0, 0, true);
                let _ = f.button("btn", "Save", BtnStyle::Primary);
                let _ = f.toggle("tog", "Dark", &mut tog);
                let _ = f.checkbox("chk", "Agree", &mut chk);
                let _ = f.radio("rad1", "Opt 1", &mut rad, 1);
                let _ = f.tabs("tabs", &["One", "Two", "Three"], &mut tab);
                let _ = f.select("sel", "Mode", &["Fast", "Safe"], &mut sel);
                let _ = f.kv_row("kv", "CPU", "42%", 0, true);
                let _ = f.slider_f("sf", "Gain", &mut sf, 0.0, 1.0, 160);
                let _ = f.slider_i("si", "Count", &mut si, 0, 10, 160);
                f.progress("prog", 0.5, 6, 0, Some("Loading"));
                let _ = f.stepper_i("stp", "Qty", &mut step_v, 0, 100, 5);
                let _ = f.chip("chp", "Tag", true, true);
                acc_open = f.accordion("acc", "Details", acc_open, |f| {
                    f.label("acc_inner", "Inside", 0);
                });
            });
        });

        assert_eq!(ui.find_node("prog").unwrap().value.as_str(), "50%");
        assert_eq!(ui.find_node("stp").unwrap().value.as_str(), "10");
        assert_eq!(ui.find_node("acc").unwrap().value.as_str(), "closed");

        let stp_rect = ui.find_node("stp").unwrap().rect;
        let inc_x = stp_rect.x + stp_rect.w - 4;
        let inc_y = stp_rect.y + stp_rect.h / 2;

        ui.mouse_button_time(inc_x, inc_y, BTN_LEFT, true, 100);
        let mut changed = false;
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 100, |f| {
            f.col("root", 0, 0, 8, 6, |f| {
                f.label("lbl", "Hello", 0);
                f.label_centered("lblc", "Center", 0);
                let _ = f.badge("bdg", "NEW", 0, 0, 0, true);
                let _ = f.button("btn", "Save", BtnStyle::Primary);
                let _ = f.toggle("tog", "Dark", &mut tog);
                let _ = f.checkbox("chk", "Agree", &mut chk);
                let _ = f.radio("rad1", "Opt 1", &mut rad, 1);
                let _ = f.tabs("tabs", &["One", "Two", "Three"], &mut tab);
                let _ = f.select("sel", "Mode", &["Fast", "Safe"], &mut sel);
                let _ = f.kv_row("kv", "CPU", "42%", 0, true);
                let _ = f.slider_f("sf", "Gain", &mut sf, 0.0, 1.0, 160);
                let _ = f.slider_i("si", "Count", &mut si, 0, 10, 160);
                f.progress("prog", 0.5, 6, 0, Some("Loading"));
                changed = f.stepper_i("stp", "Qty", &mut step_v, 0, 100, 5);
            });
        });
        assert!(changed);
        assert_eq!(step_v, 15);
        assert_eq!(ui.next_timer_ms(), 400);

        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 500, |f| {
            f.col("root", 0, 0, 8, 6, |f| {
                f.label("lbl", "Hello", 0);
                f.label_centered("lblc", "Center", 0);
                let _ = f.badge("bdg", "NEW", 0, 0, 0, true);
                let _ = f.button("btn", "Save", BtnStyle::Primary);
                let _ = f.toggle("tog", "Dark", &mut tog);
                let _ = f.checkbox("chk", "Agree", &mut chk);
                let _ = f.radio("rad1", "Opt 1", &mut rad, 1);
                let _ = f.tabs("tabs", &["One", "Two", "Three"], &mut tab);
                let _ = f.select("sel", "Mode", &["Fast", "Safe"], &mut sel);
                let _ = f.kv_row("kv", "CPU", "42%", 0, true);
                let _ = f.slider_f("sf", "Gain", &mut sf, 0.0, 1.0, 160);
                let _ = f.slider_i("si", "Count", &mut si, 0, 10, 160);
                f.progress("prog", 0.5, 6, 0, Some("Loading"));
                changed = f.stepper_i("stp", "Qty", &mut step_v, 0, 100, 5);
            });
        });
        assert!(changed);
        assert_eq!(step_v, 20);
        assert_eq!(ui.next_timer_ms(), 80);

        ui.mouse_button_time(inc_x, inc_y, BTN_LEFT, false, 520);
        ui.set_focus("acc");
        ui.key(KEY_RETURN, 0, "");
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 520, |f| {
            acc_open = f.accordion("acc", "Details", acc_open, |f| {
                f.label("acc_inner", "Inside", 0);
            });
        });
        assert!(acc_open);
        assert!(ui.find_node("acc_inner").is_some());

        ui.set_focus("tog");
        ui.key(KEY_SPACE, 0, "");
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 530, |f| {
            assert!(f.toggle("tog", "Dark", &mut tog));
        });
        assert!(tog);

        ui.set_focus("tabs_0");
        ui.key(KEY_RIGHT, 0, "");
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 540, |f| {
            assert!(f.tabs("tabs", &["One", "Two", "Three"], &mut tab));
        });
        assert_eq!(tab, 1);
        assert_eq!(ui.focused_id(), "tabs_1");

        ui.set_focus("chp");
        ui.key(KEY_DELETE, 0, "");
        let mut chp_out = ChipOutcome::default();
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 550, |f| {
            chp_out = f.chip("chp", "Tag", true, true);
        });
        assert!(!chp_out.clicked);
        assert!(chp_out.removed);

        ui.set_focus("si");
        ui.key(KEY_RIGHT, 0, "");
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 1), 560, |f| {
            assert!(f.slider_i("si", "Count", &mut si, 0, 10, 160));
        });
        assert_eq!(si, 6);
        assert_eq!(ui.find_node("si").unwrap().value.as_str(), "6");

        let img_px = [0xFFAA_BBCCu32; 16];
        let img = Image::new(&img_px, 4, 4, 4, crate::types::ImgFmt::Xrgb8888);
        ui.frame(Canvas::new(&mut fb, 480, 800, 480, 2), 570, |f| {
            f.image("img", &img, 20, 10, true, 255);
        });
        assert_eq!(ui.find_node("img").unwrap().rect, Rect::new(0, 0, 40, 20));
        assert_eq!(fb[0], 0xFFAA_BBCC);
    }

    #[test]
    fn csd_and_slider_nonfinite_safety() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 200];
        let mut bad_f = f32::NAN;
        let mut action = CsdAction::None;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 0, |f| {
            action = f.csd_titlebar("App", false);
            assert!(!f.slider_f("bad", "Bad", &mut bad_f, f32::NAN, 1.0, 100));
            assert!(!f.slider_f("ok", "Ok", &mut bad_f, 0.0, 10.0, 100));
        });
        assert_eq!(action, CsdAction::None);
        assert_eq!(bad_f, 0.0);

        let close_r = ui.find_node("_csd_close").unwrap().rect;
        ui.mouse_button_time(close_r.x + 2, close_r.y + 2, BTN_LEFT, true, 10);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 10, |f| {
            action = f.csd_titlebar("App", false);
        });
        assert_eq!(action, CsdAction::Close);
    }

    #[test]
    fn slider_extreme_drag_and_large_span_key_step() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 200];
        let mut val_f = 0.5f32;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 0, |f| {
            f.col("root", 0, 0, 16, 8, |f| {
                let _ = f.slider_f("sf", "Gain", &mut val_f, 0.0, 1.0, 160);
            });
        });
        ui.active_id.set("sf");
        ui.mouse_down = true;
        ui.mouse_x = i32::MIN;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 10, |f| {
            f.col("root", 0, 0, 16, 8, |f| {
                let _ = f.slider_f("sf", "Gain", &mut val_f, 0.0, 1.0, 160);
            });
        });
        assert_eq!(val_f, 0.0);

        ui.mouse_down = false;
        ui.active_id.clear();
        let mut big = 0i32;
        ui.set_focus("big_s");
        ui.key(KEY_RIGHT, 0, "");
        let mut changed = false;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 20, |f| {
            changed = f.slider_i("big_s", "Big", &mut big, 0, 2_000_000, 160);
        });
        assert!(changed);
        assert_eq!(big, 1);
    }

    #[test]
    fn stepper_inline_typing_commit_clamp_and_escape() {
        let mut ui = Ui::new();
        let mut fb = vec![0u32; 400 * 200];
        let mut qty = 10i32;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 0, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        let r = ui.find_node("qty").unwrap().rect;
        let mid_x = r.x + r.w / 2;
        let mid_y = r.y + r.h / 2;
        ui.mouse_move(mid_x, mid_y);
        ui.mouse_button_time(mid_x, mid_y, BTN_LEFT, true, 10);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 10, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        assert_eq!(ui.cursor, Cursor::Text);
        ui.mouse_button_time(mid_x, mid_y, BTN_LEFT, false, 20);
        ui.key(b'4' as u32, 0, "4");
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 30, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.key(b'2' as u32, 0, "2");
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 40, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.key(KEY_RETURN, 0, "");
        let mut changed = false;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 50, |f| {
            changed = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        assert!(changed);
        assert_eq!(qty, 42);

        ui.mouse_button_time(mid_x, mid_y, BTN_LEFT, true, 60);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 60, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.mouse_button_time(mid_x, mid_y, BTN_LEFT, false, 70);
        for d in ["9", "9", "9", "9"] {
            ui.key(d.as_bytes()[0] as u32, 0, d);
            ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 80, |f| {
                let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
            });
        }
        ui.mouse_button_time(390, 190, BTN_LEFT, true, 90);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 90, |f| {
            changed = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        assert!(changed);
        assert_eq!(qty, 999);

        ui.mouse_button_time(mid_x, mid_y, BTN_LEFT, true, 100);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 100, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.mouse_button_time(mid_x, mid_y, BTN_LEFT, false, 110);
        ui.key(b'7' as u32, 0, "7");
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 120, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.key(KEY_ESCAPE, 0, "");
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 130, |f| {
            changed = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        assert!(!changed);
        assert_eq!(qty, 999);

        qty = 147;
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 140, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        let drag_x0 = mid_x - 10;
        let drag_x1 = mid_x + 4;
        ui.mouse_move(drag_x0, mid_y);
        ui.mouse_button_time(drag_x0, mid_y, BTN_LEFT, true, 150);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 150, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.mouse_move(drag_x1, mid_y);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 160, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.mouse_button_time(drag_x1, mid_y, BTN_LEFT, false, 170);
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 170, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        assert_ne!(ui.core_rt.stepper_edit_cur, ui.core_rt.stepper_edit_sel);
        ui.key(b'8' as u32, 0, "8");
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 180, |f| {
            let _ = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        ui.key(KEY_RETURN, 0, "");
        ui.frame(Canvas::new(&mut fb, 400, 200, 400, 1), 190, |f| {
            changed = f.stepper_i("qty", "Qty", &mut qty, 1, 999, 1);
        });
        assert!(changed);
        assert_eq!(qty, 87);
    }
}
