use crate::draw;
use crate::font;
use crate::types::{
    BTN_LEFT, BTN_RIGHT, Canvas, CanvasMeta, Cursor, FONT_H, FONT_W, IdStr, KEY_DOWN, KEY_END,
    KEY_ESCAPE, KEY_HOME, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_SPACE, KEY_UP, LabelStr, LayoutDir,
    ModalOutcome, Rect, SmallStr, UI_MAX_STACK, UI_OVERLAY_STACK_MAX, WidgetKind, fnv1a,
    is_enter_key,
};
use crate::ui::UiFrame;
use core::fmt::Write as _;

const MENU_MAX_ITEMS: usize = 32;
const DD_VISIBLE_MAX: usize = 16;
const DD_MAX_ROWS: usize = 10;
const DD_MAX_DEFERRED: usize = 4;
const POP_SCRATCH_MAX_PX: usize = 480 * 360;
const POP_MAX_DEFERRED: usize = 4;
const POP_STACK_MAX: usize = 4;
const TOOLTIP_DELAY_MS: i64 = 400;

type ShortcutStr = SmallStr<32>;
type TooltipStr = SmallStr<256>;

#[derive(Clone, Copy, Default)]
struct MenuItemBuf {
    label: LabelStr,
    shortcut: ShortcutStr,
    y_off: i32,
    h: i32,
    disabled: bool,
    is_sep: bool,
}

#[derive(Clone, Default)]
struct DefMenu {
    active: bool,
    id: IdStr,
    rect: Rect,
    base_layer: i32,
    layer: i32,
    pad_x: i32,
    pad_y: i32,
    kb_idx: i32,
    items: Vec<MenuItemBuf>,
}

#[derive(Clone)]
struct DefDd {
    active: bool,
    menu_id: IdStr,
    pop: Rect,
    base_layer: i32,
    layer: i32,
    pad_x: i32,
    item_pad_y: i32,
    item_h: i32,
    cur_idx: i32,
    kb_idx: i32,
    scroll_idx: usize,
    total_count: usize,
    vis_count: usize,
    opts: [LabelStr; DD_VISIBLE_MAX],
}

impl Default for DefDd {
    fn default() -> Self {
        Self {
            active: false,
            menu_id: IdStr::new(),
            pop: Rect::ZERO,
            base_layer: 0,
            layer: 0,
            pad_x: 0,
            item_pad_y: 0,
            item_h: 0,
            cur_idx: 0,
            kb_idx: 0,
            scroll_idx: 0,
            total_count: 0,
            vis_count: 0,
            opts: [LabelStr::new(); DD_VISIBLE_MAX],
        }
    }
}

#[derive(Clone, Copy, Default)]
struct DefTt {
    active: bool,
    tid: IdStr,
    text: TooltipStr,
    rect: Rect,
    pad_x: i32,
    pad_y: i32,
    base_layer: i32,
    layer: i32,
}

#[derive(Clone, Copy, Default)]
struct DefPop {
    active: bool,
    base_layer: i32,
    stride: i32,
    shadow_sc: i32,
    dst: Rect,
    arena_off: usize,
}

#[derive(Clone, Copy, Default)]
struct PopRec {
    redirected: bool,
    saved_ime_want: bool,
    off_x: i32,
    off_y: i32,
    start_node: usize,
    arena_off: usize,
    canvas_meta: CanvasMeta,
    saved_ime_rect: Rect,
}

#[derive(Default)]
struct CtxState {
    active: bool,
    fresh: bool,
    dismissed_by_item: bool,
    has_state: bool,
    kb_activate: bool,
    state_id: IdStr,
    cur_id: IdStr,
    orig_ax: i32,
    orig_ay: i32,
    w: i32,
    cur_y: i32,
    last_item_count: usize,
    kb_idx: i32,
    kb_move: i32,
    last_rect: Rect,
    items: Vec<MenuItemBuf>,
}

#[derive(Default)]
pub(crate) struct OverlayRuntime {
    pop_arena: Vec<u32>,
    pop_arena_used: usize,
    def_pop: [DefPop; POP_MAX_DEFERRED],
    def_pop_count: usize,
    pop_rec: [PopRec; POP_STACK_MAX],
    pop_rec_depth: usize,
    pub(crate) pop_off_x: i32,
    pub(crate) pop_off_y: i32,

    def_menu: Vec<DefMenu>,
    def_dd: Vec<DefDd>,
    def_dd_count: usize,
    def_tt: DefTt,

    cur_ov_rects: [Rect; UI_OVERLAY_STACK_MAX],
    cur_ov_base_layer: [i32; UI_OVERLAY_STACK_MAX],
    cur_ov_layers: [i32; UI_OVERLAY_STACK_MAX],
    cur_ov_anchors: [Rect; UI_OVERLAY_STACK_MAX],
    cur_ov_count: usize,
    pub(crate) prev_ov_layers: [i32; UI_OVERLAY_STACK_MAX],
    pub(crate) prev_ov_anchors: [Rect; UI_OVERLAY_STACK_MAX],
    pub(crate) block_below_layer: i32,

    ctx: CtxState,

    dd_open_id: IdStr,
    dd_scroll_idx: usize,
    dd_kb_idx: i32,
    dd_seen_this_frame: bool,

    tt_last_valid: bool,
    tt_last_target: Rect,
}

impl OverlayRuntime {
    #[inline(always)]
    fn active_redirect_idx(&self) -> Option<usize> {
        let mut i = self.pop_rec_depth;
        while i > 0 {
            i -= 1;
            if self.pop_rec[i].redirected {
                return Some(i);
            }
        }
        None
    }

    fn clear_deferred(&mut self) {
        for p in &mut self.def_pop[..self.def_pop_count] {
            p.active = false;
        }
        self.def_pop_count = 0;
        self.pop_arena_used = 0;
        if let Some(m) = self.def_menu.first_mut() {
            m.active = false;
            m.items.clear();
        }
        for d in &mut self.def_dd[..self.def_dd_count] {
            d.active = false;
        }
        self.def_dd_count = 0;
        self.def_tt.active = false;
    }

    pub(crate) fn begin_frame(&mut self) {
        self.clear_deferred();
        self.pop_rec_depth = 0;
        self.pop_off_x = 0;
        self.pop_off_y = 0;
        self.cur_ov_count = 0;
        self.block_below_layer = 0;
        self.dd_seen_this_frame = false;
    }

    #[inline(always)]
    pub(crate) fn has_active_redirect(&self) -> bool {
        self.active_redirect_idx().is_some()
    }

    #[inline(always)]
    pub(crate) fn active_canvas_meta(&self) -> Option<CanvasMeta> {
        let idx = self.active_redirect_idx()?;
        Some(self.pop_rec[idx].canvas_meta)
    }

    pub(crate) fn with_redirect_canvas<R>(&mut self, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        if let Some(idx) = self.active_redirect_idx() {
            let rec = self.pop_rec[idx];
            let meta = rec.canvas_meta;
            let len = (meta.w.max(0) as usize).saturating_mul(meta.h.max(0) as usize);
            let end = rec.arena_off.saturating_add(len).min(self.pop_arena.len());
            let slice = &mut self.pop_arena[rec.arena_off..end];
            let mut c = Canvas {
                px: slice,
                w: meta.w,
                h: meta.h,
                stride: meta.stride,
                scale: meta.scale,
                clip: meta.clip,
            };
            let out = f(&mut c);
            self.pop_rec[idx].canvas_meta.clip = c.clip;
            out
        } else {
            let mut empty = [];
            let mut c = Canvas::new(&mut empty, 0, 0, 0, 1);
            f(&mut c)
        }
    }

    #[inline(always)]
    pub(crate) fn clip_redirect(&mut self, r: Rect) -> Option<Rect> {
        let idx = self.active_redirect_idx()?;
        let prev = self.pop_rec[idx].canvas_meta.clip;
        self.pop_rec[idx].canvas_meta.clip = prev.intersect(r);
        Some(prev)
    }

    #[inline(always)]
    pub(crate) fn unclip_redirect(&mut self, prev: Rect) -> bool {
        if let Some(idx) = self.active_redirect_idx() {
            let m = &mut self.pop_rec[idx].canvas_meta;
            m.clip = Rect::new(0, 0, m.w, m.h).intersect(prev);
            true
        } else {
            false
        }
    }

    fn record_rect(&mut self, win_r: Rect, anc_win_r: Rect, base_layer: i32, layer: i32) {
        if self.cur_ov_count < UI_OVERLAY_STACK_MAX {
            self.cur_ov_rects[self.cur_ov_count] = win_r;
            self.cur_ov_base_layer[self.cur_ov_count] = base_layer;
            self.cur_ov_layers[self.cur_ov_count] = layer.max(1);
            self.cur_ov_anchors[self.cur_ov_count] = anc_win_r;
            self.cur_ov_count += 1;
        }
    }

    #[inline(always)]
    fn block_below(&mut self, layer: i32) {
        if layer > self.block_below_layer {
            self.block_below_layer = layer;
        }
    }

    #[inline(always)]
    fn dd_is_open(&self, nid: &str) -> bool {
        !nid.is_empty() && !self.dd_open_id.is_empty() && self.dd_open_id.eq_str(nid)
    }

    fn dd_open(&mut self, nid: &str, kb: usize, vis_rows: usize, total: usize) {
        self.dd_open_id.set(nid);
        self.dd_kb_idx = kb as i32;
        let max_scroll = total.saturating_sub(vis_rows);
        self.dd_scroll_idx = kb.saturating_sub(vis_rows / 2).min(max_scroll);
    }

