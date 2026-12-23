pub mod core;
pub mod layout;
pub mod overlay;
pub mod scroll;
pub mod text;
pub mod widgets;

use crate::types::{
    Canvas, CanvasMeta, Clipboard, Cursor, DndTypeStr, DropFilesStr, IdStr, ImeStr, KeyUtf8Str,
    LabelStr, Layout, Node, Rect, Theme, ToastStr, UI_OVERLAY_STACK_MAX,
};
use std::ops::{Deref, DerefMut};

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InteractResult {
    pub node_idx: Option<usize>,
    pub hovered: bool,
    pub focused: bool,
    pub clicked: bool,
    pub activated: bool,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SbLayout {
    pub sb_thick: i32,
    pub view: Rect,
    pub vtrack: Rect,
    pub htrack: Rect,
    pub show_v: bool,
    pub show_h: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DndTargetOutcome {
    pub dropped: bool,
    pub hovered: bool,
}

pub struct Ui {
    pub theme: Theme,
    pub now_ms: i64,

    pub mouse_x: i32,
    pub mouse_y: i32,
    pub mouse_prev_x: i32,
    pub mouse_prev_y: i32,
    pub mouse_in: bool,
    pub mouse_down: bool,
    pub mouse_pressed: bool,
    pub mouse_released: bool,
    pub mouse_down_mask: u32,
    pub mouse_pressed_mask: u32,
    pub mouse_released_mask: u32,
    pub drag_start_x: i32,
    pub drag_start_y: i32,
    pub drag_button: u32,
    pub click_count: i32,
    pub last_click_ms: i64,
    pub last_click_x: i32,
    pub last_click_y: i32,
    pub last_click_btn: u32,
    pub scroll_delta: f64,
    pub scroll_delta_x: f64,
    pub key_sym: u32,
    pub key_mods: u32,
    pub key_utf8: KeyUtf8Str,
    pub has_key: bool,
    pub key_consumed: bool,

    pub focus_id: IdStr,
    pub active_id: IdStr,
    pub caret_pos: i32,
    pub text_select_all: bool,
    pub sel_id: IdStr,
    pub sel_anchor: i32,
    pub sel_head: i32,
    pub text_scroll_x: i32,
    pub text_dragging: bool,
    pub text_focus_select_all: bool,
    pub cursor: Cursor,
    pub wants_redraw: bool,
    pub dirty_hint: bool,

    pub clipboard: Option<Box<dyn Clipboard>>,
    pub primary: Option<Box<dyn Clipboard>>,

    pub scroll_drag_id: IdStr,
    pub scroll_drag_offset: i32,
    pub scroll_drag_start_off: i32,
    pub resize_id: IdStr,
    pub resize_start_val: f32,
    pub resize_start_px: i32,

    pub modal_depth: i32,
    pub modal_active: bool,
    pub prev_modal_active: bool,
    pub modal_input_stashed: bool,
    pub stash_mouse_pressed: bool,
    pub stash_has_key: bool,
    pub stash_scroll_delta: f64,
    pub stash_scroll_delta_x: f64,
    pub stash_mouse_pressed_mask: u32,
    pub stash_mouse_released_mask: u32,

    pub overlay_depth: i32,
    pub overlay_id: IdStr,
    pub overlay_x: i32,
    pub overlay_y: i32,
    pub overlay_w: i32,
    pub overlay_h: i32,
    pub overlay_hit_block: bool,
    pub prev_overlay_active: bool,
    pub overlay_stack: [Rect; UI_OVERLAY_STACK_MAX],
    pub overlay_stack_id: [IdStr; UI_OVERLAY_STACK_MAX],
    pub prev_overlay_rects: [Rect; UI_OVERLAY_STACK_MAX],
    pub prev_overlay_count: usize,

    pub tooltip_id: IdStr,
    pub tooltip_hover_ms: i64,
    pub tooltip_x: i32,
    pub tooltip_y: i32,

    pub toast_msg: ToastStr,
    pub toast_until_ms: i64,

    pub stack: Vec<Layout>,
    pub stack_overflow_depth: i32,
    pub nodes: Vec<Node>,
    pub node_overflow_count: i32,
    pub auto_id_seq: i32,

    pub next_timer_ms: i32,

    pub ime_preedit: ImeStr,
    pub ime_preedit_c0: i32,
    pub ime_preedit_c1: i32,
    pub ime_want_active: bool,
    pub ime_rect: Rect,

    pub dnd_type: DndTypeStr,
    pub dnd_data: Vec<u8>,
    pub dnd_label: LabelStr,
    pub dnd_src_id: IdStr,
    pub dnd_active: bool,
    pub dnd_dropped: bool,
    pub drop_files: DropFilesStr,
    pub drop_x: i32,
    pub drop_y: i32,
    pub has_drop_files: bool,

    pub table_focus_id: IdStr,
    pub ui_gen: u32,

    pub(crate) core_rt: core::CoreRuntime,
    #[allow(dead_code)]
    pub(crate) text_rt: text::TextRuntime,
    #[allow(dead_code)]
    pub(crate) scroll_rt: scroll::ScrollRuntime,
    pub(crate) overlay_rt: overlay::OverlayRuntime,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

pub struct UiFrame<'ui, 'fb> {
    pub ui: &'ui mut Ui,
    pub canvas: Canvas<'fb>,
}

impl<'ui, 'fb> Deref for UiFrame<'ui, 'fb> {
    type Target = Ui;

    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        self.ui
    }
}

impl<'ui, 'fb> DerefMut for UiFrame<'ui, 'fb> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.ui
    }
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    #[inline(always)]
    pub fn canvas_meta(&self) -> CanvasMeta {
        if let Some(meta) = self.ui.overlay_rt.active_canvas_meta() {
            meta
        } else {
            self.canvas.meta()
        }
    }

    #[inline(always)]
    pub fn scale(&self) -> i32 {
        self.canvas_meta().scale.max(1)
    }

    #[inline(always)]
    pub fn sc_px(&self, logical: i32) -> i32 {
        let v = (logical as i64) * (self.scale() as i64);
        v.clamp((i32::MIN / 2) as i64, (i32::MAX / 2) as i64) as i32
    }

    #[inline(always)]
    pub fn layer(&self) -> i32 {
        self.ui.modal_depth + self.ui.overlay_depth
    }

    #[inline(always)]
    pub fn with_canvas<R>(&mut self, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        if self.ui.overlay_rt.has_active_redirect() {
            self.ui.overlay_rt.with_redirect_canvas(f)
        } else {
            f(&mut self.canvas)
        }
    }

    #[inline(always)]
    pub fn clip(&mut self, r: Rect) -> Rect {
        if let Some(prev) = self.ui.overlay_rt.clip_redirect(r) {
            prev
        } else {
            self.canvas.clip(r)
        }
    }

    #[inline(always)]
    pub fn unclip(&mut self, prev: Rect) {
        if !self.ui.overlay_rt.unclip_redirect(prev) {
            self.canvas.unclip(prev);
        }
    }
}
