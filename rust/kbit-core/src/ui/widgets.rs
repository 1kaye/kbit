use crate::types::{BtnStyle, CsdAction};
use crate::ui::UiFrame;

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub fn label(&mut self, id: &str, text: &str, color: u32) {
        let _ = (id, text, color);
    }

    pub fn label_centered(&mut self, id: &str, text: &str, color: u32) {
        let _ = (id, text, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn badge(
        &mut self,
        id: &str,
        text: &str,
        fg: u32,
        bg: u32,
        bdr: u32,
        clickable: bool,
    ) -> bool {
        let _ = (id, text, fg, bg, bdr, clickable);
        false
    }

    pub fn button(&mut self, id: &str, label: &str, style: BtnStyle) -> bool {
        let _ = (id, label, style);
        false
    }

    pub fn toggle(&mut self, id: &str, label: &str, val: &mut bool) -> bool {
        let _ = (id, label, val);
        false
    }

    pub fn checkbox(&mut self, id: &str, label: &str, val: &mut bool) -> bool {
        let _ = (id, label, val);
        false
    }

    pub fn radio(&mut self, id: &str, label: &str, val: &mut i32, option_val: i32) -> bool {
        let _ = (id, label, val, option_val);
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stepper_i(
        &mut self,
        id: &str,
        label: &str,
        val: &mut i32,
        min_v: i32,
        max_v: i32,
        step: i32,
    ) -> bool {
        let _ = (id, label, val, min_v, max_v, step);
        false
    }

    pub fn chip(
        &mut self,
        id: &str,
        label: &str,
        selected: bool,
        removable: bool,
        removed_out: Option<&mut bool>,
    ) -> bool {
        let _ = (id, label, selected, removable, removed_out);
        false
    }

    pub fn accordion_begin(&mut self, id: &str, title: &str, open: &mut bool) -> bool {
        let _ = (id, title, open);
        false
    }

    pub fn accordion_end(&mut self) {}

    pub fn tabs(&mut self, id: &str, labels: &[&str], active_idx: &mut usize) -> bool {
        let _ = (id, labels, active_idx);
        false
    }

    pub fn pills(&mut self, id: &str, labels: &[&str], active_idx: &mut usize) -> bool {
        let _ = (id, labels, active_idx);
        false
    }

    pub fn select(&mut self, id: &str, label: &str, options: &[&str], idx: &mut usize) -> bool {
        let _ = (id, label, options, idx);
        false
    }

    pub fn kv_row(
        &mut self,
        id: &str,
        key: &str,
        val: &str,
        val_color: u32,
        clickable: bool,
    ) -> bool {
        let _ = (id, key, val, val_color, clickable);
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn slider_f(
        &mut self,
        id: &str,
        label: &str,
        val: &mut f32,
        min_v: f32,
        max_v: f32,
        width_log: i32,
    ) -> bool {
        let _ = (id, label, val, min_v, max_v, width_log);
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn slider_i(
        &mut self,
        id: &str,
        label: &str,
        val: &mut i32,
        min_v: i32,
        max_v: i32,
        width_log: i32,
    ) -> bool {
        let _ = (id, label, val, min_v, max_v, width_log);
        false
    }

    pub fn progress(
        &mut self,
        id: &str,
        frac: f32,
        height_log: i32,
        fill_rgb: u32,
        label: Option<&str>,
    ) {
        let _ = (id, frac, height_log, fill_rgb, label);
    }

    pub fn csd_titlebar(&mut self, title: &str, maximized: bool) -> CsdAction {
        let _ = (title, maximized);
        CsdAction::None
    }
}
