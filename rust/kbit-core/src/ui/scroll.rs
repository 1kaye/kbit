use crate::types::{Rect, ScrollAreaState, ScrollState, TableCol, TableSort, TableState};
use crate::ui::{SbLayout, UiFrame};

#[derive(Default)]
pub(crate) struct ScrollRuntime {}

#[allow(dead_code)]
pub(crate) fn sb_rects(outer: Rect, scale: i32, need_v: bool, need_h: bool) -> SbLayout {
    let _ = (outer, scale, need_v, need_h);
    SbLayout::default()
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    #[allow(dead_code, clippy::too_many_arguments)]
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
        let _ = (sb_id, track, horiz, total_px, view_px, scroll_io, layer);
        false
    }

    #[allow(dead_code, clippy::too_many_arguments)]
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
        let _ = (sb_id, track, horiz, total_px, view_px, scroll_px, layer);
    }

    #[allow(dead_code, clippy::too_many_arguments)]
    pub(crate) fn apply_wheel(
        &mut self,
        area: Rect,
        horiz: bool,
        step_px: f64,
        max_scroll: i64,
        scroll_io: &mut i64,
        layer: i32,
    ) -> bool {
        let _ = (area, horiz, step_px, max_scroll, scroll_io, layer);
        false
    }

    #[allow(dead_code)]
    pub(crate) fn list_nav(
        &mut self,
        count: i32,
        page: i32,
        sel_io: &mut i32,
        out_activated: Option<&mut bool>,
    ) -> bool {
        let _ = (count, page, sel_io, out_activated);
        false
    }

    pub fn scroll_list_begin(
        &mut self,
        id: &str,
        st: &mut ScrollState,
        item_count: i32,
        item_h_log: i32,
        h_px: i32,
    ) {
        let _ = (id, st, item_count, item_h_log, h_px);
    }

    pub fn scroll_section(&mut self, title: &str) {
        let _ = title;
    }

    pub fn scroll_list_item(
        &mut self,
        st: &mut ScrollState,
        idx: i32,
        id: &str,
        label: &str,
        out_rect: Option<&mut Rect>,
        out_clicked: Option<&mut bool>,
        out_hovered: Option<&mut bool>,
    ) -> bool {
        let _ = (st, idx, id, label, out_rect, out_clicked, out_hovered);
        false
    }

    pub fn scroll_list_end(&mut self, st: &mut ScrollState) {
        let _ = st;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn scroll_area_begin(
        &mut self,
        id: &str,
        st: &mut ScrollAreaState,
        w_px: i32,
        h_px: i32,
        content_w: i32,
        content_h: i32,
    ) -> bool {
        let _ = (id, st, w_px, h_px, content_w, content_h);
        false
    }

    pub fn scroll_area_end(&mut self, st: &mut ScrollAreaState) {
        let _ = st;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn table_begin(
        &mut self,
        id: &str,
        st: &mut TableState,
        cols: &mut [TableCol<'_>],
        scroll_px: &mut i32,
        content_h: i32,
        sort_io: Option<&mut TableSort>,
        h_px: i32,
    ) -> bool {
        let _ = (id, st, cols, scroll_px, content_h, sort_io, h_px);
        false
    }

    pub fn table_row_begin(
        &mut self,
        st: &mut TableState,
        row_idx: i32,
        row_h_log: i32,
        selected: bool,
        clicked_out: Option<&mut bool>,
    ) -> bool {
        let _ = (st, row_idx, row_h_log, selected, clicked_out);
        false
    }

    pub fn table_cell(&self, st: &TableState, col_idx: usize) -> Rect {
        let _ = (st, col_idx);
        Rect::ZERO
    }

    pub fn table_row_end(&mut self, st: &mut TableState) {
        let _ = st;
    }

    pub fn table_end(
        &mut self,
        st: &mut TableState,
        scroll_px: &mut i32,
        scroll_x: Option<&mut i32>,
    ) {
        let _ = (st, scroll_px, scroll_x);
    }

    pub fn table_nav(
        &mut self,
        st: &mut TableState,
        row_count: i32,
        row_h_px: i32,
        sel_row_io: &mut i32,
        out_activated: Option<&mut bool>,
    ) -> bool {
        let _ = (st, row_count, row_h_px, sel_row_io, out_activated);
        false
    }

    pub fn table_set_scroll_x(st: &mut TableState, scroll_x: i32) {
        st.scroll_x = scroll_x;
    }
}