    #[inline(always)]
    fn dd_close(&mut self) {
        self.dd_open_id.clear();
        self.dd_scroll_idx = 0;
        self.dd_kb_idx = 0;
    }
}

#[allow(clippy::too_many_arguments)]
fn clamp_to_viewport_geom(
    vw: i32,
    vh: i32,
    sc: i32,
    off_x: i32,
    off_y: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Rect {
    let vw = vw as i64;
    let vh = vh as i64;
    let margin = 4i64 * (sc.max(1) as i64);
    let mut w = w as i64;
    let mut h = h as i64;
    if vw > margin * 2 && w > vw - margin * 2 {
        w = vw - margin * 2;
    }
    if vh > margin * 2 && h > vh - margin * 2 {
        h = vh - margin * 2;
    }
    w = w.max(1);
    h = h.max(1);
    let mut wx = (x as i64) + (off_x as i64);
    let mut wy = (y as i64) + (off_y as i64);
    if wx + w > vw - margin {
        wx = vw - margin - w;
    }
    if wy + h > vh - margin {
        wy = vh - margin - h;
    }
    if wx < margin {
        wx = margin;
    }
    if wy < margin {
        wy = margin;
    }
    let rx = (wx.max(0) - (off_x as i64)).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let ry = (wy.max(0) - (off_y as i64)).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    Rect::new(
        rx,
        ry,
        w.min(i32::MAX as i64) as i32,
        h.min(i32::MAX as i64) as i32,
    )
}

#[allow(clippy::too_many_arguments)]
fn anchor_popup_rect_geom(
    vw: i32,
    vh: i32,
    sc: i32,
    off_x: i32,
    off_y: i32,
    anc: Rect,
    w: i32,
    h: i32,
) -> Rect {
    let vw = vw as i64;
    let vh = vh as i64;
    let sc = sc.max(1) as i64;
    let gap = 2 * sc;
    let margin = 4 * sc;
    let mut w = w as i64;
    let mut h = h as i64;
    if vw > margin * 2 && w > vw - margin * 2 {
        w = vw - margin * 2;
    }
    if vh > margin * 2 && h > vh - margin * 2 {
        h = vh - margin * 2;
    }
    w = w.max(1);
    h = h.max(1);

    let ax = (anc.x as i64) + (off_x as i64);
    let ay = (anc.y as i64) + (off_y as i64);
    let mut x = ax;
    let mut y = ay + (anc.h as i64) + gap;
    if x + w > vw - margin {
        x = ax + (anc.w as i64) - w;
    }
    if x + w > vw - margin {
        x = vw - margin - w;
    }
    if x < margin {
        x = margin;
    }
    if y + h > vh - margin {
        let above = ay - h - gap;
        y = if above >= margin && above + h <= vh - margin {
            above
        } else if ay > vh - (ay + (anc.h as i64)) {
            margin
        } else {
            vh - margin - h
        };
    }
    if y + h > vh - margin {
        y = vh - margin - h;
    }
    if y < margin {
        y = margin;
    }
    let rx = (x.max(0) - (off_x as i64)).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let ry = (y.max(0) - (off_y as i64)).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    Rect::new(
        rx,
        ry,
        w.min(i32::MAX as i64) as i32,
        h.min(i32::MAX as i64) as i32,
    )
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    fn pop_shift_coords(&mut self, dx: i32, dy: i32) {
        self.ui.mouse_x = self.ui.mouse_x.saturating_add(dx);
        self.ui.mouse_y = self.ui.mouse_y.saturating_add(dy);
        self.ui.mouse_prev_x = self.ui.mouse_prev_x.saturating_add(dx);
        self.ui.mouse_prev_y = self.ui.mouse_prev_y.saturating_add(dy);
        self.ui.drag_start_x = self.ui.drag_start_x.saturating_add(dx);
        self.ui.drag_start_y = self.ui.drag_start_y.saturating_add(dy);
        self.ui.last_click_x = self.ui.last_click_x.saturating_add(dx);
        self.ui.last_click_y = self.ui.last_click_y.saturating_add(dy);
        self.ui.overlay_rt.pop_off_x = self.ui.overlay_rt.pop_off_x.saturating_sub(dx);
        self.ui.overlay_rt.pop_off_y = self.ui.overlay_rt.pop_off_y.saturating_sub(dy);
    }

    fn overlay_set_public(&mut self, id: &str, r: Rect) {
        self.ui.overlay_id.set(id);
        self.ui.overlay_x = r.x;
        self.ui.overlay_y = r.y;
        self.ui.overlay_w = r.w;
        self.ui.overlay_h = r.h;
    }

    pub(crate) fn overlay_push_layer(&mut self, id: &str, r: Rect) {
        let d = self.ui.overlay_depth;
        if d < 0 || (d as usize) >= UI_OVERLAY_STACK_MAX {
            return;
        }
        let idx = d as usize;
        self.ui.overlay_stack[idx] = r;
        self.ui.overlay_stack_id[idx].set(id);
        self.ui.overlay_depth = d + 1;
        self.overlay_set_public(id, r);
    }

    pub(crate) fn overlay_pop_layer(&mut self) {
        if self.ui.overlay_depth <= 0 {
            return;
        }
        self.ui.overlay_depth -= 1;
        if self.ui.overlay_depth > 0 {
            let top = (self.ui.overlay_depth - 1) as usize;
            let top_id = self.ui.overlay_stack_id[top];
            let top_r = self.ui.overlay_stack[top];
            self.overlay_set_public(top_id.as_str(), top_r);
        } else {
            self.overlay_set_public("", Rect::ZERO);
        }
    }

    fn clamp_to_viewport(&self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        clamp_to_viewport_geom(
            self.canvas.w,
            self.canvas.h,
            self.scale(),
            self.ui.overlay_rt.pop_off_x,
            self.ui.overlay_rt.pop_off_y,
            x,
            y,
            w,
            h,
        )
    }

    fn anchor_popup_rect(&self, anc: Rect, w: i32, h: i32) -> Rect {
        anchor_popup_rect_geom(
            self.canvas.w,
            self.canvas.h,
            self.scale(),
            self.ui.overlay_rt.pop_off_x,
            self.ui.overlay_rt.pop_off_y,
            anc,
            w,
            h,
        )
    }

    fn deferred_begin(
        &mut self,
        r: Rect,
        id: Option<&str>,
        lbl: &str,
        kind: WidgetKind,
        layer: i32,
        box_bg: bool,
    ) -> Rect {
        let prev = self.canvas.clip;
        self.canvas.clip = Rect::new(0, 0, self.canvas.w, self.canvas.h);
        if box_bg {
            let bg = self.ui.theme.panel_bg;
            let bdr = self.ui.theme.pill_bdr;
            self.draw_shadow_box(r, bg, bdr);
        }
        if let Some(nid) = id
            && let Some(idx) = self.add_node(nid, lbl, kind, r, false)
        {
            self.ui.nodes[idx].parent_idx = -1;
            self.ui.nodes[idx].layer = layer;
        }
        prev
    }

    fn draw_deferred_popover(&mut self, p: DefPop) {
        if !p.active || (self.ui.modal_active && p.base_layer == 0) {
            return;
        }
        if !self.canvas.is_valid() {
            return;
        }
        let d = p.dst;
        let prev = self.deferred_begin(d, None, "", WidgetKind::Popover, 0, false);
        let sc = p.shadow_sc.max(1);
        if d.h - sc > 0 {
            draw::rect(
                &mut self.canvas,
                Rect::new(d.x + d.w, d.y + 2 * sc, 2 * sc, d.h - sc),
                0x050505,
            );
        }
        if d.w > 0 {
            draw::rect(
                &mut self.canvas,
                Rect::new(d.x + 2 * sc, d.y + d.h, d.w, 2 * sc),
                0x050505,
            );
        }
        let x0 = d.x.max(0);
        let y0 = d.y.max(0);
        let x1 = d.x.saturating_add(d.w).min(self.canvas.w);
        let y1 = d.y.saturating_add(d.h).min(self.canvas.h);
        if x1 > x0 && y1 > y0 && p.stride > 0 {
            let row_len = (x1 - x0) as usize;
            let dst_stride = self.canvas.stride as usize;
            let src_stride = p.stride as usize;
            let arena = &self.ui.overlay_rt.pop_arena;
            for y in y0..y1 {
                let dst_start = (y as usize) * dst_stride + (x0 as usize);
                let src_start = p.arena_off
                    + ((y - d.y) as usize) * src_stride
                    + ((x0 - d.x) as usize);
                if src_start + row_len <= arena.len()
                    && dst_start + row_len <= self.canvas.px.len()
                {
                    self.canvas.px[dst_start..dst_start + row_len]
                        .copy_from_slice(&arena[src_start..src_start + row_len]);
                }
            }
        }
        self.canvas.clip = prev;
    }

    fn draw_deferred_menu(&mut self, m: &DefMenu) {
        if !m.active || (self.ui.modal_active && m.base_layer == 0) {
            return;
        }
        let sc = self.canvas.scale.max(1);
        let r = m.rect;
        let prev = self.deferred_begin(r, Some(m.id.as_str()), "", WidgetKind::Menu, m.layer, true);
        let hairline = self.ui.theme.hairline;
        let row_sel = self.ui.theme.row_sel;
        let row_hover = self.ui.theme.row_hover;
        let btn_dis_fg = self.ui.theme.btn_dis_fg;
        let text_dim = self.ui.theme.text_dim;
        let text_pri = self.ui.theme.text_pri;
        let accent = self.ui.theme.accent;
        let gap12 = self.sc_px(12);
        let mx = self.ui.mouse_x;
        let my = self.ui.mouse_y;
        let mouse_in = self.ui.mouse_in;

        for (i, it) in m.items.iter().enumerate() {
            let iy = r.y + m.pad_y + it.y_off;
            if it.is_sep {
                draw::hline(&mut self.canvas, r.x + sc * 2, iy + it.h / 2, r.w - sc * 4, hairline, sc);
                continue;
            }
            let ir = Rect::new(r.x + sc, iy, r.w - sc * 2, it.h);
            let hov = !it.disabled && mouse_in && ir.contains(mx, my);
            let sel = !it.disabled && (i as i32 == m.kb_idx);
            if hov || sel {
                draw::rect(&mut self.canvas, ir, if sel { row_sel } else { row_hover });
            }
            let ty = ir.y + (ir.h - FONT_H * sc) / 2;
            let mut sc_w = 0;
            if !it.shortcut.is_empty() {
                sc_w = font::text_width(it.shortcut.as_str(), sc);
                draw::text_clipped(
                    &mut self.canvas,
                    r.x + r.w - m.pad_x - sc_w,
                    ty,
                    sc_w,
                    it.shortcut.as_str(),
                    if it.disabled { btn_dis_fg } else { text_dim },
                );
            }
            let mlw = (r.w - m.pad_x * 2) - sc_w - (if sc_w > 0 { gap12 } else { 0 });
            if mlw > 0 && !it.label.is_empty() {
                let fg = if it.disabled {
                    btn_dis_fg
                } else if hov || sel {
                    accent
                } else {
                    text_pri
                };
                draw::text_clipped(&mut self.canvas, r.x + m.pad_x, ty, mlw, it.label.as_str(), fg);
            }
        }
        self.canvas.clip = prev;
    }

    fn draw_deferred_dd(&mut self, dd: &DefDd) {
        if !dd.active || (self.ui.modal_active && dd.base_layer == 0) {
            return;
        }
        let sc = self.canvas.scale.max(1);
        let pop = dd.pop;
        let prev = self.deferred_begin(
            pop,
            Some(dd.menu_id.as_str()),
            "",
            WidgetKind::Dropdown,
            dd.layer,
            true,
        );
        let row_sel = self.ui.theme.row_sel;
        let row_hover = self.ui.theme.row_hover;
        let accent = self.ui.theme.accent;
        let text_pri = self.ui.theme.text_pri;
        let text_sec = self.ui.theme.text_sec;
        let scroll_trk = self.ui.theme.scroll_trk;
        let scroll_thm = self.ui.theme.scroll_thm;
        let mx = self.ui.mouse_x;
        let my = self.ui.mouse_y;
        let mouse_in = self.ui.mouse_in;
        let scrollable = dd.total_count > dd.vis_count && dd.vis_count > 0;
        let sb_w = if scrollable { 6 * sc } else { 0 };
        let item_w = (pop.w - sc * 2 - sb_w).max(0);

        for i in 0..dd.vis_count {
            let abs_i = dd.scroll_idx + i;
            let ir = Rect::new(
                pop.x + sc,
                pop.y + dd.item_pad_y + (i as i32) * dd.item_h,
                item_w,
                dd.item_h,
            );
            if ir.y + ir.h > pop.y + pop.h - sc {
                break;
            }
            let ih = mouse_in && ir.contains(mx, my);
            let cur = abs_i as i32 == dd.cur_idx;
            let kb = abs_i as i32 == dd.kb_idx;
            if ih || kb {
                draw::rect(&mut self.canvas, ir, if kb { row_sel } else { row_hover });
            }
            if cur {
                draw::vline(&mut self.canvas, ir.x, ir.y, ir.h, accent, sc * 2);
            }
            let fg = if cur {
                accent
            } else if ih || kb {
                text_pri
            } else {
                text_sec
            };
            draw::text_clipped(
                &mut self.canvas,
                ir.x + dd.pad_x,
                ir.y + (ir.h - FONT_H * sc) / 2,
                (ir.w - dd.pad_x * 2).max(0),
                dd.opts[i].as_str(),
                fg,
            );
        }
        if scrollable {
            let sb_r = Rect::new(
                pop.x + pop.w - sc - 4 * sc,
                pop.y + dd.item_pad_y,
                3 * sc,
                (dd.vis_count as i32) * dd.item_h,
            );
            draw::scrollbar(
                &mut self.canvas,
                sb_r,
                dd.total_count.min(i32::MAX as usize) as i32,
                dd.vis_count as i32,
                dd.scroll_idx.min(i32::MAX as usize) as i32,
                scroll_trk,
                scroll_thm,
            );
        }
        self.canvas.clip = prev;
    }

    #[inline(never)]
    pub(crate) fn overlay_draw_deferred(&mut self) {
        while self.ui.overlay_rt.pop_rec_depth > 0 {
            self.popover_end_internal();
        }
        let pop_count = self.ui.overlay_rt.def_pop_count;
        for i in 0..pop_count {
            let p = self.ui.overlay_rt.def_pop[i];
            self.draw_deferred_popover(p);
        }

        let def_menu = core::mem::take(&mut self.ui.overlay_rt.def_menu);
        if let Some(m) = def_menu.first() {
            self.draw_deferred_menu(m);
        }
        self.ui.overlay_rt.def_menu = def_menu;

        let dd_count = self.ui.overlay_rt.def_dd_count;
        let def_dd = core::mem::take(&mut self.ui.overlay_rt.def_dd);
        for d in def_dd.iter().take(dd_count) {
            self.draw_deferred_dd(d);
        }
        self.ui.overlay_rt.def_dd = def_dd;

        let tt = self.ui.overlay_rt.def_tt;
        if tt.active && !(self.ui.modal_active && tt.base_layer == 0) {
            let prev = self.deferred_begin(
                tt.rect,
                Some(tt.tid.as_str()),
                tt.text.as_str(),
                WidgetKind::Tooltip,
                tt.layer,
                true,
            );
            let fg = self.ui.theme.text_pri;
            draw::text_clipped(
                &mut self.canvas,
                tt.rect.x + tt.pad_x,
                tt.rect.y + tt.pad_y,
                tt.rect.w - tt.pad_x * 2,
                tt.text.as_str(),
                fg,
            );
            self.canvas.clip = prev;
        }

        self.ui.prev_overlay_count = 0;
        for i in 0..self.ui.overlay_rt.cur_ov_count {
            if self.ui.prev_overlay_count >= UI_OVERLAY_STACK_MAX {
                break;
            }
            if self.ui.modal_active && self.ui.overlay_rt.cur_ov_base_layer[i] == 0 {
                continue;
            }
            let out_i = self.ui.prev_overlay_count;
            self.ui.prev_overlay_rects[out_i] = self.ui.overlay_rt.cur_ov_rects[i];
            self.ui.overlay_rt.prev_ov_layers[out_i] = self.ui.overlay_rt.cur_ov_layers[i];
            self.ui.overlay_rt.prev_ov_anchors[out_i] = self.ui.overlay_rt.cur_ov_anchors[i];
            self.ui.prev_overlay_count += 1;
        }
        if !self.ui.overlay_rt.dd_seen_this_frame {
            self.ui.overlay_rt.dd_close();
        }
        self.ui.overlay_rt.clear_deferred();
    }

    fn modal_begin_internal(&mut self, id: &str, title: &str, w: i32, h: i32) {
        if self.ui.stack.len() >= UI_MAX_STACK {
            self.ui.stack_overflow_depth += 1;
            return;
        }
        self.ui.modal_active = true;
        self.ui.modal_depth += 1;
        self.ui.overlay_hit_block = false;
        self.ui.overlay_rt.block_below_layer = 0;
        if self.ui.modal_input_stashed {
            self.ui.mouse_pressed = self.ui.stash_mouse_pressed;
            self.ui.mouse_pressed_mask = self.ui.stash_mouse_pressed_mask;
            self.ui.mouse_released_mask = self.ui.stash_mouse_released_mask;
            self.ui.has_key = self.ui.stash_has_key;
            self.ui.scroll_delta = self.ui.stash_scroll_delta;
            self.ui.scroll_delta_x = self.ui.stash_scroll_delta_x;
            self.ui.ime_commit = self.ui.core_rt.stash_ime_commit;
            self.ui.core_rt.stash_ime_commit.clear();
            self.ui.modal_input_stashed = false;
        }

        let meta = self.canvas_meta();
        let cw = meta.w;
        let ch = meta.h;
        let sc = meta.scale.max(1);

        self.with_canvas(|c| {
            if c.is_valid() {
                let w = c.w as usize;
                let h = c.h as usize;
                let stride = c.stride as usize;
                for y in 0..h {
                    let row_start = y * stride;
                    let row = &mut c.px[row_start..row_start + w];
                    for px in row.iter_mut() {
                        *px = 0xFF00_0000u32 | ((*px >> 1) & 0x007F_7F7Fu32);
                    }
                }
            }
        });

        let mut mw = self.sc_px(if w > 0 { w } else { 380 });
        let mut mh = self.sc_px(if h > 0 { h } else { 220 });
        let max_w = cw - self.sc_px(24);
        let max_h = ch - self.sc_px(24);
        if max_w > 0 && mw > max_w {
            mw = max_w;
        }
        if max_h > 0 && mh > max_h {
            mh = max_h;
        }
        mw = mw.max(1);
        mh = mh.max(1);
        let r = Rect::new(
            if cw > mw { (cw - mw) / 2 } else { 0 },
            if ch > mh { (ch - mh) / 2 } else { 0 },
            mw,
            mh,
        );

        let prev_clip = meta.clip;
        let panel_bg = self.ui.theme.panel_bg;
        let accent = self.ui.theme.accent;
        self.with_canvas(|c| {
            c.clip = Rect::new(0, 0, cw, ch);
            draw::rect(c, r, panel_bg);
            draw::rect_outline(c, r, accent, sc);
        });

        let nidx = self.add_node(id, title, WidgetKind::Modal, r, false);
        let nidx_i32 = nidx.map_or(-1, |i| i as i32);
        if let Some(i) = nidx {
            self.ui.nodes[i].parent_idx = -1;
            self.ui.nodes[i].layer = self.ui.modal_depth;
        }

        let pad = self.sc_px(12);
        let gap = self.sc_px(10);
        let mut top_y = r.y + pad;
        if !title.is_empty() {
            let hh = FONT_H * sc + self.sc_px(12);
            let hdr = Rect::new(r.x + sc, r.y + sc, r.w - sc * 2, hh);
            let bar_bg = self.ui.theme.bar_bg;
            let hairline = self.ui.theme.hairline;
            self.with_canvas(|c| {
                draw::rect(c, hdr, bar_bg);
                draw::hline(c, hdr.x, r.y + sc + hh, hdr.w, hairline, sc);
                draw::text_clipped(
                    c,
                    r.x + pad,
                    hdr.y + (hh - FONT_H * sc) / 2,
                    r.w - pad * 2,
                    title,
                    accent,
                );
            });
            top_y = r.y + sc + hh + gap;
        }
        if self.push_layout(r, pad, gap, LayoutDir::VBox, nidx_i32)
            && let Some(lay) = self.ui.cur_layout_mut()
        {
            lay.prev_clip = prev_clip;
            lay.cur_y = top_y;
        }
    }

    fn modal_end_internal(&mut self) {
        if self.ui.stack_overflow_depth > 0 {
            self.ui.stack_overflow_depth -= 1;
            return;
        }
        self.pop_layout();
        if self.ui.modal_depth > 0 {
            self.ui.modal_depth -= 1;
        }
    }

    #[inline]
    pub fn modal(
        &mut self,
        id: &str,
        title: &str,
        w: i32,
        h: i32,
        open: bool,
        body: impl FnOnce(&mut Self),
    ) -> ModalOutcome {
        if !open {
            return ModalOutcome {
                open: false,
                dismissed: false,
            };
        }
        self.modal_begin_internal(id, title, w, h);
        body(self);
        let dismissed = if self.ui.has_key
            && !self.ui.key_consumed
            && self.ui.key_sym == KEY_ESCAPE
        {
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
            if self.ui.modal_depth == 1 {
                self.ui.modal_active = false;
            }
            true
        } else {
            false
        };
        self.modal_end_internal();
        ModalOutcome {
            open: !dismissed,
            dismissed,
        }
    }

    fn popover_begin_internal(
        &mut self,
        id: &str,
        anchor: Rect,
        w: i32,
        h: i32,
        open: &mut bool,
    ) -> bool {
        if !*open
            || self.ui.stack.len() >= UI_MAX_STACK
            || self.ui.overlay_rt.pop_rec_depth >= POP_STACK_MAX
            || self.ui.overlay_depth < 0
            || (self.ui.overlay_depth as usize) >= UI_OVERLAY_STACK_MAX
        {
            return false;
        }
        let sc = self.scale();
        let w = self.sc_px(if w > 0 { w } else { 220 });
        let h = self.sc_px(if h > 0 { h } else { 140 });
        let r = self.anchor_popup_rect(anchor, w, h);
        let off_x = self.ui.overlay_rt.pop_off_x;
        let off_y = self.ui.overlay_rt.pop_off_y;
        let win_r = Rect::new(r.x.saturating_add(off_x), r.y.saturating_add(off_y), r.w, r.h);
        let anc_win_r = Rect::new(
            anchor.x.saturating_add(off_x),
            anchor.y.saturating_add(off_y),
            anchor.w,
            anchor.h,
        );
        let my_layer = self.layer() + 1;
        let n_prev_ov = self.ui.prev_overlay_count.min(UI_OVERLAY_STACK_MAX);
        let mut child_ov = false;
        let mut in_child_ov = false;
        let wmx = self.ui.mouse_x.saturating_add(off_x);
        let wmy = self.ui.mouse_y.saturating_add(off_y);
        for i in 0..n_prev_ov {
            if self.ui.overlay_rt.prev_ov_layers[i].max(1) > my_layer {
                child_ov = true;
                if self.ui.mouse_in && self.ui.prev_overlay_rects[i].contains(wmx, wmy) {
                    in_child_ov = true;
                }
            }
        }

        if self.ui.has_key && self.ui.key_sym == KEY_ESCAPE && !child_ov {
            *open = false;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
            return false;
        }
        let press = self.ui.mouse_pressed(BTN_LEFT) || self.ui.mouse_pressed(BTN_RIGHT);
        let in_pop = self.ui.mouse_in && r.contains(self.ui.mouse_x, self.ui.mouse_y);
        let in_anc = self.ui.mouse_in && anchor.contains(self.ui.mouse_x, self.ui.mouse_y);
        if press && !in_pop && !in_anc && !in_child_ov {
            *open = false;
            self.ui.overlay_hit_block = true;
            self.ui.overlay_rt.block_below(my_layer);
            self.ui.wants_redraw = true;
            return false;
        }

        let nid = self.ui.make_id(id);
        self.overlay_push_layer(nid.as_str(), r);
        let modal_d = self.ui.modal_depth;
        let cur_layer = self.layer();
        self.ui.overlay_rt.record_rect(win_r, anc_win_r, modal_d, cur_layer);
        if in_pop {
            self.ui.overlay_hit_block = true;
            self.ui.overlay_rt.block_below(cur_layer);
        }

        let pixels = if r.w > 0 && r.h > 0 {
            (r.w as usize).checked_mul(r.h as usize)
        } else {
            None
        };
        let redir = pixels.is_some_and(|n| {
            n <= POP_SCRATCH_MAX_PX
                && self.ui.overlay_rt.pop_arena_used + n <= POP_SCRATCH_MAX_PX
                && self.ui.overlay_rt.def_pop_count < POP_MAX_DEFERRED
        });

        let mut draw_r = r;
        let mut prev_clip = self.canvas_meta().clip;
        let rec_idx = self.ui.overlay_rt.pop_rec_depth;
        self.ui.overlay_rt.pop_rec_depth += 1;
        self.ui.overlay_rt.pop_rec[rec_idx] = PopRec::default();

        let panel_bg = self.ui.theme.panel_bg;
        let pill_bdr = self.ui.theme.pill_bdr;

        if redir {
            let n = pixels.unwrap_or(0);
            let off = self.ui.overlay_rt.pop_arena_used;
            let end = off + n;
            self.ui.overlay_rt.pop_arena_used = end;
            if self.ui.overlay_rt.pop_arena.len() < end {
                self.ui.overlay_rt.pop_arena.resize(end, 0);
            }
            let dp_idx = self.ui.overlay_rt.def_pop_count;
            self.ui.overlay_rt.def_pop_count += 1;
            self.ui.overlay_rt.def_pop[dp_idx] = DefPop {
                active: true,
                base_layer: self.ui.modal_depth,
                dst: win_r,
                arena_off: off,
                stride: r.w,
                shadow_sc: sc,
            };
            self.ui.overlay_rt.pop_rec[rec_idx] = PopRec {
                redirected: true,
                saved_ime_want: self.ui.ime_want_active,
                off_x: r.x,
                off_y: r.y,
                start_node: self.ui.nodes.len(),
                arena_off: off,
                canvas_meta: CanvasMeta {
                    w: r.w,
                    h: r.h,
                    stride: r.w,
                    scale: sc,
                    clip: Rect::new(0, 0, r.w, r.h),
                },
                saved_ime_rect: self.ui.ime_rect,
            };
            self.pop_shift_coords(-r.x, -r.y);
            draw_r = Rect::new(0, 0, r.w, r.h);
            prev_clip = draw_r;
            if self.ui.overlay_depth > 0 {
                let top = (self.ui.overlay_depth - 1) as usize;
                self.ui.overlay_stack[top] = draw_r;
            }
            self.overlay_set_public(nid.as_str(), win_r);
            self.with_canvas(|c| {
                draw::rect(c, draw_r, panel_bg);
                draw::rect_outline(c, draw_r, pill_bdr, sc);
            });
        } else {
            let cur_meta = self.canvas_meta();
            self.with_canvas(|c| c.clip = Rect::new(0, 0, cur_meta.w, cur_meta.h));
            self.draw_shadow_box(draw_r, panel_bg, pill_bdr);
        }

        let nidx = self.add_node(nid.as_str(), "", WidgetKind::Popover, draw_r, false);
        let nidx_i32 = nidx.map_or(-1, |i| i as i32);
        if let Some(i) = nidx {
            self.ui.nodes[i].parent_idx = -1;
            self.ui.nodes[i].layer = self.layer();
        }
        let pad = self.sc_px(8);
        let gap = self.sc_px(6);
        if self.push_layout(draw_r, pad, gap, LayoutDir::VBox, nidx_i32) {
            let inner = Rect::new(
                draw_r.x + sc,
                draw_r.y + sc,
                if draw_r.w > sc * 2 { draw_r.w - sc * 2 } else { 0 },
                if draw_r.h > sc * 2 { draw_r.h - sc * 2 } else { 0 },
            );
            let _ = self.clip(inner);
            let cur_clip = self.canvas_meta().clip;
            if let Some(lay) = self.ui.cur_layout_mut() {
                lay.clip = cur_clip;
                lay.prev_clip = prev_clip;
            }
        }
        true
    }

    fn popover_end_internal(&mut self) {
        self.pop_layout();
        if self.ui.overlay_rt.pop_rec_depth > 0 {
            self.ui.overlay_rt.pop_rec_depth -= 1;
            let rec = self.ui.overlay_rt.pop_rec[self.ui.overlay_rt.pop_rec_depth];
            if rec.redirected {
                for node in self.ui.nodes.iter_mut().skip(rec.start_node) {
                    node.rect.x = node.rect.x.saturating_add(rec.off_x);
                    node.rect.y = node.rect.y.saturating_add(rec.off_y);
                    node.clip.x = node.clip.x.saturating_add(rec.off_x);
                    node.clip.y = node.clip.y.saturating_add(rec.off_y);
                }
                if self.ui.ime_want_active
                    && (self.ui.ime_want_active != rec.saved_ime_want
                        || self.ui.ime_rect != rec.saved_ime_rect)
                {
                    self.ui.ime_rect.x = self.ui.ime_rect.x.saturating_add(rec.off_x);
                    self.ui.ime_rect.y = self.ui.ime_rect.y.saturating_add(rec.off_y);
                }
                self.pop_shift_coords(rec.off_x, rec.off_y);
            }
        }
        self.overlay_pop_layer();
    }

    #[inline]
    pub fn popover(
        &mut self,
        id: &str,
        anchor: Rect,
        w: i32,
        h: i32,
        mut open: bool,
        body: impl FnOnce(&mut Self),
    ) -> crate::types::PopoverOutcome {
        let was_open = open;
        if self.popover_begin_internal(id, anchor, w, h, &mut open) {
            body(self);
            self.popover_end_internal();
        }
        crate::types::PopoverOutcome {
            open,
            dismissed: was_open && !open,
        }
    }

    fn popup_poll_list_key(&mut self, allow_act: bool) -> i32 {
        if !self.ui.has_key {
            return 0;
        }
        let sym = self.ui.key_sym;
        let a = if sym == KEY_ESCAPE {
            3
        } else if sym == KEY_DOWN {
            1
        } else if sym == KEY_UP {
            -1
        } else if allow_act && (is_enter_key(sym) || sym == KEY_SPACE) {
            2
        } else {
            0
        };
        if a != 0 {
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
        }
        a
    }

    fn context_menu_begin_internal(
        &mut self,
        id: &str,
        open: &mut bool,
        ax: &mut i32,
        ay: &mut i32,
        w: i32,
    ) -> bool {
        let nid = self.ui.make_id(id);
        let same = self.ui.overlay_rt.ctx.has_state
            && self.ui.overlay_rt.ctx.state_id == nid;
        if !*open {
            if same {
                self.ui.overlay_rt.ctx.has_state = false;
                self.ui.overlay_rt.ctx.kb_idx = -1;
            }
            return false;
        }
        if self.ui.overlay_depth < 0 || (self.ui.overlay_depth as usize) >= UI_OVERLAY_STACK_MAX {
            return false;
        }

        let mut fresh = !same;
        let cur_ax = *ax;
        let cur_ay = *ay;
        let w = self.sc_px(if w > 0 { w } else { 180 });
        if self.ui.has_key && self.ui.key_sym == KEY_ESCAPE {
            *open = false;
            self.ui.overlay_rt.ctx.has_state = false;
            self.ui.overlay_rt.ctx.kb_idx = -1;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
            return false;
        }

        let in_last = !fresh
            && self.ui.mouse_in
            && self
                .ui
                .overlay_rt
                .ctx
                .last_rect
                .contains(self.ui.mouse_x, self.ui.mouse_y);
        let lp = self.ui.mouse_pressed(BTN_LEFT);
        let rp = self.ui.mouse_pressed(BTN_RIGHT);
        if !fresh && (lp || rp) && !in_last {
            if !(rp
                && (cur_ax != self.ui.overlay_rt.ctx.orig_ax
                    || cur_ay != self.ui.overlay_rt.ctx.orig_ay))
            {
                *open = false;
                self.ui.overlay_rt.ctx.has_state = false;
                self.ui.overlay_rt.ctx.kb_idx = -1;
                self.ui.overlay_hit_block = true;
                let my_layer = self.layer() + 1;
                self.ui.overlay_rt.block_below(my_layer);
                self.ui.wants_redraw = true;
                return false;
            }
            fresh = true;
        }

        if fresh {
            self.ui.set_focus_id("");
            self.ui.overlay_rt.ctx.kb_idx = -1;
            self.ui.overlay_rt.ctx.last_item_count = 0;
            self.ui.overlay_rt.ctx.last_rect = Rect::new(cur_ax, cur_ay, w, 0);
        }
        let allow_act = self.ui.overlay_rt.ctx.kb_idx >= 0
            && (self.ui.overlay_rt.ctx.kb_idx as usize) < self.ui.overlay_rt.ctx.last_item_count;
        let ka = if !fresh {
            self.popup_poll_list_key(allow_act)
        } else {
            0
        };
        let last_rect = self.ui.overlay_rt.ctx.last_rect;
        {
            let ctx = &mut self.ui.overlay_rt.ctx;
            ctx.kb_move = if ka == 1 || ka == -1 { ka } else { 0 };
            ctx.kb_activate = ka == 2;
            ctx.active = true;
            ctx.fresh = fresh;
            ctx.dismissed_by_item = false;
            ctx.orig_ax = cur_ax;
            ctx.orig_ay = cur_ay;
            ctx.w = w;
            ctx.cur_y = 0;
            ctx.items.clear();
            ctx.cur_id = nid;
        }

        self.overlay_push_layer(
            nid.as_str(),
            if fresh {
                Rect::new(cur_ax, cur_ay, w, 0)
            } else {
                last_rect
            },
        );
        if in_last || fresh {
            self.ui.overlay_hit_block = true;
            let cur_layer = self.layer();
            self.ui.overlay_rt.block_below(cur_layer);
        }
        true
    }

    pub fn context_menu_item(
        &mut self,
        label: &str,
        shortcut: Option<&str>,
        disabled: bool,
    ) -> bool {
        if !self.ui.overlay_rt.ctx.active
            || self.ui.overlay_rt.ctx.dismissed_by_item
            || self.ui.overlay_rt.ctx.items.len() >= MENU_MAX_ITEMS
        {
            return false;
        }
        let sc = self.scale();
        let pad_y = self.sc_px(4);
        let ih = FONT_H * sc + self.sc_px(8);
        let idx = self.ui.overlay_rt.ctx.items.len();
        let y_off = self.ui.overlay_rt.ctx.cur_y;
        self.ui.overlay_rt.ctx.items.push(MenuItemBuf {
            label: LabelStr::from_str_trunc(label),
            shortcut: shortcut.map_or(ShortcutStr::new(), ShortcutStr::from_str_trunc),
            y_off,
            h: ih,
            disabled,
            is_sep: false,
        });
        self.ui.overlay_rt.ctx.cur_y += ih;

        let last_r = self.ui.overlay_rt.ctx.last_rect;
        let ir = Rect::new(last_r.x + sc, last_r.y + pad_y + y_off, last_r.w - sc * 2, ih);
        let hov = !self.ui.overlay_rt.ctx.fresh
            && !disabled
            && self.ui.mouse_in
            && ir.contains(self.ui.mouse_x, self.ui.mouse_y);
        if hov {
            self.ui.cursor = Cursor::Pointer;
            self.ui.overlay_rt.ctx.kb_idx = idx as i32;
        }
        if !disabled
            && ((hov && self.ui.mouse_pressed(BTN_LEFT))
                || (self.ui.overlay_rt.ctx.kb_activate
                    && self.ui.overlay_rt.ctx.kb_idx == idx as i32))
        {
            self.ui.overlay_rt.ctx.has_state = false;
            self.ui.overlay_rt.ctx.kb_idx = -1;
            self.ui.overlay_rt.ctx.dismissed_by_item = true;
            self.ui.overlay_hit_block = true;
            let cur_layer = self.layer();
            self.ui.overlay_rt.block_below(cur_layer);
            self.ui.wants_redraw = true;
            return true;
        }
        false
    }

    pub fn context_menu_sep(&mut self) {
        if !self.ui.overlay_rt.ctx.active
            || self.ui.overlay_rt.ctx.dismissed_by_item
            || self.ui.overlay_rt.ctx.items.len() >= MENU_MAX_ITEMS
        {
            return;
        }
        let sh = self.sc_px(9);
        let y_off = self.ui.overlay_rt.ctx.cur_y;
        self.ui.overlay_rt.ctx.items.push(MenuItemBuf {
            label: LabelStr::new(),
            shortcut: ShortcutStr::new(),
            y_off,
            h: sh,
            disabled: true,
            is_sep: true,
        });
        self.ui.overlay_rt.ctx.cur_y += sh;
    }

    fn context_menu_end_internal(&mut self, open: &mut bool) {
        if !self.ui.overlay_rt.ctx.active {
            return;
        }
        self.ui.overlay_rt.ctx.active = false;
        if self.ui.overlay_rt.ctx.dismissed_by_item {
            *open = false;
            self.overlay_pop_layer();
            return;
        }

        let sc = self.scale();
        let pad_x = self.sc_px(10);
        let pad_y = self.sc_px(4);
        let n = self.ui.overlay_rt.ctx.items.len();
        if self.ui.overlay_rt.ctx.kb_move != 0 && n > 0 {
            let n_i32 = n as i32;
            let kb_move = self.ui.overlay_rt.ctx.kb_move;
            let mut cur = if self.ui.overlay_rt.ctx.kb_idx < 0
                || self.ui.overlay_rt.ctx.kb_idx >= n_i32
            {
                if kb_move > 0 { -1 } else { n_i32 }
            } else {
                self.ui.overlay_rt.ctx.kb_idx
            };
            let mut next = -1;
            for _ in 0..n {
                cur = (cur + kb_move + n_i32) % n_i32;
                let it = &self.ui.overlay_rt.ctx.items[cur as usize];
                if !it.is_sep && !it.disabled {
                    next = cur;
                    break;
                }
            }
            self.ui.overlay_rt.ctx.kb_idx = next;
        }

        let orig_ax = self.ui.overlay_rt.ctx.orig_ax;
        let orig_ay = self.ui.overlay_rt.ctx.orig_ay;
        let w = self.ui.overlay_rt.ctx.w;
        let cur_y = self.ui.overlay_rt.ctx.cur_y;
        let r = self.clamp_to_viewport(orig_ax, orig_ay, w, pad_y * 2 + cur_y);
        let win_r = Rect::new(
            r.x.saturating_add(self.ui.overlay_rt.pop_off_x),
            r.y.saturating_add(self.ui.overlay_rt.pop_off_y),
            r.w,
            r.h,
        );
        let cur_id = self.ui.overlay_rt.ctx.cur_id;
        let kb_idx = self.ui.overlay_rt.ctx.kb_idx;
        {
            let ctx = &mut self.ui.overlay_rt.ctx;
            ctx.last_rect = r;
            ctx.last_item_count = n;
            ctx.has_state = true;
            ctx.state_id = cur_id;
        }
        if self.ui.overlay_depth > 0 && (self.ui.overlay_depth as usize) <= UI_OVERLAY_STACK_MAX {
            self.ui.overlay_stack[(self.ui.overlay_depth - 1) as usize] = r;
        }
        self.overlay_set_public(cur_id.as_str(), r);
        let modal_d = self.ui.modal_depth;
        let layer = self.layer();
        self.ui.overlay_rt.record_rect(win_r, Rect::ZERO, modal_d, layer);
        if self.ui.mouse_in && r.contains(self.ui.mouse_x, self.ui.mouse_y) {
            self.ui.overlay_hit_block = true;
            self.ui.overlay_rt.block_below(layer);
        }

        let mouse_in = self.ui.mouse_in;
        let mx = self.ui.mouse_x;
        let my = self.ui.mouse_y;
        let mut hover_item = false;
        {
            let rt = &mut self.ui.overlay_rt;
            if rt.def_menu.is_empty() {
                rt.def_menu.push(DefMenu::default());
            }
            let dm = &mut rt.def_menu[0];
            dm.active = true;
            dm.id = cur_id;
            dm.rect = win_r;
            dm.base_layer = modal_d;
            dm.layer = layer;
            dm.pad_x = pad_x;
            dm.pad_y = pad_y;
            dm.kb_idx = kb_idx;
            dm.items.clear();
            dm.items.extend_from_slice(&rt.ctx.items);
            if mouse_in {
                for it in &rt.ctx.items {
                    if !it.is_sep
                        && !it.disabled
                        && Rect::new(r.x + sc, r.y + pad_y + it.y_off, r.w - sc * 2, it.h)
                            .contains(mx, my)
                    {
                        hover_item = true;
                        break;
                    }
                }
            }
        }
        if hover_item {
            self.ui.cursor = Cursor::Pointer;
        }
        self.overlay_pop_layer();
    }

    #[inline]
    pub fn context_menu(
        &mut self,
        id: &str,
        mut state: crate::types::MenuState,
        w: i32,
        body: impl FnOnce(&mut Self),
    ) -> crate::types::MenuState {
        if self.context_menu_begin_internal(id, &mut state.open, &mut state.ax, &mut state.ay, w) {
            body(self);
            self.context_menu_end_internal(&mut state.open);
        }
        state
    }

    pub fn dropdown(
        &mut self,
        id: &str,
        label: &str,
        options: &[&str],
        idx: &mut usize,
    ) -> bool {
        if options.is_empty() {
            return false;
        }
        let count = options.len();
        if *idx >= count {
            *idx = count - 1;
        }
        let old_idx = *idx;
        let sc = self.scale();
        let px = self.sc_px(10);
        let mut max_ow = 0;
        for &opt in options {
            let ow = font::text_width(opt, sc);
            if ow > max_ow {
                max_ow = ow;
            }
        }
        let (_row, box_r) = self.alloc_labeled_ctrl(
            label,
            max_ow + FONT_W * sc * 3 + px * 2,
            FONT_H * sc + self.sc_px(8),
        );

        let nidx = self.add_node(id, label, WidgetKind::Dropdown, box_r, true);
        let nid = nidx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);
        let clip_vis = !box_r.intersect(self.canvas_meta().clip).is_empty();
        let mut is_open = self.ui.overlay_rt.dd_is_open(nid.as_str());
        if is_open && !clip_vis {
            self.ui.overlay_rt.dd_close();
            is_open = false;
        }

        let ipy = self.sc_px(4);
        let ih = FONT_H * sc + self.sc_px(8);
        let avail_h = (self.canvas.h - self.sc_px(8)).max(ih + ipy * 2);
        let max_fit = (((avail_h - ipy * 2).max(ih)) / ih).max(1) as usize;
        let vis_rows = count.min(DD_MAX_ROWS).min(DD_VISIBLE_MAX).min(max_fit);

        let hov = self.hit_visible(box_r);
        let mut foc = self.ui.is_focused(nid.as_str());
        let mut changed = false;
        let mut just_opened = false;
        let parent_layer = self.layer();

        if hov {
            self.ui.cursor = Cursor::Pointer;
            if self.ui.mouse_pressed(BTN_LEFT) {
                self.ui.set_focus_id(nid.as_str());
                foc = true;
                self.ui.wants_redraw = true;
                if is_open {
                    self.ui.overlay_rt.dd_close();
                    is_open = false;
                    self.ui.overlay_hit_block = true;
                    self.ui.overlay_rt.block_below(parent_layer + 1);
                } else {
                    self.ui.overlay_rt.dd_open(nid.as_str(), *idx, vis_rows, count);
                    is_open = true;
                    just_opened = true;
                }
            }
        }
        if foc
            && !is_open
            && clip_vis
            && self.ui.has_key
            && (is_enter_key(self.ui.key_sym)
                || self.ui.key_sym == KEY_SPACE
                || self.ui.key_sym == KEY_DOWN
                || self.ui.key_sym == KEY_UP)
        {
            self.ui.overlay_rt.dd_open(nid.as_str(), *idx, vis_rows, count);
            is_open = true;
            just_opened = true;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
            self.ui.wants_redraw = true;
        }

        let cur = options[*idx];
        let bg = if hov || is_open {
            self.ui.theme.pill_hover
        } else {
            self.ui.theme.pill_bg
        };
        let bdr = if foc || is_open {
            self.ui.theme.accent
        } else {
            self.ui.theme.pill_bdr
        };
        let text_sec = self.ui.theme.text_sec;
        let text_pri = self.ui.theme.text_pri;
        let bty = box_r.y + (box_r.h - FONT_H * sc) / 2;
        let cx = box_r.x + box_r.w - px - FONT_W * sc;
        let ow = cx - (box_r.x + px) - FONT_W * sc;
        let cur_tw = font::text_width(cur, sc);
        let arrow = if is_open { "^" } else { "v" };
        self.with_canvas(|c| {
            draw::rect(c, box_r, bg);
            draw::rect_outline(c, box_r, bdr, sc);
            draw::text(c, cx, bty, arrow, text_sec);
            if ow > 0 {
                draw::text_clipped(c, box_r.x + px, bty, ow, cur, text_pri);
            }
        });

        if is_open {
            let ph64 = (ipy as i64) * 2 + (vis_rows as i64) * (ih as i64);
            let ph = ph64.min((i32::MAX / 2) as i64) as i32;
            let pop = self.anchor_popup_rect(box_r, box_r.w, ph);
            let actual_vis = ((((pop.h - ipy * 2).max(ih)) / ih).max(1) as usize)
                .min(vis_rows)
                .min(count);
            let max_scroll = count.saturating_sub(actual_vis);
            let in_pop = self.ui.mouse_in && pop.contains(self.ui.mouse_x, self.ui.mouse_y);
            let in_btn = self.ui.mouse_in && box_r.contains(self.ui.mouse_x, self.ui.mouse_y);
            let lp = self.ui.mouse_pressed(BTN_LEFT);
            let rp = self.ui.mouse_pressed(BTN_RIGHT);

            if self.ui.overlay_rt.dd_kb_idx < 0 {
                self.ui.overlay_rt.dd_kb_idx = 0;
            }
            if self.ui.overlay_rt.dd_kb_idx >= count as i32 {
                self.ui.overlay_rt.dd_kb_idx = (count as i32) - 1;
            }
            if self.ui.overlay_rt.dd_scroll_idx > max_scroll {
                self.ui.overlay_rt.dd_scroll_idx = max_scroll;
            }

            let mut dismissed = false;
            if !just_opened && self.ui.has_key {
                let sym = self.ui.key_sym;
                let mut kb = self.ui.overlay_rt.dd_kb_idx as usize;
                let mut key_used = true;
                if sym == KEY_ESCAPE {
                    self.ui.overlay_rt.dd_close();
                    is_open = false;
                    dismissed = true;
                } else if sym == KEY_DOWN {
                    kb = (kb + 1) % count;
                } else if sym == KEY_UP {
                    kb = (kb + count - 1) % count;
                } else if sym == KEY_PAGE_DOWN {
                    kb = (kb + actual_vis).min(count - 1);
                } else if sym == KEY_PAGE_UP {
                    kb = kb.saturating_sub(actual_vis);
                } else if sym == KEY_HOME {
                    kb = 0;
                } else if sym == KEY_END {
                    kb = count - 1;
                } else if is_enter_key(sym) || sym == KEY_SPACE {
                    *idx = kb;
                    changed = *idx != old_idx;
                    self.ui.overlay_rt.dd_close();
                    is_open = false;
                    dismissed = true;
                } else {
                    key_used = false;
                }
                if key_used {
                    self.ui.has_key = false;
                    self.ui.key_consumed = true;
                    self.ui.wants_redraw = true;
                    if is_open {
                        self.ui.overlay_rt.dd_kb_idx = kb as i32;
                        let mut sc_i = self.ui.overlay_rt.dd_scroll_idx;
                        if kb < sc_i {
                            sc_i = kb;
                        } else if kb >= sc_i + actual_vis {
                            sc_i = kb + 1 - actual_vis;
                        }
                        self.ui.overlay_rt.dd_scroll_idx = sc_i.min(max_scroll);
                    }
                }
            }

            if is_open && !dismissed && !just_opened && (lp || rp) && !in_pop && !in_btn {
                self.ui.overlay_rt.dd_close();
                is_open = false;
                self.ui.overlay_hit_block = true;
                self.ui.overlay_rt.block_below(parent_layer + 1);
                self.ui.wants_redraw = true;
            }

            if is_open && in_pop && self.ui.scroll_delta != 0.0 && self.ui.scroll_delta.is_finite() {
                if max_scroll > 0 {
                    let d = self.ui.scroll_delta.clamp(-1e4, 1e4);
                    let mut step = (d * 2.0).round() as isize;
                    if step == 0 {
                        step = if d > 0.0 { 1 } else { -1 };
                    }
                    let ns = (self.ui.overlay_rt.dd_scroll_idx as isize + step)
                        .clamp(0, max_scroll as isize) as usize;
                    self.ui.overlay_rt.dd_scroll_idx = ns;
                }
                self.ui.scroll_delta = 0.0;
                self.ui.wants_redraw = true;
            }

            if is_open {
                let sc_i = self.ui.overlay_rt.dd_scroll_idx;
                let scrollable = count > actual_vis;
                let sb_w = if scrollable { 6 * sc } else { 0 };
                let item_w = (pop.w - sc * 2 - sb_w).max(0);
                for i in 0..actual_vis {
                    let ir = Rect::new(
                        pop.x + sc,
                        pop.y + ipy + (i as i32) * ih,
                        item_w,
                        ih,
                    );
                    if ir.y + ir.h > pop.y + pop.h - sc {
                        break;
                    }
                    if self.ui.mouse_in && ir.contains(self.ui.mouse_x, self.ui.mouse_y) {
                        self.ui.cursor = Cursor::Pointer;
                        let abs_i = sc_i + i;
                        self.ui.overlay_rt.dd_kb_idx = abs_i as i32;
                        if !just_opened && lp {
                            *idx = abs_i;
                            changed = *idx != old_idx;
                            self.ui.overlay_rt.dd_close();
                            is_open = false;
                            self.ui.overlay_hit_block = true;
                            self.ui.overlay_rt.block_below(parent_layer + 1);
                            self.ui.wants_redraw = true;
                        }
                        break;
                    }
                }
            }

            if is_open {
                self.ui.overlay_rt.dd_seen_this_frame = true;
                let mid = crate::ui::scroll::make_suffixed_id(nid.as_str(), "_menu");
                let pushed = self.ui.overlay_depth >= 0
                    && (self.ui.overlay_depth as usize) < UI_OVERLAY_STACK_MAX;
                if pushed {
                    self.overlay_push_layer(mid.as_str(), pop);
                }
                let cur_layer = self.layer();
                if in_pop {
                    self.ui.overlay_hit_block = true;
                    self.ui.overlay_rt.block_below(cur_layer);
                }
                let off_x = self.ui.overlay_rt.pop_off_x;
                let off_y = self.ui.overlay_rt.pop_off_y;
                let wp = Rect::new(
                    pop.x.saturating_add(off_x),
                    pop.y.saturating_add(off_y),
                    pop.w,
                    pop.h,
                );
                let box_wp = Rect::new(
                    box_r.x.saturating_add(off_x),
                    box_r.y.saturating_add(off_y),
                    box_r.w,
                    box_r.h,
                );
                let modal_d = self.ui.modal_depth;
                let kb_idx = self.ui.overlay_rt.dd_kb_idx;
                let sc_i = self.ui.overlay_rt.dd_scroll_idx;
                {
                    let rt = &mut self.ui.overlay_rt;
                    rt.record_rect(wp, box_wp, modal_d, cur_layer);

                    if rt.def_dd_count < DD_MAX_DEFERRED {
                        let slot = rt.def_dd_count;
                        rt.def_dd_count += 1;
                        if rt.def_dd.len() <= slot {
                            rt.def_dd.push(DefDd::default());
                        }
                        let dd = &mut rt.def_dd[slot];
                        dd.active = true;
                        dd.menu_id = mid;
                        dd.pop = wp;
                        dd.base_layer = modal_d;
                        dd.layer = cur_layer;
                        dd.pad_x = px;
                        dd.item_pad_y = ipy;
                        dd.item_h = ih;
                        dd.cur_idx = *idx as i32;
                        dd.kb_idx = kb_idx;
                        dd.scroll_idx = sc_i;
                        dd.total_count = count;
                        dd.vis_count = actual_vis;
                        for (dst, &src) in dd.opts[..actual_vis]
                            .iter_mut()
                            .zip(&options[sc_i..sc_i + actual_vis])
                        {
                            dst.set(src);
                        }
                    }
                }
                if pushed {
                    self.overlay_pop_layer();
                }
            }
        }

        if let Some(i) = nidx {
            let cur_val = options[*idx];
            self.ui.nodes[i].hovered = hov;
            self.ui.nodes[i].focused = foc;
            self.ui.nodes[i].active = is_open || changed;
            self.ui.nodes[i].clipped_label = ow > 0 && cur_tw > ow;
            self.ui.nodes[i].value.set(cur_val);
        }
        changed
    }

    pub fn tooltip(&mut self, target: Rect, text: &str) {
        if text.is_empty() {
            return;
        }
        let hov = self.hit_visible(target);
        if !hov {
            if self.ui.tooltip_id.is_empty() {
                return;
            }
            if self.ui.overlay_rt.tt_last_valid && self.ui.overlay_rt.tt_last_target != target {
                return;
            }
        }

        let h = fnv1a(text.as_bytes())
            ^ (target.w as u32).wrapping_mul(2654435761)
            ^ (target.h as u32).wrapping_mul(2246822519);
        let mut tid = IdStr::new();
        let _ = write!(&mut tid, "tt:{},{}:{:08x}", target.x, target.y, h);

        if !hov {
            if self.ui.tooltip_id == tid {
                self.ui.tooltip_id.clear();
                self.ui.tooltip_hover_ms = 0;
            }
            return;
        }
        if self.ui.tooltip_id != tid {
            self.ui.tooltip_id = tid;
            self.ui.tooltip_hover_ms = self.ui.now_ms;
            self.ui.tooltip_x = self.ui.mouse_x;
            self.ui.tooltip_y = self.ui.mouse_y;
            self.ui.overlay_rt.tt_last_valid = true;
            self.ui.overlay_rt.tt_last_target = target;
            self.ui.schedule_timer(TOOLTIP_DELAY_MS as i32);
            return;
        }
        let elapsed = self.ui.now_ms.saturating_sub(self.ui.tooltip_hover_ms);
        if elapsed < TOOLTIP_DELAY_MS {
            self.ui.tooltip_x = self.ui.mouse_x;
            self.ui.tooltip_y = self.ui.mouse_y;
            let rem = (TOOLTIP_DELAY_MS - elapsed).clamp(1, i32::MAX as i64) as i32;
            self.ui.schedule_timer(rem);
            return;
        }

        let sc = self.scale();
        let px = self.sc_px(8);
        let py = self.sc_px(4);
        let w = font::text_width(text, sc) + px * 2;
        let bh = FONT_H * sc + py * 2;
        let tx = self.ui.tooltip_x + self.sc_px(10);
        let ty = self.ui.tooltip_y + self.sc_px(18);
        let mut r = self.clamp_to_viewport(tx, ty, w, bh);
        if r.y <= self.ui.tooltip_y && self.ui.tooltip_y < r.y + r.h {
            r = self.clamp_to_viewport(tx, self.ui.tooltip_y - r.h - self.sc_px(8), w, bh);
        }
        self.ui.overlay_rt.def_tt = DefTt {
            active: true,
            tid,
            text: TooltipStr::from_str_trunc(text),
            rect: Rect::new(
                r.x.saturating_add(self.ui.overlay_rt.pop_off_x),
                r.y.saturating_add(self.ui.overlay_rt.pop_off_y),
                r.w,
                r.h,
            ),
            pad_x: px,
            pad_y: py,
            base_layer: self.ui.modal_depth,
            layer: self.layer() + 1,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Ui;

    #[test]
    fn overlay_layer_stack_bounded() {
        let mut ui = Ui::new();
        let mut px = vec![0u32; 128 * 128];
        let mut f = ui.begin(Canvas::new(&mut px, 128, 128, 128, 1), 0);
        for i in 0..8 {
            f.overlay_push_layer("ov", Rect::new(i, i, 20, 20));
        }
        assert_eq!(f.ui.overlay_depth as usize, UI_OVERLAY_STACK_MAX);
        for _ in 0..8 {
            f.overlay_pop_layer();
        }
        assert_eq!(f.ui.overlay_depth, 0);
        assert!(f.ui.overlay_id.is_empty());
    }

    #[test]
    fn modal_dims_pixels_and_restores_stashed_inputs() {
        let mut ui = Ui::new();
        ui.prev_modal_active = true;
        ui.mouse_button(50, 50, crate::types::BTN_LEFT, true);
        ui.key(crate::types::KEY_RETURN, 0, "\r");
        ui.scroll_xy(-1.5, 2.5);

        let mut px = vec![0xFF80_4020u32; 100 * 100];
        {
            let mut f = ui.begin(Canvas::new(&mut px, 100, 100, 100, 1), 10);
            assert!(f.ui.modal_input_stashed);
            assert!(!f.ui.mouse_pressed);
            assert!(!f.ui.has_key);
            assert_eq!(f.ui.scroll_delta, 0.0);
            assert_eq!(f.ui.scroll_delta_x, 0.0);

            f.with_canvas(|c| c.px.fill(0xFF80_4020));
            f.modal("m1", "Title", 60, 40, true, |f| {
                assert!(f.ui.modal_active);
                assert_eq!(f.ui.modal_depth, 1);
                assert!(!f.ui.modal_input_stashed);
                assert!(f.ui.mouse_pressed);
                assert!(f.ui.has_key);
                assert_eq!(f.ui.scroll_delta, 2.5);
                assert_eq!(f.ui.scroll_delta_x, -1.5);
                assert_eq!(f.ui.mouse_pressed_mask, 1);
            });
            assert_eq!(f.ui.modal_depth, 0);
        }
        assert_eq!(px[0], 0xFF40_2010u32);
    }

    #[test]
    fn popover_redirect_reuses_arena_and_blits() {
        let mut ui = Ui::new();
        let mut px = vec![0xFF10_1010u32; 200 * 200];
        let mut open = true;
        let anchor = Rect::new(10, 10, 40, 20);

        {
            let mut f = ui.begin(Canvas::new(&mut px, 200, 200, 200, 1), 0);
            let res = f.popover("p1", anchor, 50, 40, open, |f| {
                assert!(f.ui.overlay_rt.has_active_redirect());
                f.with_canvas(|c| {
                    c.px.fill(0xFFAA_BBCC);
                });
            });
            assert!(res.open);
            open = res.open;
            assert!(!f.ui.overlay_rt.has_active_redirect());
            f.end();
        }
        let pop_r = anchor_popup_rect_geom(200, 200, 1, 0, 0, anchor, 50, 40);
        assert_eq!(px[(pop_r.y as usize) * 200 + (pop_r.x as usize)], 0xFFAA_BBCC);
        let cap_after_frame1 = ui.overlay_rt.pop_arena.capacity();
        assert!(cap_after_frame1 >= 50 * 40);

        px.fill(0xFF10_1010);
        {
            let mut f = ui.begin(Canvas::new(&mut px, 200, 200, 200, 1), 16);
            assert!(f.popover("p1", anchor, 50, 40, open, |_f| {}).open);
            f.end();
        }
        assert_eq!(ui.overlay_rt.pop_arena.capacity(), cap_after_frame1);
    }

    #[test]
    fn dropdown_supports_arbitrary_option_count() {
        let mut ui = Ui::new();
        let mut px = vec![0u32; 200 * 200];
        let opts = ["opt"; 80];
        let mut idx = 75usize;
        let mut f = ui.begin(Canvas::new(&mut px, 200, 200, 200, 1), 0);
        let _ = f.dropdown("dd", "Pick", &opts, &mut idx);
        assert_eq!(idx, 75);
        idx = 120;
        let _ = f.dropdown("dd2", "Pick", &opts, &mut idx);
        assert_eq!(idx, 79);
    }

    #[test]
    fn anchor_and_viewport_clamping_stay_in_bounds() {
        let r = anchor_popup_rect_geom(100, 100, 1, 0, 0, Rect::new(80, 80, 15, 15), 60, 40);
        assert!(r.x >= 4 && r.x + r.w <= 96);
        assert!(r.y >= 4 && r.y + r.h <= 96);
    }

    #[test]
    fn overlay_geom_extreme_coords_no_overflow() {
        let r1 = clamp_to_viewport_geom(200, 200, 1, 0, 0, i32::MAX, i32::MAX, 60, 40);
        assert!(r1.x >= 0 && r1.y >= 0 && r1.w == 60 && r1.h == 40);

        let r2 = clamp_to_viewport_geom(200, 200, 1, i32::MIN, i32::MIN, 10, 10, 60, 40);
        assert!(r2.w == 60 && r2.h == 40);

        let r3 = anchor_popup_rect_geom(
            200,
            200,
            1,
            0,
            0,
            Rect::new(i32::MAX, i32::MAX, 20, 20),
            60,
            40,
        );
        assert!(r3.x >= 4 && r3.x + r3.w <= 196);
        assert!(r3.y >= 4 && r3.y + r3.h <= 196);

        let r4 = anchor_popup_rect_geom(
            200,
            200,
            1,
            0,
            0,
            Rect::new(i32::MIN, i32::MIN, 20, 20),
            60,
            40,
        );
        assert!(r4.x >= 4 && r4.x + r4.w <= 196);
        assert!(r4.y >= 4 && r4.y + r4.h <= 196);
    }

    #[test]
    fn nested_popover_stack_capped_and_clean() {
        fn nest(f: &mut UiFrame<'_, '_>, anchor: Rect, opens: &mut [bool]) -> usize {
            let Some((first, rest)) = opens.split_first_mut() else {
                return 0;
            };
            let mut inner = 0usize;
            let res = f.popover("p", anchor, 60, 40, *first, |f| {
                inner = 1 + nest(f, anchor, rest);
            });
            *first = res.open;
            if res.open { inner } else { 0 }
        }

        let mut ui = Ui::new();
        let mut px = vec![0u32; 300 * 300];
        let mut opens = [true; POP_STACK_MAX + 2];
        let anchor = Rect::new(5, 5, 20, 10);
        let mut f = ui.begin(Canvas::new(&mut px, 300, 300, 300, 1), 0);
        let depth = nest(&mut f, anchor, &mut opens);
        assert_eq!(depth, POP_STACK_MAX);
        assert_eq!(f.ui.overlay_rt.pop_rec_depth, 0);
        f.end();
        assert_eq!(ui.overlay_rt.pop_rec_depth, 0);
        assert_eq!(ui.overlay_depth, 0);
        assert_eq!(ui.prev_overlay_count, POP_STACK_MAX);
    }

    #[test]
    fn context_menu_keyboard_skips_sep_and_disabled() {
        let mut ui = Ui::new();
        let mut px = vec![0u32; 200 * 200];
        let mut menu = crate::types::MenuState {
            open: true,
            ax: 20,
            ay: 20,
        };

        {
            let mut f = ui.begin(Canvas::new(&mut px, 200, 200, 200, 1), 0);
            menu = f.context_menu("cm", menu, 120, |f| {
                assert!(!f.context_menu_item("Disabled", None, true));
                f.context_menu_sep();
                assert!(!f.context_menu_item("Action", Some("Ctrl+A"), false));
            });
            f.end();
        }
        assert!(menu.open);

        {
            let mut f = ui.begin(Canvas::new(&mut px, 200, 200, 200, 1), 16);
            f.ui.has_key = true;
            f.ui.key_sym = KEY_DOWN;
            menu = f.context_menu("cm", menu, 120, |f| {
                assert!(!f.context_menu_item("Disabled", None, true));
                f.context_menu_sep();
                assert!(!f.context_menu_item("Action", Some("Ctrl+A"), false));
            });
            assert!(menu.open);
            assert_eq!(f.ui.overlay_rt.ctx.kb_idx, 2);
            f.end();
        }

        {
            let mut f = ui.begin(Canvas::new(&mut px, 200, 200, 200, 1), 32);
            f.ui.has_key = true;
            f.ui.key_sym = crate::types::KEY_RETURN;
            menu = f.context_menu("cm", menu, 120, |f| {
                assert!(!f.context_menu_item("Disabled", None, true));
                f.context_menu_sep();
                assert!(f.context_menu_item("Action", Some("Ctrl+A"), false));
            });
            f.end();
        }
        assert!(!menu.open);
    }
}
