use crate::types::{
    Anim, BTN_LEFT, Canvas, Clipboard, Cursor, DropFilesStr, Ease, IdStr, ImeStr, KeyUtf8Str,
    LabelStr, Layout, Node, Rect, Theme, ToastStr, UI_MAX_NODES, UI_MAX_STACK,
    UI_OVERLAY_STACK_MAX, WidgetKind, btn_bit,
};
use crate::ui::{DndTargetOutcome, InteractResult, Ui, UiFrame};
use std::sync::atomic::{AtomicU32, Ordering};

static UI_GEN_SEQ: AtomicU32 = AtomicU32::new(1);

#[derive(Default)]
pub(crate) struct CoreRuntime {
    pub(crate) frame_seq: u32,
}

impl CoreRuntime {
    pub(crate) fn reset(&mut self) {
        self.frame_seq = self.frame_seq.wrapping_add(1);
    }
}

impl Ui {
    pub fn new() -> Self {
        let gen_id = UI_GEN_SEQ.fetch_add(1, Ordering::Relaxed).max(1);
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
            core_rt: CoreRuntime::default(),
            text_rt: super::text::TextRuntime::default(),
            scroll_rt: super::scroll::ScrollRuntime::default(),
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

    pub fn begin<'ui, 'fb>(&'ui mut self, canvas: Canvas<'fb>, now_ms: i64) -> UiFrame<'ui, 'fb> {
        self.now_ms = now_ms;
        self.core_rt.reset();
        self.overlay_rt.begin_frame();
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

    pub fn mouse_move(&mut self, x: i32, y: i32) -> bool {
        let _ = (x, y);
        false
    }

    pub fn mouse_button(&mut self, x: i32, y: i32, btn: u32, pressed: bool) {
        self.mouse_button_time(x, y, btn, pressed, self.now_ms as u32);
    }

    pub fn mouse_button_time(&mut self, x: i32, y: i32, btn: u32, pressed: bool, time_ms: u32) {
        let _ = (x, y, btn, pressed, time_ms);
    }

    pub fn mouse_leave(&mut self) {}

    pub fn scroll(&mut self, delta_y: f64) {
        self.scroll_xy(0.0, delta_y);
    }

    pub fn scroll_xy(&mut self, delta_x: f64, delta_y: f64) {
        let _ = (delta_x, delta_y);
    }

    pub fn key(&mut self, keysym: u32, mods: u32, utf8: &str) {
        let _ = (keysym, mods, utf8);
    }

    pub fn shortcut(&mut self, keysym: u32, mods: u32) -> bool {
        let _ = (keysym, mods);
        false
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
    }

    #[inline(always)]
    pub fn focused_id(&self) -> &str {
        self.focus_id.as_str()
    }

    pub fn clear_focus(&mut self) {
        self.set_focus_id("");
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
        self.next_timer_ms as i64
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
        let _ = (utf8, c0, c1);
    }

    pub fn ime_commit(&mut self, utf8: &str) {
        let _ = utf8;
    }

    pub fn drop_files(&mut self, x: i32, y: i32, uri_or_paths: &str) {
        let _ = (x, y, uri_or_paths);
    }

    pub fn anim_step(&mut self, a: &mut Anim, target: f32, duration_ms: i32, ease: Ease) -> f32 {
        let _ = (target, duration_ms, ease);
        a.val
    }

    #[inline(always)]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn find_node(&self, id: &str) -> Option<&Node> {
        let _ = id;
        None
    }

    pub fn toast_show(&mut self, msg: &str, duration_ms: i64, now_ms: i64) {
        let _ = (msg, duration_ms, now_ms);
    }

    #[inline(always)]
    pub fn dnd_payload(&self) -> &[u8] {
        &self.dnd_data
    }

    #[allow(dead_code)]
    pub(crate) fn make_id(&mut self, id: &str) -> IdStr {
        let _ = id;
        IdStr::new()
    }

    #[allow(dead_code)]
    pub(crate) fn cur_layout(&self) -> Option<&Layout> {
        self.stack.last()
    }

    #[allow(dead_code)]
    pub(crate) fn cur_layout_mut(&mut self) -> Option<&mut Layout> {
        self.stack.last_mut()
    }

    pub(crate) fn set_focus_id(&mut self, id: &str) {
        self.focus_id.set(id);
    }

    #[allow(dead_code)]
    pub(crate) fn is_focused(&self, id: &str) -> bool {
        !id.is_empty() && self.focus_id.eq_str(id)
    }

    #[allow(dead_code)]
    pub(crate) fn schedule_timer(&mut self, delay_ms: i32) {
        if delay_ms < 0 {
            return;
        }
        if self.next_timer_ms < 0 || delay_ms < self.next_timer_ms {
            self.next_timer_ms = delay_ms;
        }
    }

    #[allow(dead_code)]
    #[inline(always)]
    pub(crate) fn left_drag_held(&self) -> bool {
        self.mouse_down(BTN_LEFT) && !self.mouse_released(BTN_LEFT)
    }
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub fn end(mut self) {
        self.overlay_draw_deferred();
        self.dnd_draw_ghost();
        self.toast_draw();
    }

    pub fn take_drop(&mut self, r: Rect, out: &mut String) -> bool {
        let _ = (r, out);
        false
    }

    pub fn dnd_source(
        &mut self,
        id: &str,
        r: Rect,
        dnd_type: &str,
        data: &[u8],
        label: &str,
    ) -> bool {
        let _ = (id, r, dnd_type, data, label);
        false
    }

    pub fn dnd_target(&mut self, id: &str, r: Rect, accept_type: &str) -> DndTargetOutcome {
        let _ = (id, r, accept_type);
        DndTargetOutcome::default()
    }

    pub fn toast_draw(&mut self) {}

    #[allow(dead_code)]
    pub(crate) fn add_node(
        &mut self,
        id: &str,
        label: &str,
        kind: WidgetKind,
        r: Rect,
        interactive: bool,
    ) -> Option<usize> {
        let _ = (id, label, kind, r, interactive);
        None
    }

    #[allow(dead_code)]
    pub(crate) fn hit_visible(&self, r: Rect) -> bool {
        self.hit_visible_layer(r, self.layer())
    }

    #[allow(dead_code)]
    pub(crate) fn hit_visible_layer(&self, r: Rect, layer: i32) -> bool {
        let _ = (r, layer);
        false
    }

    #[allow(dead_code, clippy::too_many_arguments)]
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
        let _ = (id, label, kind, r, enabled, key_activate, set_cursor);
        InteractResult::default()
    }

    #[allow(dead_code)]
    pub(crate) fn cycle_focus(&mut self, reverse: bool) {
        let _ = reverse;
    }

    #[allow(dead_code)]
    pub(crate) fn draw_shadow_box(&mut self, r: Rect, bg: u32, bdr: u32) {
        let _ = (r, bg, bdr);
    }

    pub(crate) fn dnd_draw_ghost(&mut self) {}
}
