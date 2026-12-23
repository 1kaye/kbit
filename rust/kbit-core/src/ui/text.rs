use crate::types::{Rect, TextAreaOpts, TextInputOpts};
use crate::ui::UiFrame;

#[derive(Default)]
pub(crate) struct TextRuntime {}

impl TextRuntime {
    #[allow(dead_code)]
    pub(crate) fn reset(&mut self) {}
}

#[allow(dead_code)]
pub(crate) fn utf8_prev_byte(s: &str, pos: usize) -> usize {
    let bytes = s.as_bytes();
    let mut p = pos.min(bytes.len());
    if p == 0 {
        return 0;
    }
    p -= 1;
    while p > 0 && (bytes[p] & 0xC0) == 0x80 {
        p -= 1;
    }
    p
}

#[allow(dead_code)]
pub(crate) fn utf8_next_byte(s: &str, pos: usize) -> usize {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut p = pos.min(len);
    if p >= len {
        return len;
    }
    p += 1;
    while p < len && (bytes[p] & 0xC0) == 0x80 {
        p += 1;
    }
    p
}

#[allow(dead_code)]
pub(crate) fn utf8_prev_word(s: &str, pos: usize) -> usize {
    let bytes = s.as_bytes();
    let mut p = pos.min(bytes.len());
    while p > 0 && bytes[p - 1].is_ascii_whitespace() {
        p -= 1;
    }
    while p > 0 && !bytes[p - 1].is_ascii_whitespace() {
        p = utf8_prev_byte(s, p);
    }
    p
}

#[allow(dead_code)]
pub(crate) fn utf8_next_word(s: &str, pos: usize) -> usize {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut p = pos.min(len);
    while p < len && !bytes[p].is_ascii_whitespace() {
        p = utf8_next_byte(s, p);
    }
    while p < len && bytes[p].is_ascii_whitespace() {
        p += 1;
    }
    p
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    #[allow(dead_code)]
    pub(crate) fn set_ime_rect(&mut self, r: Rect) {
        self.ui.ime_want_active = true;
        self.ui.ime_rect = r;
    }

    pub fn label_selectable(&mut self, id: &str, text: &str, color: u32) -> bool {
        let _ = (id, text, color);
        false
    }

    pub fn text_view(&mut self, id: &str, text: &str, h_px: i32, scroll_px: &mut i32) -> bool {
        let _ = (id, text, h_px, scroll_px);
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_area(
        &mut self,
        id: &str,
        buf: &mut String,
        max_bytes: usize,
        h_px: i32,
        scroll_px: &mut i32,
        opts: &TextAreaOpts<'_>,
    ) -> bool {
        let _ = (id, buf, max_bytes, h_px, scroll_px, opts);
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_input(
        &mut self,
        id: &str,
        buf: &mut String,
        max_bytes: usize,
        placeholder: Option<&str>,
        width_log: i32,
        out_submitted: Option<&mut bool>,
    ) -> bool {
        let opts = TextInputOpts {
            placeholder,
            ..TextInputOpts::default()
        };
        self.text_input_ex(id, buf, max_bytes, width_log, &opts, out_submitted)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_input_ex(
        &mut self,
        id: &str,
        buf: &mut String,
        max_bytes: usize,
        width_log: i32,
        opts: &TextInputOpts<'_>,
        out_submitted: Option<&mut bool>,
    ) -> bool {
        let _ = (id, buf, max_bytes, width_log, opts, out_submitted);
        false
    }
}
