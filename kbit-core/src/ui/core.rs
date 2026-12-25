use crate::draw;
use crate::font;
use crate::types::{
    Anim, BTN_LEFT, Canvas, Clipboard, Cursor, DropFilesStr, Ease, FONT_H, IdStr, ImeStr,
    KEY_BACKSPACE, KEY_DELETE, KEY_END, KEY_ESCAPE, KEY_HOME, KEY_ISO_LEFT_TAB, KEY_LEFT,
    KEY_RIGHT, KEY_SPACE, KEY_TAB, KeyUtf8Str, LabelStr, Layout, LayoutDir, MOD_ALT, MOD_CTRL,
    MOD_LOGO, MOD_SHIFT, Node, Rect, SmallStr, Theme, ToastStr, UI_MAX_NODES, UI_MAX_STACK,
    UI_OVERLAY_STACK_MAX, ValueStr, WidgetKind, btn_bit, is_enter_key,
};
use crate::ui::{DndTargetOutcome, InteractResult, Ui, UiFrame};
use core::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};

static UI_GEN_SEQ: AtomicU32 = AtomicU32::new(1);

const UI_HT_SIZE: usize = 1024;
const UI_HT_MASK: usize = UI_HT_SIZE - 1;

#[derive(Clone, Copy, Default)]
struct HtSlot {
    seq: u16,
    idx: u16,
    hash: u32,
}

#[derive(Clone, Copy, Default)]
struct HitEntry {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    idx: u16,
    layer: i16,
}

pub(crate) struct CoreRuntime {
    pub(crate) frame_seq: u32,
    ht_seq: u16,
    pub(crate) last_scale: i32,
    ht_node_count: usize,
    ht: [HtSlot; UI_HT_SIZE],
    hit_frame_seq: u32,
    hit_node_count: usize,
    hit_min_x: i32,
    hit_min_y: i32,
    hit_max_x: i32,
    hit_max_y: i32,
    hov_seq: u32,
    hov_valid: bool,
    hov_last_idx: i32,
    hov_last_x: i32,
    hov_last_y: i32,
    hit_items: Vec<HitEntry>,
    pub(crate) stepper_rep_id: IdStr,
    pub(crate) stepper_rep_next_ms: i64,
    pub(crate) stepper_edit_id: IdStr,
    pub(crate) stepper_edit_buf: SmallStr<24>,
    pub(crate) stepper_edit_cur: usize,
    pub(crate) stepper_edit_sel: usize,
    pub(crate) stepper_edit_drag: bool,
    pub(crate) stepper_edit_drag_moved: bool,
    pub(crate) stepper_edit_drag_x0: i32,
    pub(crate) prev_focus_kind: Option<WidgetKind>,
    pub(crate) toast_drawn: bool,
    pub(crate) stash_ime_commit: ImeStr,
}

impl Default for CoreRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreRuntime {
    pub(crate) fn new() -> Self {
        Self {
            frame_seq: 0,
            ht_seq: 0,
            last_scale: 1,
            ht_node_count: 0,
            ht: [HtSlot::default(); UI_HT_SIZE],
            hit_frame_seq: 0,
            hit_node_count: 0,
            hit_min_x: i32::MAX,
            hit_min_y: i32::MAX,
            hit_max_x: i32::MIN,
            hit_max_y: i32::MIN,
            hov_seq: 0,
            hov_valid: false,
            hov_last_idx: -1,
            hov_last_x: 0,
            hov_last_y: 0,
            hit_items: Vec::with_capacity(UI_MAX_NODES),
            stepper_rep_id: IdStr::new(),
            stepper_rep_next_ms: 0,
            stepper_edit_id: IdStr::new(),
            stepper_edit_buf: SmallStr::new(),
            stepper_edit_cur: 0,
            stepper_edit_sel: 0,
            stepper_edit_drag: false,
            stepper_edit_drag_moved: false,
            stepper_edit_drag_x0: 0,
            prev_focus_kind: None,
            toast_drawn: false,
            stash_ime_commit: ImeStr::new(),
        }
    }

    pub(crate) fn begin_frame(&mut self, scale: i32) {
        self.last_scale = scale.max(1);
        self.toast_drawn = false;
        self.frame_seq = self.frame_seq.wrapping_add(1);
        if self.frame_seq == 0 {
            self.frame_seq = 1;
        }
        self.ht_seq = self.ht_seq.wrapping_add(1);
        if self.ht_seq == 0 {
            for slot in &mut self.ht {
                slot.seq = 0;
            }
            self.ht_seq = 1;
        }
        self.ht_node_count = 0;
        self.hov_valid = false;
    }

    #[inline(always)]
    fn hit_cached_at(&self, x: i32, y: i32, min_layer: i32) -> i32 {
        if self.hit_items.is_empty()
            || x < self.hit_min_x
            || x >= self.hit_max_x
            || y < self.hit_min_y
            || y >= self.hit_max_y
        {
            return -1;
        }
        for e in self.hit_items.iter().rev() {
            if x >= e.x0 && x < e.x1 && y >= e.y0 && y < e.y1 && (e.layer as i32) >= min_layer {
                return e.idx as i32;
            }
        }
        -1
    }

    fn build_hit_cache(&mut self, nodes: &[Node], fseq: u32) {
        self.hit_frame_seq = fseq;
        self.hit_node_count = nodes.len();
        self.hit_items.clear();
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;

        for (i, n) in nodes.iter().enumerate() {
            if !n.interactive
                || n.disabled
                || n.rect.w <= 0
                || n.rect.h <= 0
                || n.clip.w <= 0
                || n.clip.h <= 0
            {
                continue;
            }
            let x0 = (n.rect.x as i64).max(n.clip.x as i64);
            let y0 = (n.rect.y as i64).max(n.clip.y as i64);
            let x1 = n.rect.right_i64().min(n.clip.right_i64());
            let y1 = n.rect.bottom_i64().min(n.clip.bottom_i64());
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let ix0 = clamp_i32(x0);
            let iy0 = clamp_i32(y0);
            let ix1 = clamp_i32(x1);
            let iy1 = clamp_i32(y1);
            self.hit_items.push(HitEntry {
                x0: ix0,
                y0: iy0,
                x1: ix1,
                y1: iy1,
                idx: i as u16,
                layer: n.layer.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            });
            if ix0 < min_x {
                min_x = ix0;
            }
            if iy0 < min_y {
                min_y = iy0;
            }
            if ix1 > max_x {
                max_x = ix1;
            }
            if iy1 > max_y {
                max_y = iy1;
            }
        }
        self.hit_min_x = min_x;
        self.hit_min_y = min_y;
        self.hit_max_x = max_x;
        self.hit_max_y = max_y;
    }
}

#[cold]
#[inline(never)]
fn fast_hash_id_long(bytes: &[u8]) -> u32 {
    const K1: u64 = 0x517c_c1b7_2722_0a95;
    const K2: u64 = 0xff51_afd7_ed55_8ccd;
    let len = bytes.len();
    let mut acc = (len as u64).wrapping_mul(K1);
    let (chunks, rem) = bytes.as_chunks::<8>();
    for c in chunks {
        let w = u64::from_ne_bytes(*c);
        acc = (acc ^ w).wrapping_mul(K1);
    }
    if !rem.is_empty() {
        let tail = u64::from_ne_bytes([
            bytes[len - 8],
            bytes[len - 7],
            bytes[len - 6],
            bytes[len - 5],
            bytes[len - 4],
            bytes[len - 3],
            bytes[len - 2],
            bytes[len - 1],
        ]);
        acc = (acc ^ tail).wrapping_mul(K2);
    }
    acc ^= acc >> 32;
    (acc.wrapping_mul(K2) >> 32) as u32
}

#[inline(always)]
fn fast_hash_id(bytes: &[u8]) -> u32 {
    const K1: u64 = 0x517c_c1b7_2722_0a95;
    const K2: u64 = 0xff51_afd7_ed55_8ccd;
    let len = bytes.len();
    if len > 8 {
        return fast_hash_id_long(bytes);
    }
    let v = if len >= 4 {
        let lo = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
        let hi = u32::from_ne_bytes([
            bytes[len - 4],
            bytes[len - 3],
            bytes[len - 2],
            bytes[len - 1],
        ]) as u64;
        (lo | (hi << 32)) ^ (len as u64).wrapping_mul(K2)
    } else if len == 0 {
        0
    } else {
        (bytes[0] as u64)
            | ((bytes[len >> 1] as u64) << 8)
            | ((bytes[len - 1] as u64) << 16)
            | ((len as u64) << 24)
    };
    let mut h = v.wrapping_mul(K1);
    h ^= h >> 32;
    (h.wrapping_mul(K2) >> 32) as u32
}

