use crate::types::{LintIssue, Node};
use crate::ui::{Ui, UiFrame};
use std::path::Path;

pub struct TestHarness {
    pub px: Vec<u32>,
    pub w: i32,
    pub h: i32,
    pub scale: i32,
    pub now_ms: i64,
    pub ui: Ui,
}

impl TestHarness {
    pub fn new(w: i32, h: i32, scale: i32) -> Option<Self> {
        let _ = (w, h, scale);
        None
    }

    pub fn resize(&mut self, w: i32, h: i32, scale: i32) -> bool {
        let _ = (w, h, scale);
        false
    }

    pub fn frame<F>(&mut self, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = draw;
    }

    pub fn find(&self, id: &str) -> Option<&Node> {
        self.ui.find_node(id)
    }

    pub fn click<F>(&mut self, id: &str, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (id, draw);
        false
    }

    pub fn click_xy<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, draw);
    }

    pub fn move_to<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, draw);
    }

    pub fn mouse_down<F>(&mut self, x: i32, y: i32, btn: u32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, btn, draw);
    }

    pub fn mouse_up<F>(&mut self, x: i32, y: i32, btn: u32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, btn, draw);
    }

    pub fn rclick<F>(&mut self, id: &str, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (id, draw);
        false
    }

    pub fn rclick_xy<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, draw);
    }

    pub fn mclick_xy<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, draw);
    }

    pub fn dblclick<F>(&mut self, id: &str, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (id, draw);
        false
    }

    pub fn dblclick_xy<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, draw);
    }

    pub fn tripleclick_xy<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x, y, draw);
    }

    pub fn drag<F>(&mut self, id: &str, to_frac_x: f32, to_frac_y: f32, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (id, to_frac_x, to_frac_y, draw);
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn drag_xy<F>(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, steps: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (x0, y0, x1, y1, steps, draw);
    }

    pub fn key<F>(&mut self, keysym: u32, mods: u32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (keysym, mods, draw);
    }

    pub fn type_text<F>(&mut self, utf8: &str, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (utf8, draw);
    }

    pub fn scroll<F>(&mut self, id: Option<&str>, delta_y: f64, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (id, delta_y, draw);
        false
    }

    pub fn hscroll<F>(&mut self, id: Option<&str>, dx: f64, dy: f64, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let _ = (id, dx, dy, draw);
        false
    }

    pub fn advance_ms(&mut self, delta_ms: i64) {
        self.now_ms = self.now_ms.saturating_add(delta_ms);
        self.ui.set_time(self.now_ms);
    }

    pub fn lint(&self, max_issues: usize) -> Vec<LintIssue> {
        lint(&self.ui, max_issues)
    }

    pub fn tree_json(&self) -> String {
        tree_json(&self.ui)
    }
}

pub fn tree_json(ui: &Ui) -> String {
    let _ = ui;
    String::new()
}

pub fn lint(ui: &Ui, max_issues: usize) -> Vec<LintIssue> {
    let mut out = Vec::new();
    lint_into(ui, &mut out, max_issues);
    out
}

pub fn lint_into(ui: &Ui, out: &mut Vec<LintIssue>, max_issues: usize) -> usize {
    let _ = (ui, out, max_issues);
    0
}

pub fn capabilities_json() -> String {
    String::new()
}

pub fn png_write(path: &Path, xrgb: &[u32], w: i32, h: i32, stride_px: i32) -> bool {
    let _ = (path, xrgb, w, h, stride_px);
    false
}
