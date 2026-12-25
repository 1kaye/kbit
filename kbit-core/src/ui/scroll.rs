use crate::draw;
use crate::types::{
    BTN_LEFT, Cursor, FONT_H, IdStr, KEY_DOWN, KEY_END, KEY_HOME, KEY_PAGE_DOWN, KEY_PAGE_UP,
    KEY_SPACE, KEY_UP, LayoutDir, ListItem, Node, Rect, ScrollAreaState, ScrollState,
    TABLE_MAX_COLS, TableCol, TableNavOutcome, TableRow, TableSort, TableState, UI_MAX_STACK,
    WidgetKind, is_enter_key,
};
use crate::ui::core::push_u64;
use crate::ui::{SbLayout, UiFrame};

#[inline(always)]
fn clamp_i64(v: i64, lo: i64, hi: i64) -> i64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline(always)]
fn i64_to_int_pos(v: i64) -> i32 {
    if v < 0 {
        0
    } else if v > i32::MAX as i64 {
        i32::MAX
    } else {
        v as i32
    }
}

#[inline]
pub(crate) fn make_suffixed_id(nid: &str, suf: &str) -> IdStr {
    let mut out = IdStr::new();
    let max_prefix = out.capacity().saturating_sub(suf.len());
    let mut n = nid.len().min(max_prefix);
    while n > 0 && !nid.is_char_boundary(n) {
        n -= 1;
    }
    out.push_str(&nid[..n]);
    out.push_str(suf);
    out
}

#[inline]
fn make_col_resize_id(nid: &str, col_idx: usize) -> IdStr {
    let mut suf_buf = [0u8; 4];
    suf_buf[0] = b'#';
    suf_buf[1] = b'c';
    let suf_len = if col_idx < 10 {
        suf_buf[2] = b'0' + (col_idx as u8);
        3
    } else {
        suf_buf[2] = b'0' + ((col_idx / 10) as u8);
        suf_buf[3] = b'0' + ((col_idx % 10) as u8);
        4
    };
    let suf = core::str::from_utf8(&suf_buf[..suf_len]).unwrap_or("#c0");
    make_suffixed_id(nid, suf)
}

#[inline(always)]
fn node_id_at(nodes: &[Node], idx: i32) -> IdStr {
    if idx >= 0 && (idx as usize) < nodes.len() {
        nodes[idx as usize].id
    } else {
        IdStr::new()
    }
}

#[inline]
fn scroll_sel_into_view(sel: usize, ih: i32, vh: i32, max_s: i64, sp: &mut i64) {
    let top = (sel.min(i64::MAX as usize) as i64).saturating_mul(ih as i64);
    let bot = top.saturating_add(ih as i64);
    if top < *sp {
        *sp = top;
    }
    if bot > *sp + (vh as i64) {
        *sp = bot - (vh as i64);
    }
    *sp = clamp_i64(*sp, 0, max_s);
}

pub(crate) fn sb_rects(outer: Rect, scale: i32, need_v: bool, need_h: bool) -> SbLayout {
    let mut r = SbLayout::default();
    let sc = if scale > 0 { scale } else { 1 };
    let t = clamp_i64(8i64 * (sc as i64), 1, (i32::MAX / 2) as i64) as i32;
    r.sb_thick = t;
    r.show_v = need_v && outer.w > 0 && outer.h > 0;
    r.show_h = need_h && outer.w > 0 && outer.h > 0;
    let vt = if r.show_v { t } else { 0 };
    let ht = if r.show_h { t } else { 0 };
    let vw = if outer.w > vt { outer.w - vt } else { 0 };
    let vh = if outer.h > ht { outer.h - ht } else { 0 };
    r.view = Rect::new(outer.x, outer.y, vw, vh);
    if r.show_v {
        let vx = if outer.w > t {
            clamp_i64(
                (outer.x as i64) + (outer.w as i64) - (t as i64),
                i32::MIN as i64,
                i32::MAX as i64,
            ) as i32
        } else {
            outer.x
        };
        r.vtrack = Rect::new(
            vx,
            outer.y,
            if outer.w > t { t } else { outer.w },
            if r.show_h { vh } else { outer.h },
        );
    }
    if r.show_h {
        let hy = if outer.h > t {
            clamp_i64(
                (outer.y as i64) + (outer.h as i64) - (t as i64),
                i32::MIN as i64,
                i32::MAX as i64,
            ) as i32
        } else {
            outer.y
        };
        r.htrack = Rect::new(
            outer.x,
            hy,
            if r.show_v { vw } else { outer.w },
            if outer.h > t { t } else { outer.h },
        );
    }
    r
}

fn sb_visual_track(t: Rect, horiz: bool, sc: i32) -> Rect {
    let dt = 3i32.saturating_mul(sc);
    let ins = 2i32.saturating_mul(sc);
    if horiz {
        let h = if t.h > dt { dt } else { t.h };
        let w = if t.w > ins.saturating_mul(2) {
            t.w - ins * 2
        } else {
            t.w
        };
        Rect::new(
            if t.w > ins.saturating_mul(2) { t.x + ins } else { t.x },
            if t.h > dt.saturating_add(sc) {
                t.y + t.h - dt - sc
            } else {
                t.y
            },
            w.max(0),
            h.max(0),
        )
    } else {
        let w = if t.w > dt { dt } else { t.w };
        let h = if t.h > ins.saturating_mul(2) {
            t.h - ins * 2
        } else {
            t.h
        };
        Rect::new(
            if t.w > dt.saturating_add(sc) {
                t.x + t.w - dt - sc
            } else {
                t.x
            },
            if t.h > ins.saturating_mul(2) { t.y + ins } else { t.y },
            w.max(0),
            h.max(0),
        )
    }
}

#[inline]
fn sb_scale_i64(tot: &mut i64, vw: &mut i64, scr: &mut i64) {
    while *tot > i32::MAX as i64 {
        *tot >>= 1;
        *vw = if *vw > 1 { *vw >> 1 } else { 1 };
        *scr >>= 1;
    }
}

fn sb_thumb_geom(dtrk: Rect, horiz: bool, mut tot: i64, mut vw: i64, mut scr: i64, sc: i32) -> (i32, i32) {
    let span = if horiz { dtrk.w } else { dtrk.h };
    let base = if horiz { dtrk.x } else { dtrk.y };
    if span <= 0 {
        return (base, 0);
    }
    let min_thm = clamp_i64(16i64 * (sc as i64), 1, span as i64) as i32;
    if vw <= 0 {
        vw = 1;
    }
    if scr < 0 {
        scr = 0;
    }
    sb_scale_i64(&mut tot, &mut vw, &mut scr);
    let raw_thm = if tot > 0 {
        clamp_i64(((span as i64) * vw) / tot, 0, span as i64) as i32
    } else {
        span
    };
    let thm = raw_thm.clamp(min_thm, span);
    let max_scr = if tot > vw { tot - vw } else { 0 };
    if scr > max_scr {
        scr = max_scr;
    }
    let avail = span - thm;
    let off = if max_scr > 0 && avail > 0 {
        ((avail as i64) * scr) / max_scr
    } else {
        0
    };
    let pos = clamp_i64((base as i64) + off, (i32::MIN / 2) as i64, (i32::MAX / 2) as i64) as i32;
    (pos, thm)
}

#[inline]
fn clamp_f_px(v: f64, lo: i32) -> i32 {
    if !v.is_finite() || v < lo as f64 {
        lo
    } else if v > (i32::MAX / 4) as f64 {
        i32::MAX / 4
    } else {
        v as i32
    }
}

fn table_total_col_w(st: &TableState) -> i32 {
    let mut tot = 0i64;
    let n = st.ncols.min(TABLE_MAX_COLS);
    for &w in st.col_w.iter().take(n) {
        if w > 0 {
            tot += w as i64;
        }
    }
    if tot > (i32::MAX / 2) as i64 {
        i32::MAX / 2
    } else {
        tot as i32
    }
}