#[inline(always)]
fn clamp_i32(v: i64) -> i32 {
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

#[inline(always)]
const fn ascii_lower(sym: u32) -> u32 {
    if sym >= b'A' as u32 && sym <= b'Z' as u32 {
        sym + (b'a' as u32 - b'A' as u32)
    } else {
        sym
    }
}

#[inline(always)]
const fn is_text_edit_ctrl_key(sym: u32) -> bool {
    let s = ascii_lower(sym);
    s == b'a' as u32
        || s == b'c' as u32
        || s == b'x' as u32
        || s == b'v' as u32
        || s == b'u' as u32
        || s == b'w' as u32
        || s == b'z' as u32
        || s == b'y' as u32
        || sym == KEY_LEFT
        || sym == KEY_RIGHT
        || sym == KEY_HOME
        || sym == KEY_END
        || sym == KEY_BACKSPACE
        || sym == KEY_DELETE
}

#[inline]
pub(crate) fn push_u64<const N: usize>(out: &mut SmallStr<N>, mut v: u64) {
    let mut buf = [0u8; 20];
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if let Ok(s) = core::str::from_utf8(&buf[pos..]) {
        out.push_str(s);
    }
}

#[inline]
pub(crate) fn push_i32<const N: usize>(out: &mut SmallStr<N>, v: i32) {
    if v < 0 {
        out.push_str("-");
    }
    push_u64(out, v.unsigned_abs() as u64);
}

#[inline]
pub(crate) fn fmt_i32<const N: usize>(v: i32) -> SmallStr<N> {
    let mut out = SmallStr::new();
    push_i32(&mut out, v);
    out
}

#[inline]
pub(crate) fn fmt_f32_2(v: f32) -> ValueStr {
    let mut out = ValueStr::new();
    let _ = write!(&mut out, "{:.2}", v as f64);
    out
}

#[inline]
pub(crate) fn fmt_id_trunc_suffix(prefix: &str, max_prefix: usize, suffix: &str) -> IdStr {
    let mut out = IdStr::new();
    let mut n = prefix.len().min(max_prefix);
    while n > 0 && !prefix.is_char_boundary(n) {
        n -= 1;
    }
    out.push_str(&prefix[..n]);
    out.push_str(suffix);
    out
}

impl Ui {
    pub fn new() -> Self {
        let mut gen_id = UI_GEN_SEQ.fetch_add(1, Ordering::Relaxed);
        if gen_id == 0 {
            gen_id = UI_GEN_SEQ.fetch_add(1, Ordering::Relaxed).max(1);
        }
        Self {
            theme: Theme::default_dark(),
            now_ms: 0,
            mouse_x: 0,
            mouse_y: 0,
            mouse_prev_x: 0,
            mouse_prev_y: 0,
            mouse_in: false,
            mouse_down: false,
            mouse_pressed: false,
            mouse_released: false,
            mouse_down_mask: 0,
            mouse_pressed_mask: 0,
            mouse_released_mask: 0,
            drag_start_x: 0,
            drag_start_y: 0,
            drag_button: 0,
            click_count: 0,
            last_click_ms: 0,
            last_click_x: 0,
            last_click_y: 0,
            last_click_btn: 0,
            scroll_delta: 0.0,
            scroll_delta_x: 0.0,
            key_sym: 0,
            key_mods: 0,
            key_utf8: KeyUtf8Str::new(),
            has_key: false,
            key_consumed: false,
            focus_id: IdStr::new(),
            active_id: IdStr::new(),
            caret_pos: 0,
            text_select_all: false,
            sel_id: IdStr::new(),
            sel_anchor: 0,
            sel_head: 0,
            text_scroll_x: 0,
            text_dragging: false,
            text_focus_select_all: false,
            cursor: Cursor::Default,
            wants_redraw: false,
            dirty_hint: false,
            clipboard: None,
            primary: None,
            scroll_drag_id: IdStr::new(),
            scroll_drag_offset: 0,
            scroll_drag_start_off: 0,
            resize_id: IdStr::new(),
            resize_start_val: 0.0,
            resize_start_px: 0,
            modal_depth: 0,
            modal_active: false,
            prev_modal_active: false,
            modal_input_stashed: false,
            stash_mouse_pressed: false,
            stash_has_key: false,
            stash_scroll_delta: 0.0,
            stash_scroll_delta_x: 0.0,
            stash_mouse_pressed_mask: 0,
            stash_mouse_released_mask: 0,
            overlay_depth: 0,
            overlay_id: IdStr::new(),
            overlay_x: 0,
            overlay_y: 0,
            overlay_w: 0,
            overlay_h: 0,
            overlay_hit_block: false,
            prev_overlay_active: false,
            overlay_stack: [Rect::ZERO; UI_OVERLAY_STACK_MAX],
            overlay_stack_id: [IdStr::new(); UI_OVERLAY_STACK_MAX],
            prev_overlay_rects: [Rect::ZERO; UI_OVERLAY_STACK_MAX],
            prev_overlay_count: 0,
            tooltip_id: IdStr::new(),
            tooltip_hover_ms: 0,
            tooltip_x: 0,
            tooltip_y: 0,
            toast_msg: ToastStr::new(),
            toast_until_ms: 0,
            stack: Vec::with_capacity(UI_MAX_STACK),
            stack_overflow_depth: 0,
            nodes: Vec::with_capacity(UI_MAX_NODES),
            node_overflow_count: 0,
            auto_id_seq: 0,
            next_timer_ms: -1,
            ime_preedit: ImeStr::new(),
            ime_preedit_c0: 0,
            ime_preedit_c1: 0,
            ime_commit: ImeStr::new(),
            ime_want_active: false,
            ime_rect: Rect::ZERO,
            dnd_type: Default::default(),
            dnd_data: Vec::new(),
            dnd_label: LabelStr::new(),
            dnd_src_id: IdStr::new(),
            dnd_active: false,
            dnd_dropped: false,
            drop_files: DropFilesStr::new(),
            drop_x: 0,
            drop_y: 0,
            has_drop_files: false,
            table_focus_id: IdStr::new(),
            ui_gen: gen_id,
            core_rt: CoreRuntime::new(),
            text_rt: super::text::TextRuntime::default(),
            overlay_rt: super::overlay::OverlayRuntime::default(),
        }
    }

    pub fn reset(&mut self) {
        let clip = self.clipboard.take();
        let prim = self.primary.take();
        *self = Self::new();
        self.clipboard = clip;
        self.primary = prim;
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn set_clipboard(&mut self, cb: Option<Box<dyn Clipboard>>) {
        self.clipboard = cb;
    }

    pub fn set_primary(&mut self, cb: Option<Box<dyn Clipboard>>) {
        self.primary = cb;
    }

    pub fn clipboard_read(&mut self, out: &mut String) -> bool {
        self.clipboard.as_mut().is_some_and(|c| c.read(out))
    }

    pub fn clipboard_write(&mut self, utf8: &str) -> bool {
        self.clipboard.as_mut().is_some_and(|c| c.write(utf8))
    }

    pub fn primary_read(&mut self, out: &mut String) -> bool {
        self.primary.as_mut().is_some_and(|c| c.read(out))
    }

    pub fn primary_write(&mut self, utf8: &str) -> bool {
        self.primary.as_mut().is_some_and(|c| c.write(utf8))
    }

    pub fn set_time(&mut self, now_ms: i64) {
        self.now_ms = now_ms;
    }

    pub fn begin<'ui, 'fb>(
        &'ui mut self,
        mut canvas: Canvas<'fb>,
        now_ms: i64,
    ) -> UiFrame<'ui, 'fb> {
        self.now_ms = now_ms;
        self.cursor = Cursor::Default;
        self.wants_redraw = false;
        self.ime_want_active = false;
        self.dnd_dropped = false;
        self.modal_active = false;
        self.modal_input_stashed = false;
        self.overlay_hit_block = false;
        self.core_rt.prev_focus_kind = if self.focus_id.is_empty() {
            None
        } else {
            self.find_node(self.focus_id.as_str())
                .map(|n| n.kind)
                .or(self.core_rt.prev_focus_kind)
        };
        self.stack.clear();
        self.stack_overflow_depth = 0;
        self.nodes.clear();
        self.node_overflow_count = 0;
        self.auto_id_seq = 0;
        self.modal_depth = 0;
        self.overlay_depth = 0;
        self.next_timer_ms = -1;
        self.ime_rect = Rect::ZERO;
        self.overlay_id.clear();
        self.overlay_x = 0;
        self.overlay_y = 0;
        self.overlay_w = 0;
        self.overlay_h = 0;

        self.core_rt.begin_frame(canvas.scale.max(1));
        self.overlay_rt.begin_frame();

        if self.prev_modal_active {
            self.stash_mouse_pressed = self.mouse_pressed;
            self.stash_mouse_pressed_mask = self.mouse_pressed_mask;
            self.stash_mouse_released_mask = self.mouse_released_mask;
            self.stash_has_key = self.has_key;
            self.stash_scroll_delta = self.scroll_delta;
            self.stash_scroll_delta_x = self.scroll_delta_x;
            self.core_rt.stash_ime_commit = self.ime_commit;
            self.mouse_pressed = false;
            self.has_key = false;
            self.mouse_pressed_mask = 0;
            self.mouse_released_mask = 0;
            self.scroll_delta = 0.0;
            self.scroll_delta_x = 0.0;
            self.ime_commit.clear();
            self.modal_input_stashed = true;
        }

        draw::clear(&mut canvas, self.theme.bg);
        self.stack.push(Layout {
            bounds: Rect::new(0, 0, canvas.w, canvas.h),
            clip: canvas.clip,
            prev_clip: canvas.clip,
            cur_x: 0,
            cur_y: 0,
            row_h: 0,
            gap: 0,
            pad: 0,
            dir: LayoutDir::VBox,
            node_idx: -1,
            is_split: false,
            split_second: Rect::ZERO,
        });

        UiFrame { ui: self, canvas }
    }

    pub fn frame<'fb, F>(&mut self, canvas: Canvas<'fb>, now_ms: i64, mut f: F)
    where
        F: FnMut(&mut UiFrame<'_, 'fb>),
    {
        let mut frame = self.begin(canvas, now_ms);
        f(&mut frame);
        frame.end();
    }

    fn clear_dnd(&mut self) {
        self.dnd_active = false;
        self.dnd_src_id.clear();
        self.dnd_type.clear();
        self.dnd_label.clear();
        self.dnd_data.clear();
    }

    fn clear_drags(&mut self) {
        self.active_id.clear();
        self.scroll_drag_id.clear();
        self.resize_id.clear();
        self.text_dragging = false;
    }

    pub fn mouse_move(&mut self, x: i32, y: i32) -> bool {
        let was_in = self.mouse_in;
        let px = self.mouse_x;
        let py = self.mouse_y;
        if !was_in {
            self.mouse_prev_x = x;
            self.mouse_prev_y = y;
        }
        self.mouse_x = x;
        self.mouse_y = y;
        self.mouse_in = true;

        let mut meaningful = !was_in
            || self.dirty_hint
            || self.mouse_down_mask != 0
            || self.mouse_down
            || !self.active_id.is_empty()
            || self.text_dragging
            || self.dnd_active
            || !self.scroll_drag_id.is_empty()
            || !self.resize_id.is_empty()
            || !self.tooltip_id.is_empty();

        if !meaningful && (px != x || py != y) {
            let fseq = self.core_rt.frame_seq;
            if self.core_rt.hit_frame_seq != fseq || self.core_rt.hit_node_count != self.nodes.len()
            {
                self.core_rt.build_hit_cache(&self.nodes, fseq);
            }
            let min_l = if self.prev_modal_active { 1 } else { 0 };
            let old_hit = if self.core_rt.hov_valid
                && self.core_rt.hov_seq == fseq
                && self.core_rt.hov_last_x == px
                && self.core_rt.hov_last_y == py
            {
                self.core_rt.hov_last_idx
            } else {
                self.core_rt.hit_cached_at(px, py, min_l)
            };
            let new_hit = self.core_rt.hit_cached_at(x, y, min_l);
            self.core_rt.hov_valid = true;
            self.core_rt.hov_seq = fseq;
            self.core_rt.hov_last_idx = new_hit;
            self.core_rt.hov_last_x = x;
            self.core_rt.hov_last_y = y;
            if old_hit != new_hit
                || (new_hit >= 0
                    && self
                        .nodes
                        .get(new_hit as usize)
                        .is_some_and(|n| n.kind == WidgetKind::Canvas))
            {
                meaningful = true;
            }
        }
        if meaningful {
            self.wants_redraw = true;
        }
        meaningful
    }

    fn mouse_button_i64(&mut self, x: i32, y: i32, btn: u32, pressed: bool, t_ms: i64) {
        let was_in = self.mouse_in;
        if !was_in || pressed {
            self.mouse_prev_x = x;
            self.mouse_prev_y = y;
        }
        self.mouse_x = x;
        self.mouse_y = y;
        self.mouse_in = true;

        let bit = btn_bit(btn);
        let tol = 4i64 * (self.core_rt.last_scale.max(1) as i64);

        if pressed {
            if bit != 0 {
                if self.mouse_down_mask == 0
                    || self.drag_button == 0
                    || (self.mouse_down_mask & btn_bit(self.drag_button)) == 0
                {
                    self.drag_start_x = x;
                    self.drag_start_y = y;
                    self.drag_button = btn;
                }
                self.mouse_down_mask |= bit;
                self.mouse_pressed_mask |= bit;
            }
            if btn == BTN_LEFT {
                self.mouse_down = true;
                self.mouse_pressed = true;
            }

            let dt = (t_ms as u32).wrapping_sub(self.last_click_ms as u32);
            let dx = ((x as i64) - (self.last_click_x as i64)).abs();
            let dy = ((y as i64) - (self.last_click_y as i64)).abs();
            self.click_count = if self.last_click_btn == btn && dt <= 400 && dx <= tol && dy <= tol
            {
                if self.click_count >= 3 {
                    1
                } else {
                    self.click_count + 1
                }
            } else {
                1
            };
            self.last_click_ms = t_ms;
            self.last_click_x = x;
            self.last_click_y = y;
            self.last_click_btn = btn;
        } else {
            if bit != 0 {
                self.mouse_down_mask &= !bit;
                self.mouse_released_mask |= bit;
            }
            if btn == BTN_LEFT {
                self.mouse_down = false;
                self.mouse_released = true;
            }
        }
        self.dirty_hint = true;
        self.wants_redraw = true;
    }

    pub fn mouse_button(&mut self, x: i32, y: i32, btn: u32, pressed: bool) {
        self.mouse_button_i64(x, y, btn, pressed, self.now_ms);
    }

    pub fn mouse_button_time(&mut self, x: i32, y: i32, btn: u32, pressed: bool, time_ms: u32) {
        self.mouse_button_i64(x, y, btn, pressed, time_ms as i64);
    }

    pub fn mouse_leave(&mut self) {
        let was_in = self.mouse_in;
        self.mouse_in = false;
        self.tooltip_id.clear();
        self.clear_dnd();
        if self.mouse_down_mask == 0 && !self.mouse_down {
            self.clear_drags();
            self.drag_button = 0;
        }
        if was_in {
            self.dirty_hint = true;
            self.wants_redraw = true;
        }
    }

    pub fn scroll(&mut self, delta_y: f64) {
        self.scroll_xy(0.0, delta_y);
    }

    pub fn scroll_xy(&mut self, delta_x: f64, delta_y: f64) {
        self.scroll_delta_x += delta_x;
        self.scroll_delta += delta_y;
        self.dirty_hint = true;
        self.wants_redraw = true;
    }

    pub fn key(&mut self, keysym: u32, mods: u32, utf8: &str) {
        self.has_key = true;
        self.key_consumed = false;
        self.key_sym = keysym;
        self.key_mods = mods;
        self.key_utf8.set(utf8);
        self.dirty_hint = true;
        self.wants_redraw = true;
    }

    pub fn shortcut(&mut self, keysym: u32, mods: u32) -> bool {
        if !self.has_key || self.key_consumed {
            return false;
        }
        if self.prev_modal_active && self.modal_depth == 0 {
            return false;
        }

        let mm = MOD_SHIFT | MOD_CTRL | MOD_ALT | MOD_LOGO;
        let cm = self.key_mods & mm;
        if cm != (mods & mm) {
            return false;
        }
        if self.key_sym != keysym && ascii_lower(self.key_sym) != ascii_lower(keysym) {
            return false;
        }

        let has_cmd = (cm & (MOD_CTRL | MOD_ALT | MOD_LOGO)) != 0;
        if !has_cmd
            && (self.prev_overlay_count > 0 || self.prev_overlay_active || self.overlay_depth > 0)
        {
            return false;
        }

        let focus_kind = if self.focus_id.is_empty() {
            None
        } else {
            self.find_node(self.focus_id.as_str())
                .map(|n| n.kind)
                .or(self.core_rt.prev_focus_kind)
        };
        let is_fkey = (0xFFBE..=0xFFC9).contains(&keysym);
        match focus_kind {
            Some(WidgetKind::TextInput | WidgetKind::TextArea) => {
                if !has_cmd && keysym != KEY_ESCAPE && !is_fkey {
                    return false;
                }
                if (cm & MOD_CTRL) != 0
                    && (cm & (MOD_ALT | MOD_LOGO)) == 0
                    && is_text_edit_ctrl_key(keysym)
                {
                    return false;
                }
            }
            Some(WidgetKind::Stepper) => {
                let in_edit = self.core_rt.stepper_edit_id == self.focus_id;
                if in_edit {
                    if !has_cmd && keysym != KEY_ESCAPE && !is_fkey {
                        return false;
                    }
                } else if !has_cmd {
                    let is_stepper_key = (b'0' as u32..=b'9' as u32).contains(&keysym)
                        || (0xFFB0..=0xFFB9).contains(&keysym)
                        || keysym == b'+' as u32
                        || keysym == b'-' as u32
                        || keysym == KEY_BACKSPACE
                        || keysym == KEY_DELETE
                        || keysym == KEY_LEFT
                        || keysym == KEY_RIGHT
                        || keysym == KEY_HOME
                        || keysym == KEY_END
                        || keysym == crate::types::KEY_UP
                        || keysym == crate::types::KEY_DOWN;
                    if is_stepper_key {
                        return false;
                    }
                }
                if (cm & MOD_CTRL) != 0
                    && (cm & (MOD_ALT | MOD_LOGO)) == 0
                    && is_text_edit_ctrl_key(keysym)
                {
                    return false;
                }
            }
            _ => {}
        }
        self.key_consumed = true;
        self.dirty_hint = true;
        self.wants_redraw = true;
        true
    }

    #[inline(always)]
    pub fn mouse_down(&self, btn: u32) -> bool {
        (self.mouse_down_mask & btn_bit(btn)) != 0
    }

    #[inline(always)]
    pub fn mouse_pressed(&self, btn: u32) -> bool {
        (self.mouse_pressed_mask & btn_bit(btn)) != 0
    }

    #[inline(always)]
    pub fn mouse_released(&self, btn: u32) -> bool {
        (self.mouse_released_mask & btn_bit(btn)) != 0
    }

    #[inline(always)]
    pub fn click_count(&self) -> i32 {
        self.click_count
    }

    #[inline(always)]
    pub fn drag_dx(&self) -> i32 {
        self.mouse_x.saturating_sub(self.drag_start_x)
    }

    #[inline(always)]
    pub fn drag_dy(&self) -> i32 {
        self.mouse_y.saturating_sub(self.drag_start_y)
    }

    pub fn set_focus(&mut self, id: &str) {
        self.set_focus_id(id);
        self.caret_pos = i32::MAX;
        self.wants_redraw = true;
    }

    #[inline(always)]
    pub fn focused_id(&self) -> &str {
        self.focus_id.as_str()
    }

    pub fn clear_focus(&mut self) {
        self.focus_id.clear();
        self.core_rt.prev_focus_kind = None;
        self.text_select_all = false;
        self.wants_redraw = true;
    }

    #[inline(always)]
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    #[inline(always)]
    pub fn wants_redraw(&self) -> bool {
        self.wants_redraw
    }

    #[inline(always)]
    pub fn next_timer_ms(&self) -> i64 {
        let mut best: i64 = if self.next_timer_ms > 0 {
            self.next_timer_ms as i64
        } else {
            -1
        };
        if !self.toast_msg.is_empty() && self.toast_until_ms > 0 {
            let rem = self.toast_until_ms.saturating_sub(self.now_ms);
            let t = if rem > 0 { rem } else { 1 };
            if best < 0 || t < best {
                best = t;
            }
        }
        best
    }

    #[inline(always)]
    pub fn overflowed(&self) -> bool {
        self.node_overflow_count > 0
    }

    #[inline(always)]
    pub fn overflow_count(&self) -> i32 {
        self.node_overflow_count
    }

    pub fn ime_preedit(&mut self, utf8: &str, c0: i32, c1: i32) {
        self.ime_preedit.set(utf8);
        self.ime_preedit_c0 = c0;
        self.ime_preedit_c1 = c1;
        self.dirty_hint = true;
        self.wants_redraw = true;
    }

    pub fn ime_commit(&mut self, utf8: &str) {
        self.ime_preedit.clear();
        self.ime_preedit_c0 = 0;
        self.ime_preedit_c1 = 0;
        if utf8.is_empty() {
            self.wants_redraw = true;
            return;
        }
        self.ime_commit.push_str(utf8);
        self.dirty_hint = true;
        self.wants_redraw = true;
    }

    pub fn drop_files(&mut self, x: i32, y: i32, uri_or_paths: &str) {
        if uri_or_paths.is_empty() {
            return;
        }
        self.drop_files.set(uri_or_paths);
        self.drop_x = x;
        self.drop_y = y;
        self.has_drop_files = true;
        self.dirty_hint = true;
        self.wants_redraw = true;
    }

    pub fn anim_step(&mut self, a: &mut Anim, target: f32, duration_ms: i32, ease: Ease) -> f32 {
        if duration_ms <= 0 {
            a.set(target);
            return target;
        }
        if !a.active && (a.val - target).abs() <= 0.0005 {
            a.set(target);
            return target;
        }
        if !a.active || (a.to - target).abs() > 0.0005 {
            a.from = a.val;
            a.to = target;
            a.start_ms = self.now_ms;
            a.duration_ms = duration_ms;
            a.active = true;
        }
        let elapsed = (self.now_ms.saturating_sub(a.start_ms)).max(0);
        if a.duration_ms <= 0 || elapsed >= a.duration_ms as i64 {
            a.val = a.to;
            a.from = a.to;
            a.active = false;
            return a.val;
        }
        let t = (elapsed as f32) / (a.duration_ms as f32);
        let u = 1.0 - t;
        let e = match ease {
            Ease::OutQuad => 1.0 - u * u,
            Ease::InOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - 2.0 * u * u
                }
            }
            Ease::OutCubic => 1.0 - u * u * u,
            Ease::Linear => t,
        };
        a.val = a.from + (a.to - a.from) * e;
        let rem = (a.duration_ms as i64) - elapsed;
        let hint = if rem < 16 {
            (if rem > 0 { rem } else { 1 }) as i32
        } else {
            16
        };
        if self.next_timer_ms <= 0 || hint < self.next_timer_ms {
            self.next_timer_ms = hint;
        }
        self.wants_redraw = true;
        a.val
    }

    #[inline(always)]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    #[inline]
    pub fn find_node(&self, id: &str) -> Option<&Node> {
        let id_bytes = id.as_bytes();
        if id_bytes.is_empty() {
            return None;
        }
        if self.core_rt.ht_seq != 0 && self.core_rt.ht_node_count == self.nodes.len() {
            let h = fast_hash_id(id_bytes);
            let seq = self.core_rt.ht_seq;
            let mut s = (h as usize) & UI_HT_MASK;
            for _ in 0..UI_HT_SIZE {
                let slot = self.core_rt.ht[s];
                if slot.seq != seq {
                    return None;
                }
                if slot.hash == h {
                    let idx = slot.idx as usize;
                    if let Some(n) = self.nodes.get(idx)
                        && n.id.as_bytes() == id_bytes
                    {
                        return Some(n);
                    }
                }
                s = (s + 1) & UI_HT_MASK;
            }
            return None;
        }
        self.nodes.iter().find(|n| n.id.as_bytes() == id_bytes)
    }

    pub fn toast(&mut self, msg: &str, duration_ms: i64) {
        if msg.is_empty() {
            self.toast_msg.clear();
            self.toast_until_ms = 0;
            return;
        }
        self.toast_msg.set(msg);
        self.toast_until_ms =
            self.now_ms
                .saturating_add(if duration_ms > 0 { duration_ms } else { 3000 });
        self.wants_redraw = true;
    }

    #[inline(always)]
    pub fn dnd_payload(&self) -> &[u8] {
        &self.dnd_data
    }

    pub(crate) fn make_id(&mut self, id: &str) -> IdStr {
        if !id.is_empty() {
            return IdStr::from_str_trunc(id);
        }
        self.auto_id_seq = self.auto_id_seq.wrapping_add(1);
        let mut out = IdStr::new();
        out.push_str("_w");
        push_i32(&mut out, self.auto_id_seq);
        out
    }

    #[inline(always)]
    pub(crate) fn cur_layout(&self) -> Option<&Layout> {
        self.stack.last()
    }

    #[inline(always)]
    pub(crate) fn cur_layout_mut(&mut self) -> Option<&mut Layout> {
        self.stack.last_mut()
    }

    #[inline]
    pub(crate) fn set_focus_id(&mut self, id: &str) {
        if !self.focus_id.eq_str(id) {
            self.focus_id.set(id);
            self.text_select_all = false;
            self.core_rt.prev_focus_kind = if id.is_empty() {
                None
            } else {
                self.find_node(id).map(|n| n.kind)
            };
        }
    }

    #[inline(always)]
    pub(crate) fn is_focused(&self, id: &str) -> bool {
        !id.is_empty() && !self.focus_id.is_empty() && self.focus_id.eq_str(id)
    }

    #[inline(always)]
    pub(crate) fn schedule_timer(&mut self, delay_ms: i32) {
        if delay_ms <= 0 {
            return;
        }
        if self.next_timer_ms <= 0 || delay_ms < self.next_timer_ms {
            self.next_timer_ms = delay_ms;
        }
    }

    #[inline(always)]
    pub(crate) fn left_drag_held(&self) -> bool {
        self.mouse_down(BTN_LEFT) && !self.mouse_released(BTN_LEFT)
    }
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub fn end(mut self) {
        if self.ui.has_key
            && !self.ui.key_consumed
            && (self.ui.key_sym == KEY_TAB || self.ui.key_sym == KEY_ISO_LEFT_TAB)
        {
            let rev = self.ui.key_sym == KEY_ISO_LEFT_TAB || (self.ui.key_mods & MOD_SHIFT) != 0;
            self.cycle_focus(rev);
            self.ui.key_consumed = true;
        }

        self.overlay_draw_deferred();
        if self.ui.dnd_active && !self.ui.dnd_dropped {
            self.dnd_draw_ghost();
        }
        self.toast_draw();

        if self.ui.modal_input_stashed {
            self.ui.mouse_released_mask |= self.ui.stash_mouse_released_mask;
        }
        self.ui.prev_modal_active = self.ui.modal_active;
        self.ui.prev_overlay_active = self.ui.overlay_hit_block;
        self.ui.modal_input_stashed = false;
        self.ui.overlay_hit_block = false;
        self.ui.modal_depth = 0;
        self.ui.overlay_depth = 0;

        let left_rel = self.ui.mouse_released(BTN_LEFT) || self.ui.mouse_released;
        let left_down = self.ui.mouse_down(BTN_LEFT);
        if self.ui.dnd_active && (left_rel || !left_down) {
            self.ui.clear_dnd();
        }

        let owner_rel = if self.ui.drag_button != 0 {
            (self.ui.mouse_released_mask & btn_bit(self.ui.drag_button)) != 0
        } else {
            self.ui.mouse_released
        };
        if left_rel || !left_down {
            self.ui.text_dragging = false;
            self.ui.scroll_drag_id.clear();
            self.ui.resize_id.clear();
            if left_rel {
                self.ui.active_id.clear();
            }
        }
        if owner_rel || self.ui.mouse_down_mask == 0 {
            self.ui.clear_drags();
            if self.ui.mouse_down_mask == 0 {
                self.ui.drag_button = 0;
            }
        }

        self.ui.core_rt.prev_focus_kind = if self.ui.focus_id.is_empty() {
            None
        } else {
            self.ui
                .find_node(self.ui.focus_id.as_str())
                .map(|n| n.kind)
        };
        self.ui.mouse_prev_x = self.ui.mouse_x;
        self.ui.mouse_prev_y = self.ui.mouse_y;
        self.ui.has_drop_files = false;
        self.ui.mouse_pressed = false;
        self.ui.mouse_released = false;
        self.ui.has_key = false;
        self.ui.key_consumed = false;
        self.ui.dirty_hint = false;
        self.ui.drop_files.clear();
        self.ui.key_utf8.clear();
        self.ui.ime_commit.clear();
        self.ui.core_rt.stash_ime_commit.clear();
        self.ui.mouse_pressed_mask = 0;
        self.ui.mouse_released_mask = 0;
        self.ui.key_sym = 0;
        self.ui.key_mods = 0;
        self.ui.scroll_delta = 0.0;
        self.ui.scroll_delta_x = 0.0;
        self.ui.stack.clear();
        self.ui.stack_overflow_depth = 0;
    }

    pub fn take_drop(&mut self, r: Rect, out: &mut String) -> bool {
        if !self.ui.has_drop_files
            || !self.point_hit_visible_layer(r, self.layer(), self.ui.drop_x, self.ui.drop_y)
        {
            return false;
        }
        out.clear();
        out.push_str(self.ui.drop_files.as_str());
        self.ui.has_drop_files = false;
        self.ui.drop_files.clear();
        self.ui.wants_redraw = true;
        true
    }

    pub fn take_drop_str(&mut self, r: Rect) -> Option<DropFilesStr> {
        if !self.ui.has_drop_files
            || !self.point_hit_visible_layer(r, self.layer(), self.ui.drop_x, self.ui.drop_y)
        {
            return None;
        }
        let out = self.ui.drop_files;
        self.ui.has_drop_files = false;
        self.ui.drop_files.clear();
        self.ui.wants_redraw = true;
        Some(out)
    }

    pub fn dnd_source(
        &mut self,
        id: &str,
        r: Rect,
        dnd_type: &str,
        data: &[u8],
        label: &str,
    ) -> bool {
        let nid = self.ui.make_id(id);
        if self.hit_visible(r) && self.ui.mouse_pressed(BTN_LEFT) && self.ui.active_id.is_empty() {
            self.ui.active_id = nid;
        }
        if !self.ui.active_id.is_empty()
            && self.ui.mouse_down(BTN_LEFT)
            && !self.ui.dnd_active
            && self.ui.active_id == nid
        {
            let th = 4i64 * (self.scale() as i64);
            let dx = ((self.ui.mouse_x as i64) - (self.ui.drag_start_x as i64)).abs();
            let dy = ((self.ui.mouse_y as i64) - (self.ui.drag_start_y as i64)).abs();
            if dx > th || dy > th {
                self.ui.dnd_active = true;
                self.ui.dnd_dropped = false;
                self.ui.dnd_src_id = nid;
                self.ui.dnd_type.set(dnd_type);
                self.ui.dnd_label.set(label);
                self.ui.dnd_data.clear();
                self.ui.dnd_data.extend_from_slice(data);
                self.ui.wants_redraw = true;
            }
        }
        if self.ui.dnd_active && !self.ui.dnd_src_id.is_empty() && self.ui.dnd_src_id == nid {
            if self.ui.dnd_data.as_slice() != data {
                self.ui.dnd_data.clear();
                self.ui.dnd_data.extend_from_slice(data);
            }
            self.ui.cursor = Cursor::Grab;
            return true;
        }
        false
    }

    pub fn dnd_target(&mut self, id: &str, r: Rect, accept_type: &str) -> DndTargetOutcome {
        let nidx = self.add_node(id, accept_type, WidgetKind::DndTarget, r, true);
        let ok = accept_type.is_empty() || self.ui.dnd_type.eq_str(accept_type);
        let hov = self.ui.dnd_active && ok && self.hit_visible(r);
        if let Some(i) = nidx {
            self.ui.nodes[i].hovered = hov;
            self.ui.nodes[i].active = hov && !self.ui.dnd_dropped;
        }
        if !hov {
            return DndTargetOutcome {
                dropped: false,
                hovered: false,
            };
        }

        let sc = self.scale();
        let t = (2 * sc) as i64;
        let dash = (6 * sc) as i64;
        let step = (10 * sc) as i64;
        let accent = self.ui.theme.accent;
        let rx0 = r.x as i64;
        let ry0 = r.y as i64;
        let rx1 = r.right_i64();
        let ry1 = r.bottom_i64();
        self.with_canvas(|c| {
            let mut x = rx0;
            while x < rx1 {
                let seg = dash.min(rx1 - x) as i32;
                draw::hline(c, x as i32, r.y, seg, accent, t as i32);
                if (r.h as i64) > t {
                    draw::hline(c, x as i32, (ry1 - t) as i32, seg, accent, t as i32);
                }
                x += step;
            }
            let mut y = ry0;
            while y < ry1 {
                let seg = dash.min(ry1 - y) as i32;
                draw::vline(c, r.x, y as i32, seg, accent, t as i32);
                if (r.w as i64) > t {
                    draw::vline(c, (rx1 - t) as i32, y as i32, seg, accent, t as i32);
                }
                y += step;
            }
        });

        if !self.ui.dnd_dropped && self.ui.mouse_released(BTN_LEFT) {
            self.ui.dnd_dropped = true;
            self.ui.wants_redraw = true;
            return DndTargetOutcome {
                dropped: true,
                hovered: true,
            };
        }
        DndTargetOutcome {
            dropped: false,
            hovered: true,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_floating_pill(
        &mut self,
        r: Rect,
        txt: &str,
        pad_x: i32,
        pad_y: i32,
        bg: u32,
        bdr: u32,
        fg: u32,
        shadow: bool,
    ) {
        self.with_canvas(|c| {
            let prev = c.clip;
            c.clip = Rect::new(0, 0, c.w, c.h);
            if shadow {
                draw_shadow_box_on_canvas(c, r, bg, bdr);
            } else {
                draw::rect(c, r, bg);
                draw::rect_outline(c, r, bdr, c.scale.max(1));
            }
            draw::text_clipped(c, r.x + pad_x, r.y + pad_y, r.w - pad_x * 2, txt, fg);
            c.clip = prev;
        });
    }

    pub fn toast_draw(&mut self) {
        if self.ui.core_rt.toast_drawn || self.ui.toast_msg.is_empty() {
            return;
        }
        if self.ui.toast_until_ms > 0 && self.ui.now_ms >= self.ui.toast_until_ms {
            self.ui.toast_msg.clear();
            self.ui.toast_until_ms = 0;
            return;
        }
        self.ui.core_rt.toast_drawn = true;
        let msg = self.ui.toast_msg;
        let meta = self.canvas_meta();
        let sc = meta.scale.max(1);
        let px = self.sc_px(12);
        let py = self.sc_px(6);
        let mut w = font::text_width(msg.as_str(), sc) + px * 2;
        let max_w = meta.w - self.sc_px(24);
        if w > max_w {
            w = max_w;
        }
        if w <= 0 {
            return;
        }
        let h = FONT_H * sc + py * 2;
        let y = (meta.h - h - self.sc_px(30)).max(0);
        let r = Rect::new((meta.w - w) / 2, y, w, h);
        let bar_bg = self.ui.theme.bar_bg;
        let pill_bdr = self.ui.theme.pill_bdr;
        let text_pri = self.ui.theme.text_pri;
        self.draw_floating_pill(r, msg.as_str(), px, py, bar_bg, pill_bdr, text_pri, false);

        let full_clip = Rect::new(0, 0, meta.w, meta.h);
        let prev_clip = self.with_canvas(|c| {
            let p = c.clip;
            c.clip = full_clip;
            p
        });
        if let Some(tidx) = self.add_node("_toast", msg.as_str(), WidgetKind::Toast, r, false) {
            self.ui.nodes[tidx].parent_idx = -1;
            self.ui.nodes[tidx].layer = if self.ui.modal_active { 2 } else { 1 };
        }
        self.with_canvas(|c| {
            c.clip = prev_clip;
        });
    }

    pub(crate) fn add_node(
        &mut self,
        id: &str,
        label: &str,
        kind: WidgetKind,
        r: Rect,
        interactive: bool,
    ) -> Option<usize> {
        if self.ui.nodes.len() >= UI_MAX_NODES {
            self.ui.node_overflow_count += 1;
            return None;
        }
        let idx = self.ui.nodes.len();
        let nid = self.ui.make_id(id);
        let parent_idx = self.ui.stack.last().map_or(-1, |l| l.node_idx);
        let clip = self.canvas_meta().clip;
        let layer = self.layer();
        let h = fast_hash_id(nid.as_bytes());

        self.ui.nodes.push(Node {
            id: nid,
            label: LabelStr::from_str_trunc(label),
            value: ValueStr::new(),
            kind,
            rect: r,
            clip,
            parent_idx,
            interactive,
            hovered: false,
            focused: false,
            active: false,
            disabled: false,
            clipped_label: false,
            layer,
        });

        let seq = self.ui.core_rt.ht_seq;
        if seq != 0 {
            let mut s = (h as usize) & UI_HT_MASK;
            for _ in 0..UI_HT_SIZE {
                let slot = self.ui.core_rt.ht[s];
                if slot.seq != seq {
                    self.ui.core_rt.ht[s] = HtSlot {
                        seq,
                        idx: idx as u16,
                        hash: h,
                    };
                    break;
                }
                if slot.hash == h && self.ui.nodes[slot.idx as usize].id == nid {
                    break;
                }
                s = (s + 1) & UI_HT_MASK;
            }
            self.ui.core_rt.ht_node_count = self.ui.nodes.len();
        }
        if !self.ui.focus_id.is_empty() && nid == self.ui.focus_id {
            self.ui.core_rt.prev_focus_kind = Some(kind);
        }
        Some(idx)
    }

    pub(crate) fn point_hit_visible_layer(&self, r: Rect, layer: i32, px: i32, py: i32) -> bool {
        let ui = &*self.ui;
        if ui.prev_modal_active && (ui.modal_depth == 0 || layer < ui.modal_depth) {
            return false;
        }
        if ui.overlay_depth > 0 {
            if layer < ui.modal_depth + ui.overlay_depth {
                return false;
            }
            let top = (ui.overlay_depth - 1).min((UI_OVERLAY_STACK_MAX - 1) as i32) as usize;
            let top_r = ui.overlay_stack[top];
            if top_r.w > 0 && top_r.h > 0 && !top_r.contains(px, py) {
                return false;
            }
        }
        if !(ui.modal_active && !ui.prev_modal_active) {
            if layer < ui.overlay_rt.block_below_layer {
                return false;
            }
            let wpx = px.saturating_add(ui.overlay_rt.pop_off_x);
            let wpy = py.saturating_add(ui.overlay_rt.pop_off_y);
            let press_any = ui.mouse_pressed(BTN_LEFT) || ui.mouse_pressed(crate::types::BTN_RIGHT);
            let n_ov = ui.prev_overlay_count.min(UI_OVERLAY_STACK_MAX);
            for i in 0..n_ov {
                let ov_layer = ui.overlay_rt.prev_ov_layers[i].max(1);
                if ov_layer <= layer {
                    continue;
                }
                if ui.prev_overlay_rects[i].contains(wpx, wpy) {
                    return false;
                }
                if press_any {
                    let anc_r = ui.overlay_rt.prev_ov_anchors[i];
                    if anc_r.is_empty() || !anc_r.contains(wpx, wpy) {
                        return false;
                    }
                }
            }
        }
        r.contains(px, py) && self.canvas_meta().clip.contains(px, py)
    }

    #[inline(always)]
    pub(crate) fn hit_visible(&self, r: Rect) -> bool {
        self.hit_visible_layer(r, self.layer())
    }

    #[inline(always)]
    pub(crate) fn hit_visible_layer(&self, r: Rect, layer: i32) -> bool {
        self.ui.mouse_in && self.point_hit_visible_layer(r, layer, self.ui.mouse_x, self.ui.mouse_y)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn interact(
        &mut self,
        id: &str,
        label: &str,
        kind: WidgetKind,
        r: Rect,
        enabled: bool,
        key_activate: bool,
        set_cursor: bool,
    ) -> InteractResult {
        let node_idx = self.add_node(id, label, kind, r, enabled);
        if !enabled {
            return InteractResult {
                node_idx,
                ..InteractResult::default()
            };
        }

        let hov = self.hit_visible(r);
        let mut focused = !self.ui.focus_id.is_empty()
            && node_idx.is_some_and(|i| self.ui.nodes[i].id == self.ui.focus_id);
        let mut clicked = false;
        let mut activated = false;

        if hov {
            if set_cursor {
                self.ui.cursor = Cursor::Pointer;
            }
            if self.ui.mouse_pressed {
                clicked = true;
                activated = true;
                if let Some(i) = node_idx {
                    let id_s = self.ui.nodes[i].id;
                    if !id_s.is_empty() {
                        if self.ui.focus_id != id_s {
                            self.ui.focus_id = id_s;
                            self.ui.text_select_all = false;
                        }
                        focused = true;
                    }
                }
            }
        }
        if key_activate
            && focused
            && self.ui.has_key
            && (is_enter_key(self.ui.key_sym) || self.ui.key_sym == KEY_SPACE)
        {
            activated = true;
            self.ui.has_key = false;
            self.ui.key_consumed = true;
        }

        if let Some(i) = node_idx {
            let n = &mut self.ui.nodes[i];
            n.hovered = hov;
            n.focused = focused;
            n.active = activated;
        }
        InteractResult {
            node_idx,
            hovered: hov,
            focused,
            clicked,
            activated,
        }
    }

    pub(crate) fn cycle_focus(&mut self, reverse: bool) {
        let mut indices = [0u16; UI_MAX_NODES];
        let mut top_layer = 0i32;
        for nd in &self.ui.nodes {
            if nd.interactive
                && !nd.disabled
                && nd.kind != WidgetKind::ListItem
                && nd.layer > top_layer
            {
                top_layer = nd.layer;
            }
        }
        let mut n = 0usize;
        let mut cur: i32 = -1;
        for (i, nd) in self.ui.nodes.iter().enumerate() {
            if nd.interactive
                && !nd.disabled
                && nd.kind != WidgetKind::ListItem
                && nd.layer == top_layer
            {
                if self.ui.is_focused(nd.id.as_str()) {
                    cur = n as i32;
                }
                indices[n] = i as u16;
                n += 1;
            }
        }
        if n == 0 {
            return;
        }
        let next = if cur < 0 {
            if reverse { n - 1 } else { 0 }
        } else if reverse {
            ((cur as usize) + n - 1) % n
        } else {
            ((cur as usize) + 1) % n
        };
        let target_id = self.ui.nodes[indices[next] as usize].id;
        self.ui.set_focus_id(target_id.as_str());
        self.ui.caret_pos = i32::MAX;
        self.ui.wants_redraw = true;
    }

    pub(crate) fn draw_shadow_box(&mut self, r: Rect, bg: u32, bdr: u32) {
        self.with_canvas(|c| draw_shadow_box_on_canvas(c, r, bg, bdr));
    }

    pub(crate) fn dnd_draw_ghost(&mut self) {
        if !self.ui.dnd_active {
            return;
        }
        let label = self.ui.dnd_label;
        let dtype = self.ui.dnd_type;
        let txt: &str = if !label.is_empty() {
            label.as_str()
        } else if !dtype.is_empty() {
            dtype.as_str()
        } else {
            "item"
        };
        let meta = self.canvas_meta();
        let sc = meta.scale.max(1);
        let px = self.sc_px(10);
        let py = self.sc_px(4);
        let mut w = font::text_width(txt, sc) + px * 2;
        let max_w = meta.w - self.sc_px(16);
        if max_w > 0 && w > max_w {
            w = max_w;
        }
        if w <= 0 {
            return;
        }
        let h = FONT_H * sc + py * 2;
        let mut x = self.ui.mouse_x + self.sc_px(12);
        let mut y = self.ui.mouse_y + self.sc_px(12);
        if x + w > meta.w - 2 * sc {
            x = self.ui.mouse_x - w - self.sc_px(8);
        }
        if y + h > meta.h - 2 * sc {
            y = self.ui.mouse_y - h - self.sc_px(8);
        }
        let bg = self.ui.theme.pill_act_bg;
        let bdr = self.ui.theme.accent;
        let fg = self.ui.theme.pill_act_fg;
        self.draw_floating_pill(
            Rect::new(x.max(0), y.max(0), w, h),
            txt,
            px,
            py,
            bg,
            bdr,
            fg,
            true,
        );
    }
}

fn draw_shadow_box_on_canvas(c: &mut Canvas<'_>, r: Rect, bg: u32, bdr: u32) {
    let sc = c.scale.max(1);
    if r.h - sc > 0 {
        draw::rect(
            c,
            Rect::new(r.x + r.w, r.y + 2 * sc, 2 * sc, r.h - sc),
            0x050505,
        );
    }
    if r.w > 0 {
        draw::rect(c, Rect::new(r.x + 2 * sc, r.y + r.h, r.w, 2 * sc), 0x050505);
    }
    draw::rect(c, r, bg);
    draw::rect_outline(c, r, bdr, sc);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BTN_RIGHT, BtnStyle, KEY_RETURN, MemoryClipboard};

    fn make_fb(w: i32, h: i32) -> Vec<u32> {
        vec![0u32; (w * h) as usize]
    }

    #[test]
    fn node_overflow_and_lookup() {
        let mut ui = Ui::new();
        let mut fb = make_fb(400, 400);
        ui.frame(Canvas::new(&mut fb, 400, 400, 400, 1), 0, |f| {
            for i in 0..(UI_MAX_NODES + 5) {
                let id = fmt_i32::<64>(i as i32);
                f.add_node(
                    id.as_str(),
                    "lbl",
                    WidgetKind::Button,
                    Rect::new(0, 0, 10, 10),
                    true,
                );
            }
        });
        assert_eq!(ui.nodes().len(), UI_MAX_NODES);
        assert!(ui.overflowed());
        assert_eq!(ui.overflow_count(), 5);
        assert!(ui.find_node("0").is_some());
        assert!(ui.find_node("383").is_some());
        assert!(ui.find_node("384").is_none());
    }

    #[test]
    fn multiclick_modular_wrap_and_chorded_release() {
        let mut ui = Ui::new();
        ui.mouse_button_time(10, 10, BTN_LEFT, true, u32::MAX - 100);
        assert_eq!(ui.click_count(), 1);
        ui.mouse_button_time(11, 10, BTN_LEFT, false, u32::MAX - 50);
        ui.mouse_button_time(11, 11, BTN_LEFT, true, 50);
        assert_eq!(ui.click_count(), 2);
        ui.mouse_button_time(11, 11, BTN_LEFT, false, 80);
        ui.mouse_button_time(11, 11, BTN_LEFT, true, 120);
        assert_eq!(ui.click_count(), 3);
        ui.mouse_button_time(11, 11, BTN_LEFT, false, 150);
        ui.mouse_button_time(11, 11, BTN_LEFT, true, 200);
        assert_eq!(ui.click_count(), 1);

        ui.active_id.set("drag_item");
        ui.scroll_drag_id.set("sb");
        ui.resize_id.set("split");
        ui.text_dragging = true;
        ui.mouse_button_time(11, 11, BTN_RIGHT, true, 210);
        ui.mouse_button_time(11, 11, BTN_LEFT, false, 220);
        let mut fb = make_fb(100, 100);
        ui.frame(Canvas::new(&mut fb, 100, 100, 100, 1), 220, |_| {});
        assert!(ui.active_id.is_empty());
        assert!(ui.scroll_drag_id.is_empty());
        assert!(ui.resize_id.is_empty());
        assert!(!ui.text_dragging);
        assert!(ui.mouse_down(BTN_RIGHT));
    }

    #[test]
    fn focus_cycling_skips_list_items_and_respects_layer() {
        let mut ui = Ui::new();
        let mut fb = make_fb(300, 200);
        let render = |ui: &mut Ui, fb: &mut [u32]| {
            ui.frame(Canvas::new(fb, 300, 200, 300, 1), 0, |f| {
                f.add_node(
                    "b1",
                    "B1",
                    WidgetKind::Button,
                    Rect::new(0, 0, 50, 20),
                    true,
                );
                f.add_node(
                    "li",
                    "LI",
                    WidgetKind::ListItem,
                    Rect::new(0, 20, 50, 20),
                    true,
                );
                f.add_node(
                    "b2",
                    "B2",
                    WidgetKind::Button,
                    Rect::new(0, 40, 50, 20),
                    true,
                );
            });
        };
        render(&mut ui, &mut fb);
        ui.key(KEY_TAB, 0, "");
        render(&mut ui, &mut fb);
        assert_eq!(ui.focused_id(), "b1");
        ui.key(KEY_TAB, 0, "");
        render(&mut ui, &mut fb);
        assert_eq!(ui.focused_id(), "b2");
        ui.key(KEY_TAB, MOD_SHIFT, "");
        render(&mut ui, &mut fb);
        assert_eq!(ui.focused_id(), "b1");
    }

    #[test]
    fn shortcut_protects_focused_text_input() {
        let mut ui = Ui::new();
        let mut fb = make_fb(300, 200);
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 0, |f| {
            f.add_node(
                "ti",
                "",
                WidgetKind::TextInput,
                Rect::new(0, 0, 100, 24),
                true,
            );
        });
        ui.set_focus("ti");
        ui.key(b'c' as u32, MOD_CTRL, "");
        assert!(!ui.shortcut(b'c' as u32, MOD_CTRL));
        ui.key(b'z' as u32, MOD_CTRL, "");
        assert!(!ui.shortcut(b'z' as u32, MOD_CTRL));
        ui.key(b's' as u32, MOD_CTRL, "");
        assert!(ui.shortcut(b's' as u32, MOD_CTRL));
        assert!(!ui.shortcut(b's' as u32, MOD_CTRL));
        ui.key(b'a' as u32, 0, "a");
        assert!(!ui.shortcut(b'a' as u32, 0));
        ui.key(KEY_ESCAPE, 0, "");
        assert!(ui.shortcut(KEY_ESCAPE, 0));
    }

    #[test]
    fn anim_easing_and_toast_timer() {
        let mut ui = Ui::new();
        let mut a = Anim::new(0.0);
        ui.set_time(100);
        let v0 = ui.anim_step(&mut a, 1.0, 200, Ease::OutQuad);
        assert!((v0 - 0.0).abs() < 1e-5);
        assert!(a.active);
        assert_eq!(ui.next_timer_ms(), 16);

        ui.set_time(200);
        let v1 = ui.anim_step(&mut a, 1.0, 200, Ease::OutQuad);
        assert!((v1 - 0.75).abs() < 1e-5);

        ui.set_time(300);
        let v2 = ui.anim_step(&mut a, 1.0, 200, Ease::OutQuad);
        assert!((v2 - 1.0).abs() < 1e-5);
        assert!(!a.active);

        ui.next_timer_ms = -1;
        ui.toast("Saved", 500);
        assert_eq!(ui.next_timer_ms(), 500);
        let mut fb = make_fb(300, 200);
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 400, |_| {});
        assert!(ui.find_node("_toast").is_some());
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 850, |_| {});
        assert!(ui.find_node("_toast").is_none());
    }

    #[test]
    fn dnd_and_drop_files_and_mouse_move_cache() {
        let mut ui = Ui::new();
        let mut fb = make_fb(300, 200);
        let src_r = Rect::new(10, 10, 60, 30);
        let dst_r = Rect::new(120, 10, 80, 40);

        ui.mouse_button_time(20, 20, BTN_LEFT, true, 10);
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 10, |f| {
            assert!(!f.dnd_source("src", src_r, "item", b"hello", "Hello"));
        });
        ui.mouse_move(140, 25);
        let mut outcome = DndTargetOutcome::default();
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 20, |f| {
            assert!(f.dnd_source("src", src_r, "item", b"hello", "Hello"));
            outcome = f.dnd_target("dst", dst_r, "item");
        });
        assert!(outcome.hovered);
        assert!(!outcome.dropped);

        ui.mouse_button_time(140, 25, BTN_LEFT, false, 30);
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 30, |f| {
            outcome = f.dnd_target("dst", dst_r, "item");
        });
        assert!(outcome.dropped);
        assert_eq!(ui.dnd_payload(), b"");

        ui.drop_files(140, 25, "/tmp/test.txt");
        let mut dropped = String::new();
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 40, |f| {
            assert!(f.take_drop(dst_r, &mut dropped));
        });
        assert_eq!(dropped, "/tmp/test.txt");

        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 50, |f| {
            f.button("btn1", "OK", BtnStyle::Normal);
        });
        let br = ui.find_node("btn1").unwrap().rect;
        ui.mouse_move(290, 190);
        assert!(!ui.mouse_move(291, 190));
        assert!(ui.mouse_move(br.x + 1, br.y + 1));

        ui.set_focus("btn1");
        ui.key(KEY_RETURN, 0, "");
        let mut activated = false;
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 60, |f| {
            activated = f.button("btn1", "OK", BtnStyle::Normal);
        });
        assert!(activated);

        ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));
        assert!(ui.clipboard_write("abc"));
        let mut clip_out = String::new();
        assert!(ui.clipboard_read(&mut clip_out));
        assert_eq!(clip_out, "abc");
    }

    #[test]
    fn modal_overlay_isolation_ime_and_steady_state_caps() {
        let mut ui = Ui::new();
        let mut fb = make_fb(300, 200);
        ui.prev_modal_active = true;
        ui.scroll_xy(3.0, -4.0);
        ui.mouse_button_time(20, 20, BTN_LEFT, true, 10);
        ui.drop_files(20, 20, "/tmp/a.png");

        let mut bg_clicked = false;
        let mut bg_drop = false;
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 10, |f| {
            assert!(f.ui.modal_input_stashed);
            assert_eq!(f.ui.scroll_delta_x, 0.0);
            assert_eq!(f.ui.stash_scroll_delta_x, 3.0);
            bg_clicked = f.button("bg_btn", "BG", BtnStyle::Normal);
            let mut s = String::new();
            bg_drop = f.take_drop(Rect::new(0, 0, 100, 100), &mut s);
        });
        assert!(!bg_clicked);
        assert!(!bg_drop);

        ui.prev_overlay_count = 1;
        ui.prev_overlay_rects[0] = Rect::new(0, 0, 100, 50);
        ui.mouse_button_time(10, 10, BTN_LEFT, true, 20);
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 20, |f| {
            assert!(!f.button("under_ov", "Under", BtnStyle::Normal));
        });
        ui.prev_overlay_count = 0;

        ui.ime_preedit("hello日本語", 0, 5);
        assert_eq!(ui.ime_preedit.as_str(), "hello日本語");
        ui.ime_commit("世界");
        assert!(ui.ime_preedit.is_empty());
        assert_eq!(ui.ime_commit.as_str(), "世界");
        assert!(!ui.has_key);

        let nodes_cap = ui.nodes.capacity();
        let stack_cap = ui.stack.capacity();
        let hit_cap = ui.core_rt.hit_items.capacity();
        for t in 0..10 {
            ui.mouse_move(10 + t, 10 + t);
            ui.frame(
                Canvas::new(&mut fb, 300, 200, 300, 1),
                100 + t as i64,
                |f| {
                    f.col("v", 0, 0, 4, 4, |f| {
                        f.label("l1", "Row", 0);
                        let _ = f.button("b1", "Click", BtnStyle::Normal);
                    });
                },
            );
        }
        assert_eq!(ui.nodes.capacity(), nodes_cap);
        assert_eq!(ui.stack.capacity(), stack_cap);
        assert_eq!(ui.core_rt.hit_items.capacity(), hit_cap);

        let old_gen = ui.ui_gen;
        ui.reset();
        assert_ne!(ui.ui_gen, old_gen);
        assert!(ui.nodes().is_empty());
    }

    #[test]
    fn frame_toast_uses_current_now_ms() {
        let mut ui = Ui::new();
        let mut fb = make_fb(300, 200);
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 1000, |f| {
            f.toast("Hi", 250);
        });
        assert_eq!(ui.toast_msg.as_str(), "Hi");
        assert_eq!(ui.toast_until_ms, 1250);
        assert!(ui.find_node("_toast").is_some());
        ui.frame(Canvas::new(&mut fb, 300, 200, 300, 1), 1250, |_| {});
        assert!(ui.find_node("_toast").is_none());
    }
}
