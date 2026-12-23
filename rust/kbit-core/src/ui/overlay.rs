use crate::types::{Canvas, CanvasMeta, Rect};
use crate::ui::UiFrame;

#[derive(Default)]
pub(crate) struct OverlayRuntime {}

impl OverlayRuntime {
    pub(crate) fn begin_frame(&mut self) {}

    #[allow(dead_code)]
    pub(crate) fn reset(&mut self) {}

    #[inline(always)]
    pub(crate) fn has_active_redirect(&self) -> bool {
        false
    }

    #[inline(always)]
    pub(crate) fn active_canvas_meta(&self) -> Option<CanvasMeta> {
        None
    }

    pub(crate) fn with_redirect_canvas<R>(&mut self, f: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let mut empty = [];
        let mut c = Canvas::new(&mut empty, 0, 0, 0, 1);
        f(&mut c)
    }

    #[inline(always)]
    pub(crate) fn clip_redirect(&mut self, r: Rect) -> Option<Rect> {
        let _ = r;
        None
    }

    #[inline(always)]
    pub(crate) fn unclip_redirect(&mut self, prev: Rect) -> bool {
        let _ = prev;
        false
    }
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub(crate) fn overlay_draw_deferred(&mut self) {}

    #[allow(dead_code)]
    pub(crate) fn overlay_push_layer(&mut self, id: &str, r: Rect) {
        let _ = (id, r);
    }

    #[allow(dead_code)]
    pub(crate) fn overlay_pop_layer(&mut self) {}

    pub fn modal_begin(&mut self, id: &str, title: &str, w_log: i32, h_log: i32) {
        let _ = (id, title, w_log, h_log);
    }

    pub fn modal_end(&mut self) {}

    pub fn popover_begin(
        &mut self,
        id: &str,
        anchor: Rect,
        w_log: i32,
        h_log: i32,
        open: &mut bool,
    ) -> bool {
        let _ = (id, anchor, w_log, h_log, open);
        false
    }

    pub fn popover_end(&mut self) {}

    pub fn context_menu_begin(
        &mut self,
        id: &str,
        open: &mut bool,
        ax: &mut i32,
        ay: &mut i32,
        w_log: i32,
    ) -> bool {
        let _ = (id, open, ax, ay, w_log);
        false
    }

    pub fn context_menu_item(
        &mut self,
        label: &str,
        shortcut: Option<&str>,
        disabled: bool,
    ) -> bool {
        let _ = (label, shortcut, disabled);
        false
    }

    pub fn context_menu_sep(&mut self) {}

    pub fn context_menu_end(&mut self, open: &mut bool) {
        let _ = open;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dropdown(
        &mut self,
        id: &str,
        label: &str,
        options: &[&str],
        idx: &mut usize,
        open: &mut bool,
    ) -> bool {
        let _ = (id, label, options, idx, open);
        false
    }

    pub fn tooltip(&mut self, target: Rect, text: &str) {
        let _ = (target, text);
    }
}