fn table_compute_cols(st: &mut TableState, cols: &[TableCol<'_>], avail_w: i32, sc: i32) {
    let n = st.ncols.min(cols.len()).min(TABLE_MAX_COLS);
    let mut used = 0i64;
    let mut flex = 0i32;
    let mut min_px = [0i32; TABLE_MAX_COLS];
    let def_min = if sc > i32::MAX / 48 {
        i32::MAX / 2
    } else {
        24 * sc
    };
    for i in 0..n {
        let c = &cols[i];
        let mp = if c.min_width.is_finite() && c.min_width > 0.0 {
            clamp_f_px((c.min_width as f64) * (sc as f64) + 0.5, 1)
        } else {
            def_min
        };
        min_px[i] = mp;
        if c.width.is_finite() && c.width > 1.0 {
            st.col_w[i] = clamp_f_px((c.width as f64) * (sc as f64) + 0.5, mp);
            used += st.col_w[i] as i64;
        } else if c.width.is_finite() && c.width > 0.0 && c.width <= 1.0 {
            let aw = if avail_w > 0 { avail_w } else { 0 };
            st.col_w[i] = clamp_f_px((c.width as f64) * (aw as f64) + 0.5, mp);
            used += st.col_w[i] as i64;
        } else {
            st.col_w[i] = 0;
            flex += 1;
        }
    }
    if flex > 0 {
        let rem = if (avail_w as i64) > used {
            (avail_w as i64) - used
        } else {
            0
        };
        let each = rem / (flex as i64);
        let mut extra = rem - each * (flex as i64);
        for i in 0..n {
            if !cols[i].width.is_finite() || cols[i].width <= 0.0 {
                let bonus = if extra > 0 {
                    extra -= 1;
                    1
                } else {
                    0
                };
                let cw = each + bonus;
                st.col_w[i] = clamp_i64(cw, min_px[i] as i64, (i32::MAX / 4) as i64) as i32;
            }
        }
    }
    let mut cx = st.rect.x as i64;
    for i in 0..n {
        st.col_x[i] = clamp_i64(cx, (i32::MIN / 2) as i64, (i32::MAX / 2) as i64) as i32;
        cx += st.col_w[i] as i64;
    }
}

#[derive(Clone, Copy, Default)]
struct TableMetrics {
    body_y: i32,
    body_h: i32,
    avail_w: i32,
    total_col_w: i32,
    has_vsb: bool,
    has_hsb: bool,
    sb: SbLayout,
}

fn table_layout_metrics(
    st: &mut TableState,
    sc: i32,
    cols: Option<&[TableCol<'_>]>,
) -> TableMetrics {
    let sbs = if sc > i32::MAX / 16 {
        i32::MAX / 2
    } else {
        8 * sc
    };
    let body_y = st.rect.y.saturating_add(st.header_h);
    let rbh = if st.rect.h > st.header_h {
        st.rect.h - st.header_h
    } else {
        0
    };
    let mut has_vsb = st.content_h > rbh && rbh > 0;
    let mut avail_w = if st.rect.w > (if has_vsb { sbs } else { 0 }) {
        st.rect.w - (if has_vsb { sbs } else { 0 })
    } else {
        0
    };
    if let Some(c) = cols {
        table_compute_cols(st, c, avail_w, sc);
    }
    let mut total_col_w = table_total_col_w(st);
    let has_hsb = total_col_w > avail_w && avail_w > 0;
    let body_h = if has_hsb {
        if rbh > sbs { rbh - sbs } else { 0 }
    } else {
        rbh
    };
    if has_hsb && !has_vsb && st.content_h > body_h && body_h > 0 {
        has_vsb = true;
        avail_w = if st.rect.w > sbs { st.rect.w - sbs } else { 0 };
        if let Some(c) = cols {
            table_compute_cols(st, c, avail_w, sc);
            total_col_w = table_total_col_w(st);
        }
    }
    let sb = sb_rects(Rect::new(st.rect.x, body_y, st.rect.w, rbh), sc, has_vsb, has_hsb);
    TableMetrics {
        body_y,
        body_h,
        avail_w,
        total_col_w,
        has_vsb,
        has_hsb,
        sb,
    }
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    #[inline]
    fn sb_is_dragging(&self, nid: &str, suf: &str) -> bool {
        if self.ui.scroll_drag_id.is_empty() {
            return false;
        }
        let sb_id = make_suffixed_id(nid, suf);
        self.ui.scroll_drag_id == sb_id
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scrollbar_interact(
        &mut self,
        sb_id: &str,
        track: Rect,
        horiz: bool,
        total_px: i64,
        view_px: i64,
        scroll_io: &mut i64,
        layer: i32,
    ) -> bool {
        let is_drag = !sb_id.is_empty()
            && !self.ui.scroll_drag_id.is_empty()
            && self.ui.scroll_drag_id.eq_str(sb_id);
        if total_px <= view_px || view_px <= 0 || track.w <= 0 || track.h <= 0 {
            if is_drag {
                self.ui.scroll_drag_id.clear();
            }
            *scroll_io = 0;
            return false;
        }

        let sc = self.scale();
        let max_scroll = total_px - view_px;
        *scroll_io = clamp_i64(*scroll_io, 0, max_scroll);
        let dtrk = sb_visual_track(track, horiz, sc);
        let (tpos, tlen) = sb_thumb_geom(dtrk, horiz, total_px, view_px, *scroll_io, sc);
        let mc = if horiz { self.ui.mouse_x } else { self.ui.mouse_y };
        let tbase = if horiz { dtrk.x } else { dtrk.y };
        let tspan = if horiz { dtrk.w } else { dtrk.h };
        let mut changed = false;

        if is_drag {
            if self.ui.left_drag_held() {
                let avail = tspan - tlen;
                if avail > 0 {
                    let rel = clamp_i64(
                        (mc as i64) - (self.ui.scroll_drag_offset as i64) - (tbase as i64),
                        0,
                        avail as i64,
                    );
                    let avail64 = avail as i64;
                    let ns = if max_scroll > (i64::MAX - avail64) / avail64 {
                        (((rel as f64) / (avail64 as f64)) * (max_scroll as f64) + 0.5) as i64
                    } else {
                        (rel * max_scroll + avail64 / 2) / avail64
                    };
                    let ns = clamp_i64(ns, 0, max_scroll);
                    if ns != *scroll_io {
                        *scroll_io = ns;
                        changed = true;
                    }
                }
                self.ui.cursor = Cursor::Grabbing;
                self.ui.wants_redraw = true;
            } else {
                self.ui.scroll_drag_id.clear();
            }
        } else if self.hit_visible_layer(track, layer) && self.ui.mouse_pressed {
            if mc >= tpos && mc < tpos.saturating_add(tlen) {
                if !sb_id.is_empty() {
                    self.ui.scroll_drag_id.set(sb_id);
                }
                self.ui.scroll_drag_offset = mc.saturating_sub(tpos);
                self.ui.scroll_drag_start_off = i64_to_int_pos(*scroll_io);
                self.ui.cursor = Cursor::Grabbing;
            } else {
                let mut pg = if view_px > (sc as i64) * 16 {
                    (view_px / 8) * 7 + ((view_px % 8) * 7) / 8
                } else {
                    view_px
                };
                if pg < 1 {
                    pg = 1;
                }
                let ns = if mc < tpos {
                    if *scroll_io > pg { *scroll_io - pg } else { 0 }
                } else if *scroll_io < max_scroll - pg {
                    *scroll_io + pg
                } else {
                    max_scroll
                };
                if ns != *scroll_io {
                    *scroll_io = ns;
                    changed = true;
                }
            }
            self.ui.wants_redraw = true;
        }
        changed
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scrollbar_draw(
        &mut self,
        sb_id: &str,
        track: Rect,
        horiz: bool,
        total_px: i64,
        view_px: i64,
        scroll_px: i64,
        layer: i32,
    ) {
        if total_px <= view_px || view_px <= 0 || track.w <= 0 || track.h <= 0 {
            return;
        }
        let sc = self.scale();
        let dtrk = sb_visual_track(track, horiz, sc);
        let drag = !sb_id.is_empty()
            && !self.ui.scroll_drag_id.is_empty()
            && self.ui.scroll_drag_id.eq_str(sb_id);
        let hov = self.hit_visible_layer(track, layer);
        let col = if drag {
            self.ui.theme.text_sec
        } else if hov {
            self.ui.theme.text_dim
        } else {
            self.ui.theme.scroll_thm
        };
        let trk_col = self.ui.theme.scroll_trk;

        let mut tot = total_px;
        let mut vw = view_px;
        let mut scr = scroll_px.max(0);
        sb_scale_i64(&mut tot, &mut vw, &mut scr);
        if scr > tot - vw {
            scr = tot - vw;
        }
        self.with_canvas(|c| {
            if horiz {
                draw::scrollbar_h(c, dtrk, tot as i32, vw as i32, scr as i32, trk_col, col);
            } else {
                draw::scrollbar(c, dtrk, tot as i32, vw as i32, scr as i32, trk_col, col);
            }
        });
    }

    pub(crate) fn apply_wheel(
        &mut self,
        area: Rect,
        horiz: bool,
        step_px: f64,
        max_scroll: i64,
        scroll_io: &mut i64,
        layer: i32,
    ) -> bool {
        if max_scroll <= 0 {
            return false;
        }
        let mut delta = if horiz {
            self.ui.scroll_delta_x
        } else {
            self.ui.scroll_delta
        };
        if delta == 0.0 || !delta.is_finite() || !step_px.is_finite() || step_px <= 0.0 {
            return false;
        }
        if !self.hit_visible_layer(area, layer) {
            return false;
        }

        delta = delta.clamp(-1e6, 1e6);
        let mut prod = delta * step_px;
        if !prod.is_finite() {
            return false;
        }
        prod = prod.clamp(-1e12, 1e12);
        let mut step = prod as i64;
        if step == 0 {
            step = if delta > 0.0 { 1 } else { -1 };
        }

        let sp = clamp_i64(*scroll_io, 0, max_scroll);
        let ns = if step > 0 {
            if sp > max_scroll - step {
                max_scroll
            } else {
                sp + step
            }
        } else if sp < -step {
            0
        } else {
            sp + step
        };
        *scroll_io = ns;
        self.ui.wants_redraw = true;
        if ns != sp {
            if horiz {
                self.ui.scroll_delta_x = 0.0;
            } else {
                self.ui.scroll_delta = 0.0;
            }
            true
        } else {
            false
        }
    }

    pub(crate) fn list_nav(
        &mut self,
        count: usize,
        page: usize,
        sel_io: &mut usize,
        out_activated: Option<&mut bool>,
    ) -> bool {
        if let Some(out) = out_activated {
            *out = false;
            if count == 0 || !self.ui.has_key || self.ui.key_consumed {
                return false;
            }
            return self.list_nav_impl(count, page, sel_io, Some(out));
        }
        if count == 0 || !self.ui.has_key || self.ui.key_consumed {
            return false;
        }
        self.list_nav_impl(count, page, sel_io, None)
    }

    fn list_nav_impl(
        &mut self,
        count: usize,
        page: usize,
        sel_io: &mut usize,
        out_activated: Option<&mut bool>,
    ) -> bool {
        let page = page.max(1);
        let max_idx = count - 1;
        let mut sel = (*sel_io).min(max_idx);
        let mut moved = false;
        let mut act = false;
        let sym = self.ui.key_sym;
        if sym == KEY_DOWN {
            sel = sel.saturating_add(1).min(max_idx);
            moved = true;
        } else if sym == KEY_UP {
            sel = sel.saturating_sub(1);
            moved = true;
        } else if sym == KEY_HOME {
            sel = 0;
            moved = true;
        } else if sym == KEY_END {
            sel = max_idx;
            moved = true;
        } else if sym == KEY_PAGE_DOWN {
            sel = sel.saturating_add(page).min(max_idx);
            moved = true;
        } else if sym == KEY_PAGE_UP {
            sel = sel.saturating_sub(page);
            moved = true;
        } else if out_activated.is_some() && (is_enter_key(sym) || sym == KEY_SPACE) {
            act = *sel_io < count;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
        }

        if !moved && !act {
            return false;
        }
        if moved {
            *sel_io = sel;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
        }
        if let Some(out) = out_activated
            && act
        {
            *out = true;
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn sb_drive(
        &mut self,
        nid: &str,
        suf: &str,
        trk: Rect,
        horiz: bool,
        active: bool,
        total: i64,
        view: i64,
        scroll_io: &mut i64,
        layer: i32,
    ) -> (bool, bool) {
        if !active && self.ui.scroll_drag_id.is_empty() {
            return (false, false);
        }
        let sb_id = make_suffixed_id(nid, suf);
        let _ = self.scrollbar_interact(
            sb_id.as_str(),
            trk,
            horiz,
            if active { total } else { 0 },
            view,
            scroll_io,
            layer,
        );
        let drag = !self.ui.scroll_drag_id.is_empty() && self.ui.scroll_drag_id == sb_id;
        let hov = active && self.hit_visible_layer(trk, layer);
        (hov, drag)
    }

    #[allow(clippy::too_many_arguments)]
    fn sb_draw_pair(
        &mut self,
        nid: &str,
        vsuf: &str,
        hsuf: &str,
        outer: Rect,
        sbl: &SbLayout,
        dv: bool,
        tv: i64,
        vv: i64,
        sv: i64,
        dh: bool,
        th: i64,
        vh: i64,
        sh: i64,
        layer: i32,
    ) {
        if dv && sbl.show_v {
            let sb_id = make_suffixed_id(nid, vsuf);
            self.scrollbar_draw(sb_id.as_str(), sbl.vtrack, false, tv, vv, sv, layer);
        }
        if dh && sbl.show_h {
            let sb_id = make_suffixed_id(nid, hsuf);
            self.scrollbar_draw(sb_id.as_str(), sbl.htrack, true, th, vh, sh, layer);
        }
        if sbl.show_v && sbl.show_h {
            let corner = Rect::new(
                outer.x + outer.w - sbl.sb_thick,
                outer.y + outer.h - sbl.sb_thick,
                sbl.sb_thick,
                sbl.sb_thick,
            );
            let trk_col = self.ui.theme.scroll_trk;
            self.with_canvas(|c| draw::rect(c, corner, trk_col));
        }
    }

    fn scroll_list_begin_internal(
        &mut self,
        id: &str,
        st: &mut ScrollState,
        item_count: usize,
        item_h: i32,
        h: i32,
    ) {
        let layer = self.layer();
        let ih = self.sc_px(if item_h > 0 { item_h } else { 28 });
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let r = self.alloc_rect_px(0, h_px);
        let count_i64 = item_count.min(i64::MAX as usize) as i64;
        st.item_count = item_count;
        st.item_h = ih;
        st.view_h = r.h;
        st.list_rect = r;

        let tot = if count_i64 > 0 && ih > 0 {
            count_i64.saturating_mul(ih as i64)
        } else {
            0
        };
        let sp_cap = if tot > r.h as i64 {
            clamp_i64(tot - (r.h as i64), 0, i32::MAX as i64)
        } else {
            0
        };
        let has_sb = tot > r.h as i64 && r.h > 0;

        let idx = self.add_node(id, "", WidgetKind::ScrollList, r, true);
        st.list_node_idx = idx.map_or(-1, |i| i as i32);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);

        let sbl = sb_rects(r, self.scale(), has_sb, false);
        let mut sp64 = clamp_i64(st.scroll_px as i64, 0, sp_cap);
        let (sb_hov, sb_drag) = self.sb_drive(
            nid.as_str(),
            "#sb",
            sbl.vtrack,
            false,
            has_sb,
            tot,
            r.h as i64,
            &mut sp64,
            layer,
        );
        if !sb_drag && has_sb {
            let _ = self.apply_wheel(r, false, (ih as f64) * 1.5, sp_cap, &mut sp64, layer);
        }

        let hov = self.hit_visible_layer(r, layer);
        let mut focused = self.ui.is_focused(nid.as_str());
        if (hov || sb_drag) && self.ui.mouse_pressed && !nid.is_empty() {
            self.ui.set_focus_id(nid.as_str());
            focused = true;
        }
        let page = if ih > 0 && r.h > 0 {
            (r.h / ih).max(1) as usize
        } else {
            1
        };
        if focused
            && st.item_count > 0
            && self.list_nav(st.item_count, page, &mut st.selected_idx, None)
        {
            scroll_sel_into_view(st.selected_idx, ih, r.h, sp_cap, &mut sp64);
        }

        st.scroll_px = i64_to_int_pos(clamp_i64(sp64, 0, sp_cap));
        if st.item_count == 0 {
            st.selected_idx = 0;
        } else if st.selected_idx >= st.item_count {
            st.selected_idx = st.item_count - 1;
        }
        let vf = if ih > 0 {
            clamp_i64((st.scroll_px as i64) / (ih as i64), 0, count_i64)
        } else {
            0
        };
        let vl = if ih > 0 {
            clamp_i64(
                ((st.scroll_px as i64) + (r.h as i64) + (ih as i64) - 1) / (ih as i64),
                vf,
                count_i64,
            )
        } else {
            0
        };
        st.visible_first = vf as usize;
        st.visible_last = vl as usize;
        if let Some(i) = idx {
            self.ui.nodes[i].hovered = hov || sb_hov;
            self.ui.nodes[i].focused = focused;
        }
        st.prev_clip = self.clip(r);
    }

    pub fn scroll_section(&mut self, title: &str) {
        let sc = self.scale();
        let px = self.sc_px(8);
        let r = self.alloc_rect_px(0, FONT_H * sc + self.sc_px(8));
        let text_sec = self.ui.theme.text_sec;
        let hairline = self.ui.theme.hairline;
        let ty = r.y + self.sc_px(4);
        let max_w = if r.w > px * 2 { r.w - px * 2 } else { 0 };
        self.with_canvas(|c| {
            if !title.is_empty() {
                draw::text_clipped(c, r.x + px, ty, max_w, title, text_sec);
            }
            draw::hline(c, r.x, r.y + r.h - sc, r.w, hairline, sc);
        });
        let _ = self.add_node("", title, WidgetKind::Label, r, false);
    }

    fn scroll_list_emit_item(
        &mut self,
        st: &mut ScrollState,
        idx: usize,
        id: &str,
        label: &str,
    ) -> Option<ListItem> {
        if idx < st.visible_first || idx >= st.visible_last {
            return None;
        }
        let sc = self.scale();
        let count_i64 = st.item_count.min(i64::MAX as usize) as i64;
        let tot = count_i64.saturating_mul(st.item_h as i64);
        let sb_w = if tot > st.view_h as i64 && st.view_h > 0 {
            self.sc_px(8)
        } else {
            0
        };
        let y = clamp_i64(
            (st.list_rect.y as i64)
                .saturating_add((idx.min(i64::MAX as usize) as i64).saturating_mul(st.item_h as i64))
                .saturating_sub(st.scroll_px as i64),
            (i32::MIN / 2) as i64,
            (i32::MAX / 2) as i64,
        ) as i32;
        let r = Rect::new(
            st.list_rect.x,
            y,
            if st.list_rect.w > sb_w {
                st.list_rect.w - sb_w
            } else {
                0
            },
            st.item_h,
        );

        let lnid = node_id_at(&self.ui.nodes, st.list_node_idx);
        let mut sel = st.selected_idx == idx;
        let mut clicked = false;
        let hov = !self.sb_is_dragging(lnid.as_str(), "#sb")
            && self.hit_visible_layer(r, self.layer());
        if hov {
            self.ui.cursor = Cursor::Pointer;
            if self.ui.mouse_pressed {
                st.selected_idx = idx;
                sel = true;
                clicked = true;
                if st.list_node_idx >= 0 {
                    self.ui.set_focus_id(lnid.as_str());
                }
            }
        }

        let row_sel = self.ui.theme.row_sel;
        let accent = self.ui.theme.accent;
        let row_hover = self.ui.theme.row_hover;
        let row_sep = self.ui.theme.row_sep;
        self.with_canvas(|c| {
            if sel {
                draw::rect(c, r, row_sel);
                draw::vline(c, r.x, r.y, r.h, accent, sc * 2);
            } else if hov {
                draw::rect(c, r, row_hover);
            }
            draw::hline(c, r.x, r.y + r.h - sc, r.w, row_sep, sc);
        });

        let nidx = self.add_node(id, label, WidgetKind::ListItem, r.intersect(st.list_rect), true);
        if let Some(ni) = nidx {
            self.ui.nodes[ni].hovered = hov;
            self.ui.nodes[ni].active = sel;
            self.ui.nodes[ni].parent_idx = st.list_node_idx;
        }
        Some(ListItem {
            idx,
            rect: r,
            clicked,
            hovered: hov,
            selected: sel,
            node_idx: nidx.map_or(-1, |i| i as i32),
        })
    }

    fn scroll_list_end_internal(&mut self, st: &mut ScrollState) {
        let count_i64 = st.item_count.min(i64::MAX as usize) as i64;
        let tot = count_i64.saturating_mul(st.item_h as i64);
        if tot > st.view_h as i64 && st.view_h > 0 {
            let sbl = sb_rects(st.list_rect, self.scale(), true, false);
            let lnid = node_id_at(&self.ui.nodes, st.list_node_idx);
            let sb_id = make_suffixed_id(lnid.as_str(), "#sb");
            let layer = self.layer();
            self.scrollbar_draw(
                sb_id.as_str(),
                sbl.vtrack,
                false,
                tot,
                st.view_h as i64,
                st.scroll_px as i64,
                layer,
            );
        }
        self.unclip(st.prev_clip);
    }

    #[inline]
    pub fn scroll_list(
        &mut self,
        id: &str,
        mut st: ScrollState,
        count: usize,
        item_h: i32,
        h: i32,
        mut draw_item: impl FnMut(&mut Self, usize, ListItem),
    ) -> ScrollState {
        self.scroll_list_begin_internal(id, &mut st, count, item_h, h);
        let base = if !id.is_empty() { id } else { "li" };
        let mut n = base.len().min(42);
        while n > 0 && !base.is_char_boundary(n) {
            n -= 1;
        }
        let prefix = &base[..n];
        let mut iid = IdStr::new();
        for idx in st.visible_first..st.visible_last {
            iid.clear();
            iid.push_str(prefix);
            iid.push_str("_");
            push_u64(&mut iid, idx as u64);
            if let Some(item) = self.scroll_list_emit_item(&mut st, idx, iid.as_str(), "") {
                draw_item(self, idx, item);
            }
        }
        self.scroll_list_end_internal(&mut st);
        st
    }

    #[inline]
    pub fn list_item_text(&mut self, item: &ListItem, text: &str, color: u32) {
        if item.node_idx >= 0 && (item.node_idx as usize) < self.ui.nodes.len() {
            self.ui.nodes[item.node_idx as usize].label.set(text);
        }
        let pad = self.sc_px(8);
        let r = Rect::new(
            item.rect.x.saturating_add(pad),
            item.rect.y,
            item.rect.w.saturating_sub(pad.saturating_mul(2)).max(0),
            item.rect.h,
        );
        self.cell_text(r, text, color);
    }

    fn scroll_area_begin_internal(
        &mut self,
        id: &str,
        st: &mut ScrollAreaState,
        w: i32,
        h: i32,
        content_w: i32,
        content_h: i32,
    ) -> bool {
        let sc = self.scale();
        let layer = self.layer();
        let w_px = if w > 0 { self.sc_px(w) } else { 0 };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let cw_px = if content_w > 0 {
            self.sc_px(content_w)
        } else {
            0
        };
        let ch_px = if content_h > 0 {
            self.sc_px(content_h)
        } else {
            0
        };
        let r = self.alloc_rect_px(w_px, h_px);
        st.rect = r;
        st.prev_clip = self.canvas_meta().clip;
        st.start_node = -1;
        st.show_vbar = false;
        st.show_hbar = false;
        st.pushed = false;
        st.view_rect = Rect::new(r.x, r.y, 0, 0);
        if r.w <= 0 || r.h <= 0 || self.ui.stack.len() >= UI_MAX_STACK {
            return false;
        }

        let eff_w = cw_px.max(0);
        let eff_h = if ch_px > 0 { ch_px } else { st.content_h.max(0) };
        st.content_w = eff_w;
        if ch_px > 0 {
            st.content_h = ch_px;
            st.max_y = ch_px;
        } else {
            st.max_y = -1;
        }

        let sbs = self.sc_px(8);
        let mut sv = eff_h > r.h && r.h > 0;
        let sh = eff_w > r.w - (if sv { sbs } else { 0 }) && r.w > 0;
        if sh && !sv && eff_h > r.h - sbs && r.h > sbs {
            sv = true;
        }
        let sbl = sb_rects(r, sc, sv, sh);
        st.show_vbar = sbl.show_v;
        st.show_hbar = sbl.show_h;
        st.view_rect = sbl.view;

        let idx = self.add_node(id, "", WidgetKind::ScrollArea, r, true);
        st.start_node = idx.map_or(-1, |i| i as i32);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);
        if sbl.view.w <= 0 || sbl.view.h <= 0 {
            if self.sb_is_dragging(nid.as_str(), "#vsb")
                || self.sb_is_dragging(nid.as_str(), "#hsb")
            {
                self.ui.scroll_drag_id.clear();
            }
            return false;
        }

        let mx = if eff_w > sbl.view.w {
            (eff_w as i64) - (sbl.view.w as i64)
        } else {
            0
        };
        let my = if eff_h > sbl.view.h {
            (eff_h as i64) - (sbl.view.h as i64)
        } else {
            0
        };
        let mut sx64 = clamp_i64(st.scroll_x as i64, 0, mx);
        let mut sy64 = clamp_i64(st.scroll_y as i64, 0, my);
        let (vh, _vd) = self.sb_drive(
            nid.as_str(),
            "#vsb",
            sbl.vtrack,
            false,
            sbl.show_v,
            eff_h as i64,
            sbl.view.h as i64,
            &mut sy64,
            layer,
        );
        let (hh, _hd) = self.sb_drive(
            nid.as_str(),
            "#hsb",
            sbl.htrack,
            true,
            sbl.show_h,
            eff_w as i64,
            sbl.view.w as i64,
            &mut sx64,
            layer,
        );
        st.scroll_x = i64_to_int_pos(clamp_i64(sx64, 0, mx));
        st.scroll_y = i64_to_int_pos(clamp_i64(sy64, 0, my));
        if let Some(i) = idx {
            self.ui.nodes[i].hovered = self.hit_visible_layer(r, layer) || vh || hh;
        }

        st.prev_clip = self.clip(sbl.view);
        let b = Rect::new(
            sbl.view.x.saturating_sub(st.scroll_x),
            sbl.view.y.saturating_sub(st.scroll_y),
            eff_w.max(sbl.view.w),
            eff_h.max(sbl.view.h),
        );
        if !self.push_layout(b, 0, 0, LayoutDir::VBox, st.start_node) {
            self.unclip(st.prev_clip);
            return false;
        }
        if let Some(lay) = self.ui.cur_layout() {
            st.saved_cx = lay.cur_x;
            st.saved_cy = lay.cur_y;
        }
        st.pushed = true;
        true
    }

    fn scroll_area_end_internal(&mut self, st: &mut ScrollAreaState) {
        if !st.pushed {
            return;
        }
        st.pushed = false;
        let mut mh = match self.ui.cur_layout() {
            Some(lay) if lay.cur_y > st.saved_cy => lay.cur_y - st.saved_cy,
            _ => 0,
        };
        if st.start_node >= 0 && (st.start_node as usize) < self.ui.nodes.len() {
            let start = (st.start_node as usize) + 1;
            for node in &self.ui.nodes[start..] {
                if node.parent_idx == st.start_node {
                    let bot = node
                        .rect
                        .y
                        .saturating_add(node.rect.h)
                        .saturating_sub(st.saved_cy);
                    if bot > mh {
                        mh = bot;
                    }
                }
            }
        }
        if st.max_y < 0 {
            let prev = st.content_h;
            st.content_h = mh;
            st.max_y = mh;
            if prev != mh && ((prev <= st.view_rect.h) != (mh <= st.view_rect.h)) {
                self.ui.wants_redraw = true;
            }
        } else {
            st.max_y = mh;
        }

        self.pop_layout();
        self.unclip(st.prev_clip);
        let nid = node_id_at(&self.ui.nodes, st.start_node);
        let sbl = sb_rects(st.rect, self.scale(), st.show_vbar, st.show_hbar);
        let layer = self.layer();
        if !self.sb_is_dragging(nid.as_str(), "#vsb") && !self.sb_is_dragging(nid.as_str(), "#hsb") {
            let step = (self.sc_px(28) as f64) * 1.5;
            let my = if st.content_h > st.view_rect.h {
                (st.content_h as i64) - (st.view_rect.h as i64)
            } else {
                0
            };
            let mx = if st.content_w > st.view_rect.w {
                (st.content_w as i64) - (st.view_rect.w as i64)
            } else {
                0
            };
            if sbl.show_v && my > 0 {
                let mut sy64 = clamp_i64(st.scroll_y as i64, 0, my);
                if self.apply_wheel(st.rect, false, step, my, &mut sy64, layer) {
                    st.scroll_y = i64_to_int_pos(clamp_i64(sy64, 0, my));
                }
            }
            if sbl.show_h && mx > 0 {
                let mut sx64 = clamp_i64(st.scroll_x as i64, 0, mx);
                if self.apply_wheel(st.rect, true, step, mx, &mut sx64, layer) {
                    st.scroll_x = i64_to_int_pos(clamp_i64(sx64, 0, mx));
                }
            }
        }
        self.sb_draw_pair(
            nid.as_str(),
            "#vsb",
            "#hsb",
            st.rect,
            &sbl,
            true,
            st.content_h as i64,
            st.view_rect.h as i64,
            st.scroll_y as i64,
            true,
            st.content_w as i64,
            st.view_rect.w as i64,
            st.scroll_x as i64,
            layer,
        );
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn scroll_area(
        &mut self,
        id: &str,
        mut st: ScrollAreaState,
        w: i32,
        h: i32,
        content_w: i32,
        content_h: i32,
        body: impl FnOnce(&mut Self),
    ) -> ScrollAreaState {
        if self.scroll_area_begin_internal(id, &mut st, w, h, content_w, content_h) {
            body(self);
            self.scroll_area_end_internal(&mut st);
        }
        st
    }

    #[allow(clippy::too_many_arguments)]
    fn table_begin_internal(
        &mut self,
        id: &str,
        st: &mut TableState,
        cols: &mut [TableCol<'_>],
        scroll_px: &mut i32,
        content_h: i32,
        mut sort_io: Option<&mut TableSort>,
        h: i32,
    ) -> bool {
        let init_sx = st.scroll_x.max(0);
        *st = TableState {
            prev_clip: self.canvas_meta().clip,
            node_idx: -1,
            cur_row: -1,
            scroll_x: init_sx,
            ..TableState::default()
        };
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let r = self.alloc_rect_px(0, h_px);
        st.rect = r;
        if cols.is_empty() || r.w <= 0 || r.h <= 0 {
            return false;
        }

        let sc = self.scale();
        let layer = self.layer();
        st.ncols = cols.len().min(TABLE_MAX_COLS);
        st.content_h = if content_h > 0 {
            self.sc_px(content_h)
        } else {
            0
        };
        st.header_h = FONT_H * sc + self.sc_px(8);
        if st.header_h > r.h {
            st.header_h = r.h;
        }

        let idx = self.add_node(id, "", WidgetKind::Table, r, true);
        st.node_idx = idx.map_or(-1, |i| i as i32);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);

        let mut m = table_layout_metrics(st, sc, Some(cols));
        let mut max_sx = if m.has_hsb {
            (m.total_col_w as i64) - (m.avail_w as i64)
        } else {
            0
        };
        let mut sx64 = clamp_i64(st.scroll_x as i64, 0, max_sx);
        let (hsb_hov, hsb_drag) = self.sb_drive(
            nid.as_str(),
            "#hsb",
            m.sb.htrack,
            true,
            m.has_hsb,
            m.total_col_w as i64,
            m.avail_w as i64,
            &mut sx64,
            layer,
        );
        st.scroll_x = i64_to_int_pos(clamp_i64(sx64, 0, max_sx));

        let mut hdiv: i32 = -1;
        let mut adiv: i32 = -1;
        let hw = self.sc_px(4);
        let mut hclip = Rect::new(r.x, r.y, m.avail_w, st.header_h);
        for i in 0..st.ncols {
            if !cols[i].resizable {
                continue;
            }
            let rid = make_col_resize_id(nid.as_str(), i);
            let ex = clamp_i64(
                (st.col_x[i] as i64) - (st.scroll_x as i64) + (st.col_w[i] as i64),
                (i32::MIN / 2) as i64,
                (i32::MAX / 2) as i64,
            ) as i32;
            let hr = Rect::new(ex - hw, r.y, hw * 2, st.header_h).intersect(hclip);
            if !self.ui.resize_id.is_empty() && self.ui.resize_id == rid {
                if self.ui.left_drag_held() {
                    let dx = (self.ui.mouse_x as i64) - (self.ui.resize_start_px as i64);
                    let nw = self.ui.resize_start_val + (dx as f32) / (sc as f32);
                    let ml = if cols[i].min_width.is_finite() && cols[i].min_width > 2.0 {
                        cols[i].min_width
                    } else if cols[i].min_width > 0.0 {
                        2.0
                    } else {
                        24.0
                    };
                    cols[i].width = if !nw.is_finite() || nw < ml {
                        ml
                    } else if nw > 1e6 {
                        1e6
                    } else {
                        nw
                    };
                    st.resizing = true;
                    adiv = i as i32;
                    self.ui.cursor = Cursor::ColResize;
                    self.ui.wants_redraw = true;
                } else {
                    self.ui.resize_id.clear();
                }
            } else if !st.resizing && !hsb_drag && self.hit_visible_layer(hr, layer) {
                hdiv = i as i32;
                self.ui.cursor = Cursor::ColResize;
                if self.ui.mouse_pressed {
                    self.ui.resize_id = rid;
                    self.ui.resize_start_val = (st.col_w[i] as f32) / (sc as f32);
                    self.ui.resize_start_px = self.ui.mouse_x;
                    st.resizing = true;
                    adiv = i as i32;
                    self.ui.wants_redraw = true;
                }
            }
        }
        if st.resizing {
            m = table_layout_metrics(st, sc, Some(cols));
            hclip.w = m.avail_w;
            max_sx = if m.has_hsb {
                (m.total_col_w as i64) - (m.avail_w as i64)
            } else {
                0
            };
            st.scroll_x = i64_to_int_pos(clamp_i64(st.scroll_x as i64, 0, max_sx));
        }

        let bar_bg = self.ui.theme.bar_bg;
        let row_hover = self.ui.theme.row_hover;
        let text_pri = self.ui.theme.text_pri;
        let text_sec = self.ui.theme.text_sec;
        let text_dim = self.ui.theme.text_dim;
        let accent = self.ui.theme.accent;
        let hairline = self.ui.theme.hairline;

        self.with_canvas(|c| draw::rect(c, Rect::new(r.x, r.y, r.w, st.header_h), bar_bg));
        let phc = self.clip(hclip);
        let pad_x = self.sc_px(6);
        let ly = r.y + (st.header_h - FONT_H * sc) / 2;
        for i in 0..st.ncols {
            let cx = clamp_i64(
                (st.col_x[i] as i64) - (st.scroll_x as i64),
                (i32::MIN / 2) as i64,
                (i32::MAX / 2) as i64,
            ) as i32;
            let cw = st.col_w[i];
            if cw <= 0 || cx + cw <= r.x || cx >= r.x + m.avail_w {
                continue;
            }
            let il = if i > 0 && cols[i - 1].resizable { hw } else { 0 };
            let ir = if cols[i].resizable { hw } else { 0 };
            let cr = Rect::new(
                cx + il,
                r.y,
                if cw > il + ir { cw - il - ir } else { 0 },
                st.header_h,
            )
            .intersect(hclip);
            if cols[i].sortable
                && !st.resizing
                && !hsb_drag
                && hdiv < 0
                && self.hit_visible_layer(cr, layer)
            {
                self.ui.cursor = Cursor::Pointer;
                self.with_canvas(|c| {
                    draw::rect(c, Rect::new(cx, r.y, cw, st.header_h), row_hover);
                });
                if self.ui.mouse_pressed {
                    if let Some(sort) = sort_io.as_deref_mut() {
                        if sort.sort_col == i as i32 {
                            sort.sort_desc = !sort.sort_desc;
                        } else {
                            sort.sort_desc = false;
                            sort.sort_col = i as i32;
                        }
                    }
                    st.sort_changed = true;
                    self.ui.wants_redraw = true;
                }
            }
            let (srt, sort_desc) = match sort_io.as_deref() {
                Some(s) if s.sort_col == i as i32 => (true, s.sort_desc),
                _ => (false, false),
            };
            let tw = cw - pad_x * 2 - (if srt { 10 * sc } else { 0 });
            let lbl = cols[i].label;
            let div_col = if adiv == i as i32 || hdiv == i as i32 {
                text_dim
            } else {
                hairline
            };
            let draw_div = cols[i].resizable && cx + cw < r.x + r.w;
            self.with_canvas(|c| {
                if !lbl.is_empty() && tw > 0 {
                    draw::text_clipped(
                        c,
                        cx + pad_x,
                        ly,
                        tw,
                        lbl,
                        if srt { text_pri } else { text_sec },
                    );
                }
                if srt && cw >= pad_x * 2 + 6 * sc {
                    let ax = cx + cw - pad_x - 3 * sc;
                    let ay = r.y + (st.header_h - 3 * sc) / 2;
                    for ar in 0..3 {
                        let half = if sort_desc { 2 - ar } else { ar };
                        draw::rect(
                            c,
                            Rect::new(ax - half * sc, ay + ar * sc, (half * 2 + 1) * sc, sc),
                            accent,
                        );
                    }
                }
                if draw_div {
                    let dh = if st.header_h > sc * 4 {
                        st.header_h - sc * 4
                    } else {
                        st.header_h
                    };
                    draw::vline(c, cx + cw - sc, r.y + sc * 2, dh, div_col, sc);
                }
            });
        }
        self.unclip(phc);
        self.with_canvas(|c| draw::hline(c, r.x, r.y + st.header_h - sc, r.w, hairline, sc));

        let max_sy = if m.has_vsb {
            (st.content_h as i64) - (m.body_h as i64)
        } else {
            0
        };
        let mut sy64 = clamp_i64(*scroll_px as i64, 0, max_sy);
        let (sb_hov, sb_drag) = self.sb_drive(
            nid.as_str(),
            "#sb",
            m.sb.vtrack,
            false,
            m.has_vsb,
            st.content_h as i64,
            m.body_h as i64,
            &mut sy64,
            layer,
        );

        let body = Rect::new(r.x, m.body_y, r.w, m.body_h);
        let bhov = self.hit_visible_layer(body, layer);
        if bhov && !sb_drag && !hsb_drag {
            let step = (self.sc_px(24) as f64) * 1.5;
            if m.has_vsb {
                let _ = self.apply_wheel(body, false, step, max_sy, &mut sy64, layer);
            }
            if m.has_hsb {
                let mut sxw = st.scroll_x as i64;
                if self.apply_wheel(body, true, step, max_sx, &mut sxw, layer) {
                    st.scroll_x = i64_to_int_pos(sxw);
                }
            }
            if self.ui.mouse_pressed && !nid.is_empty() {
                self.ui.set_focus_id(nid.as_str());
                self.ui.table_focus_id = nid;
            }
        }
        st.scroll_px = i64_to_int_pos(clamp_i64(sy64, 0, max_sy));
        *scroll_px = st.scroll_px;
        if let Some(i) = idx {
            self.ui.nodes[i].hovered = bhov || sb_hov || hsb_hov;
            self.ui.nodes[i].focused = self.ui.is_focused(nid.as_str());
        }
        st.row_y = m.body_y.saturating_sub(st.scroll_px);
        st.prev_clip = self.clip(m.sb.view);
        true
    }

    fn table_row_begin_internal(
        &mut self,
        st: &mut TableState,
        row_idx: usize,
        row_h: i32,
        selected: bool,
    ) -> Option<TableRow> {
        if st.ncols == 0 {
            return None;
        }
        let sc = self.scale();
        let rh = self.sc_px(if row_h > 0 { row_h } else { 24 });
        let m = table_layout_metrics(st, sc, None);
        if m.body_h <= 0 {
            return None;
        }

        let y64 = (m.body_y as i64)
            .saturating_add((row_idx.min(i64::MAX as usize) as i64).saturating_mul(rh as i64))
            .saturating_sub(st.scroll_px as i64);
        let r = Rect::new(
            st.rect.x,
            clamp_i64(y64, (i32::MIN / 2) as i64, (i32::MAX / 2) as i64) as i32,
            m.avail_w,
            rh,
        );
        st.row_rect = r;
        st.cur_row = row_idx.min(i32::MAX as usize) as i32;
        if r.y.saturating_add(r.h) <= m.body_y || r.y >= m.body_y.saturating_add(m.body_h) {
            return None;
        }

        let nid = node_id_at(&self.ui.nodes, st.node_idx);
        let sb_d = self.sb_is_dragging(nid.as_str(), "#sb")
            || self.sb_is_dragging(nid.as_str(), "#hsb");
        let hov = !st.resizing && !sb_d && self.hit_visible_layer(r, self.layer());
        let mut clicked = false;
        if hov {
            self.ui.cursor = Cursor::Pointer;
            if self.ui.mouse_pressed(BTN_LEFT) {
                clicked = true;
                if !nid.is_empty() {
                    self.ui.set_focus_id(nid.as_str());
                    self.ui.table_focus_id = nid;
                }
            }
        }

        let row_sel = self.ui.theme.row_sel;
        let accent = self.ui.theme.accent;
        let row_hover = self.ui.theme.row_hover;
        let sub_bg = self.ui.theme.sub_bg;
        let row_sep = self.ui.theme.row_sep;
        self.with_canvas(|c| {
            if selected {
                draw::rect(c, r, row_sel);
                draw::vline(c, r.x, r.y, r.h, accent, sc * 2);
            } else if hov {
                draw::rect(c, r, row_hover);
            } else if (row_idx & 1) != 0 {
                draw::rect(c, r, sub_bg);
            }
            draw::hline(c, r.x, r.y + r.h - sc, r.w, row_sep, sc);
        });
        Some(TableRow {
            idx: row_idx,
            rect: r,
            clicked,
            hovered: hov,
            selected,
            ncols: st.ncols,
            col_x: st.col_x,
            col_w: st.col_w,
            scroll_x: st.scroll_x,
            pad_x: self.sc_px(6),
        })
    }

    #[inline]
    pub fn table_row(
        &mut self,
        tb: &mut TableState,
        row_idx: usize,
        row_h: i32,
        selected: bool,
        draw_row: impl FnOnce(&mut Self, TableRow),
    ) -> bool {
        let Some(row) = self.table_row_begin_internal(tb, row_idx, row_h, selected) else {
            return false;
        };
        let clicked = row.clicked;
        draw_row(self, row);
        tb.row_y = tb.row_y.saturating_add(tb.row_rect.h);
        clicked
    }

    pub fn table_cell(&self, st: &TableState, col_idx: usize) -> Rect {
        if col_idx >= st.ncols || col_idx >= TABLE_MAX_COLS {
            return Rect::ZERO;
        }
        let px = self.sc_px(6);
        let w = st.col_w[col_idx].saturating_sub(px.saturating_mul(2));
        let x = clamp_i64(
            (st.col_x[col_idx] as i64) - (st.scroll_x as i64) + (px as i64),
            (i32::MIN / 2) as i64,
            (i32::MAX / 2) as i64,
        ) as i32;
        Rect::new(x, st.row_rect.y, w.max(0), st.row_rect.h)
    }

    fn table_end_internal(
        &mut self,
        st: &mut TableState,
        scroll_px: &mut i32,
        scroll_x: Option<&mut i32>,
    ) {
        *scroll_px = st.scroll_px;
        if let Some(sx) = scroll_x {
            *sx = st.scroll_x;
        }
        let sc = self.scale();
        if st.ncols > 0 {
            self.unclip(st.prev_clip);
            let m = table_layout_metrics(st, sc, None);
            let nid = node_id_at(&self.ui.nodes, st.node_idx);
            let layer = self.layer();
            self.sb_draw_pair(
                nid.as_str(),
                "#sb",
                "#hsb",
                st.rect,
                &m.sb,
                m.body_h > 0,
                st.content_h as i64,
                m.body_h as i64,
                st.scroll_px as i64,
                m.avail_w > 0 && m.has_hsb,
                m.total_col_w as i64,
                m.avail_w as i64,
                st.scroll_x as i64,
                layer,
            );
        }
        if st.rect.w > 0 && st.rect.h > 0 {
            let hairline = self.ui.theme.hairline;
            self.with_canvas(|c| draw::rect_outline(c, st.rect, hairline, sc));
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn table(
        &mut self,
        id: &str,
        cols: &mut [TableCol<'_>],
        scroll: &mut i32,
        scroll_x: Option<&mut i32>,
        content_h: i32,
        sort_io: Option<&mut TableSort>,
        h: i32,
        body: impl FnOnce(&mut Self, &mut TableState),
    ) -> bool {
        let mut st = TableState {
            scroll_x: scroll_x.as_deref().copied().unwrap_or(0).max(0),
            ..TableState::default()
        };
        if self.table_begin_internal(id, &mut st, cols, scroll, content_h, sort_io, h) {
            body(self, &mut st);
            self.table_end_internal(&mut st, scroll, scroll_x);
        }
        st.sort_changed
    }

    pub fn table_nav(
        &mut self,
        st: &mut TableState,
        row_count: usize,
        row_h: i32,
        sel_row: &mut usize,
    ) -> TableNavOutcome {
        let mut act = false;
        if row_count == 0
            || (self.ui.prev_modal_active && self.ui.modal_depth == 0)
            || !self.ui.has_key
            || self.ui.key_consumed
        {
            return TableNavOutcome::default();
        }
        let nid = node_id_at(&self.ui.nodes, st.node_idx);
        if nid.is_empty()
            || (!self.ui.is_focused(nid.as_str())
                && (!self.ui.focus_id.is_empty() || !self.ui.table_focus_id.eq_str(nid.as_str())))
        {
            return TableNavOutcome::default();
        }

        let rh = self.sc_px(if row_h > 0 { row_h } else { 24 });
        let prev_sel = *sel_row;
        let m = table_layout_metrics(st, self.scale(), None);
        let page = if rh > 0 && m.body_h > 0 {
            (m.body_h / rh).max(1) as usize
        } else {
            1
        };
        if !self.list_nav(row_count, page, sel_row, Some(&mut act)) {
            return TableNavOutcome::default();
        }
        if !act && m.body_h > 0 {
            let tot = (row_count.min(i64::MAX as usize) as i64).saturating_mul(rh as i64);
            let max_s = if tot > m.body_h as i64 {
                tot - m.body_h as i64
            } else {
                0
            };
            let mut sp = st.scroll_px as i64;
            scroll_sel_into_view(*sel_row, rh, m.body_h, max_s, &mut sp);
            st.scroll_px = i64_to_int_pos(sp);
        }
        TableNavOutcome {
            changed: *sel_row != prev_sel,
            activated: act,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Canvas, KEY_RETURN, btn_bit};
    use crate::ui::Ui;

    #[test]
    fn sb_rects_and_thumb_bounds() {
        let outer = Rect::new(10, 20, 100, 80);
        let l = sb_rects(outer, 2, true, true);
        assert_eq!(l.sb_thick, 16);
        assert_eq!(l.view, Rect::new(10, 20, 84, 64));
        assert_eq!(l.vtrack, Rect::new(94, 20, 16, 64));
        assert_eq!(l.htrack, Rect::new(10, 84, 84, 16));

        let dtrk = sb_visual_track(l.vtrack, false, 2);
        let (pos, len) = sb_thumb_geom(dtrk, false, 1_000_000_000_000, 64, 500_000_000_000, 2);
        assert!(pos >= dtrk.y);
        assert!(pos + len <= dtrk.y + dtrk.h);

        let tiny = sb_rects(Rect::new(0, 0, 4, 4), 2, true, true);
        assert_eq!(tiny.view.w, 0);
        assert_eq!(tiny.view.h, 0);
    }

    #[test]
    fn list_nav_clamps_and_activates() {
        let mut ui = Ui::new();
        let mut px = vec![0u32; 64 * 64];
        let mut sel = 0usize;
        let mut act = false;
        let mut f = ui.begin(Canvas::new(&mut px, 64, 64, 64, 1), 10);
        f.ui.has_key = true;
        f.ui.key_sym = KEY_DOWN;
        assert!(f.list_nav(5, 2, &mut sel, Some(&mut act)));
        assert_eq!(sel, 1);
        assert!(!act);

        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = b'x' as u32;
        assert!(!f.list_nav(5, 2, &mut sel, Some(&mut act)));
        assert_eq!(sel, 1);

        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = KEY_END;
        assert!(f.list_nav(5, 2, &mut sel, Some(&mut act)));
        assert_eq!(sel, 4);

        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = KEY_RETURN;
        assert!(f.list_nav(5, 2, &mut sel, Some(&mut act)));
        assert!(act);
    }

    #[test]
    fn wheel_rejects_non_finite_and_clamps() {
        let mut ui = Ui::new();
        let mut px = vec![0u32; 64 * 64];
        let mut scroll = 10i64;
        let mut f = ui.begin(Canvas::new(&mut px, 64, 64, 64, 1), 10);
        f.ui.scroll_delta = f64::NAN;
        assert!(!f.apply_wheel(Rect::new(0, 0, 64, 64), false, 10.0, 100, &mut scroll, 0));
        f.ui.scroll_delta = f64::INFINITY;
        assert!(!f.apply_wheel(Rect::new(0, 0, 64, 64), false, 10.0, 100, &mut scroll, 0));
        assert_eq!(scroll, 10);
    }

    #[test]
    fn table_cols_nan_inf_overflow_safe() {
        let mut st = TableState {
            rect: Rect::new(0, 0, 200, 100),
            ncols: 3,
            header_h: 24,
            content_h: 300,
            ..TableState::default()
        };
        let cols = [
            TableCol {
                label: "A",
                width: 1e9,
                min_width: 20.0,
                resizable: true,
                sortable: true,
            },
            TableCol {
                label: "B",
                width: f32::NAN,
                min_width: f32::NAN,
                resizable: true,
                sortable: false,
            },
            TableCol {
                label: "C",
                width: f32::INFINITY,
                min_width: -5.0,
                resizable: false,
                sortable: false,
            },
        ];
        let m = table_layout_metrics(&mut st, 2, Some(&cols));
        assert!(m.has_vsb);
        assert!(m.has_hsb);
        assert!(st.col_w[0] > 0);
        assert!(st.col_w[1] > 0);
        assert!(st.col_w[2] > 0);
    }

    #[test]
    fn scroll_drag_clears_when_hidden_or_released() {
        let mut ui = Ui::new();
        ui.scroll_drag_id.set("list#sb");
        ui.mouse_down_mask = 0;
        let mut px = vec![0u32; 64 * 64];
        let mut scroll = 50i64;
        let mut f = ui.begin(Canvas::new(&mut px, 64, 64, 64, 1), 10);
        assert!(!f.scrollbar_interact(
            "list#sb",
            Rect::new(56, 0, 8, 64),
            false,
            32,
            64,
            &mut scroll,
            0
        ));
        assert!(f.ui.scroll_drag_id.is_empty());
        assert_eq!(scroll, 0);

        f.ui.scroll_drag_id.set("list#sb");
        f.ui.mouse_down_mask = btn_bit(BTN_LEFT);
        f.ui.mouse_released_mask = btn_bit(BTN_LEFT);
        scroll = 20;
        let _ = f.scrollbar_interact(
            "list#sb",
            Rect::new(56, 0, 8, 64),
            false,
            200,
            64,
            &mut scroll,
            0,
        );
        assert!(f.ui.scroll_drag_id.is_empty());
    }

    #[test]
    fn scroll_area_zero_size_preserves_stack_and_clip() {
        let mut ui = Ui::new();
        let mut px = vec![0u32; 64 * 64];
        let mut sa = ScrollAreaState::default();
        let mut f = ui.begin(Canvas::new(&mut px, 64, 64, 64, 1), 0);
        let depth_before = f.ui.stack.len();
        let clip_before = f.canvas_meta().clip;
        let mut ran = false;
        sa = f.scroll_area("sa", sa, 4, 4, 100, 100, |_f| {
            ran = true;
        });
        assert!(!ran);
        assert!(!sa.pushed);
        assert_eq!(f.ui.stack.len(), depth_before);
        assert_eq!(f.canvas_meta().clip, clip_before);
    }

    #[test]
    fn table_row_click_only_left_button() {
        use crate::types::{BTN_MIDDLE, BTN_RIGHT};

        let mut ui = Ui::new();
        let mut px = vec![0u32; 240 * 160];
        let mut cols = [
            TableCol {
                label: "Name",
                width: 120.0,
                min_width: 40.0,
                resizable: true,
                sortable: false,
            },
            TableCol {
                label: "Value",
                width: 0.0,
                min_width: 40.0,
                resizable: false,
                sortable: false,
            },
        ];
        let mut scroll_px = 0;

        let mut row0_rect = Rect::ZERO;
        ui.frame(Canvas::new(&mut px, 240, 160, 240, 1), 10, |f| {
            f.table("tbl", &mut cols, &mut scroll_px, None, 120, None, 120, |f, tb| {
                let clk = f.table_row(tb, 0, 24, false, |_f, row| {
                    row0_rect = row.rect;
                    assert!(!row.clicked);
                });
                assert!(!clk);
            });
        });
        let cx = row0_rect.x + 20;
        let cy = row0_rect.y + row0_rect.h / 2;

        for btn in [BTN_RIGHT, BTN_MIDDLE] {
            ui.mouse_button(cx, cy, btn, true);
            let mut clk = false;
            ui.frame(Canvas::new(&mut px, 240, 160, 240, 1), 20, |f| {
                f.table("tbl", &mut cols, &mut scroll_px, None, 120, None, 120, |f, tb| {
                    clk = f.table_row(tb, 0, 24, false, |_f, _row| {});
                });
            });
            assert!(!clk, "non-left button {btn} must not fire table row click");
            ui.mouse_button(cx, cy, btn, false);
        }

        ui.mouse_button(cx, cy, BTN_LEFT, true);
        let mut clk = false;
        ui.frame(Canvas::new(&mut px, 240, 160, 240, 1), 30, |f| {
            f.table("tbl", &mut cols, &mut scroll_px, None, 120, None, 120, |f, tb| {
                clk = f.table_row(tb, 0, 24, false, |_f, row| {
                    assert!(row.clicked);
                });
            });
        });
        assert!(clk, "BTN_LEFT must fire table row click");
    }

    #[test]
    fn scroll_extreme_coords_and_sel_no_overflow() {
        let l = sb_rects(Rect::new(i32::MAX - 5, i32::MAX - 5, 100, 100), 1, true, true);
        assert!(l.show_v && l.show_h);

        let mut ui = Ui::new();
        let mut px = vec![0u32; 240 * 160];
        let mut sel = usize::MAX;
        {
            let mut f = ui.begin(Canvas::new(&mut px, 240, 160, 240, 1), 10);
            f.ui.has_key = true;
            f.ui.key_sym = KEY_DOWN;
            assert!(f.list_nav(5, 2, &mut sel, None));
            assert_eq!(sel, 4);
        }

        let mut cols = [
            TableCol {
                label: "A",
                width: 80.0,
                min_width: 24.0,
                resizable: true,
                sortable: false,
            },
            TableCol {
                label: "B",
                width: 0.0,
                min_width: 24.0,
                resizable: false,
                sortable: false,
            },
        ];
        let mut scroll_px = 0;
        ui.resize_id.set("tbl#c0");
        ui.resize_start_val = 80.0;
        ui.resize_start_px = 80;
        ui.mouse_down_mask = btn_bit(BTN_LEFT);
        ui.mouse_x = i32::MIN;
        ui.frame(Canvas::new(&mut px, 240, 160, 240, 1), 20, |f| {
            f.table("tbl", &mut cols, &mut scroll_px, None, 120, None, 120, |_f, _tb| {});
        });
        assert!(cols[0].width.is_finite() && cols[0].width >= 24.0);
    }
}
