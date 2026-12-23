use crate::types::{FONT_H, FONT_W, FontBackend, TextStyle, clamp_font_scale};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    static HAS_BACKEND: Cell<bool> = const { Cell::new(false) };
    static BACKEND: RefCell<Option<Rc<dyn FontBackend>>> = const { RefCell::new(None) };
}

pub fn set_backend(backend: Option<Rc<dyn FontBackend>>) {
    let present = backend.is_some();
    BACKEND.with(|cell| {
        *cell.borrow_mut() = backend;
    });
    HAS_BACKEND.with(|flag| flag.set(present));
}

#[inline(always)]
pub fn has_backend() -> bool {
    HAS_BACKEND.with(|flag| flag.get())
}

pub fn with_backend<R>(f: impl FnOnce(&dyn FontBackend) -> R) -> Option<R> {
    if !has_backend() {
        return None;
    }
    BACKEND.with(|cell| cell.borrow().as_deref().map(f))
}

#[inline(always)]
pub const fn clamp_scale(scale: i32) -> i32 {
    clamp_font_scale(scale)
}

pub fn line_height(scale: i32) -> i32 {
    let sc = clamp_scale(scale);
    if let Some(h) = with_backend(|b| b.line_h(sc)) {
        return h.max(1);
    }
    FONT_H * sc
}

pub fn glyph_width(cp: u32, scale: i32) -> i32 {
    let sc = clamp_scale(scale);
    if let Some(w) = with_backend(|b| b.glyph_w(cp, sc)) {
        return w.max(0);
    }
    FONT_W * sc
}

static BLANK_GLYPH: [u8; 16] = [0u8; 16];

pub fn glyph_bitmap(cp: u32) -> &'static [u8; 16] {
    let _ = cp;
    &BLANK_GLYPH
}

pub fn utf8_next(bytes: &[u8]) -> Option<(u32, usize)> {
    let _ = bytes;
    None
}

pub fn char_count(s: &str) -> i32 {
    s.chars().count().min(i32::MAX as usize) as i32
}

pub fn text_width(s: &str, scale: i32) -> i32 {
    text_width_bytes(s.as_bytes(), scale)
}

pub fn text_width_bytes(bytes: &[u8], scale: i32) -> i32 {
    let sc = clamp_scale(scale);
    let _ = (bytes, sc);
    0
}

pub fn x_for_byte(s: &str, byte_pos: i32, scale: i32) -> i32 {
    x_for_byte_n(s.as_bytes(), byte_pos, scale)
}

pub fn x_for_byte_n(bytes: &[u8], byte_pos: i32, scale: i32) -> i32 {
    let _ = (bytes, byte_pos, scale);
    0
}

pub fn byte_for_x(s: &str, target_x: i32, scale: i32) -> i32 {
    byte_for_x_n(s.as_bytes(), target_x, scale)
}

pub fn byte_for_x_n(bytes: &[u8], target_x: i32, scale: i32) -> i32 {
    let _ = (bytes, target_x, scale);
    0
}

pub fn wrap_next(s: &str, max_w: i32, scale: i32, offset: &mut usize) -> Option<usize> {
    let _ = (s, max_w, scale, offset);
    None
}

#[allow(clippy::too_many_arguments)]
pub fn draw_glyph(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    cp: u32,
    fg: u32,
    scale: i32,
) {
    draw_glyph_styled(buf, bw, bh, stride, x, y, cp, fg, scale, TextStyle::NORMAL);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_glyph_styled(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    cp: u32,
    fg: u32,
    scale: i32,
    style: TextStyle,
) {
    let _ = (buf, bw, bh, stride, x, y, cp, fg, scale, style);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    s: &str,
    fg: u32,
    scale: i32,
) -> i32 {
    draw_text_styled(buf, bw, bh, stride, x, y, s, fg, scale, TextStyle::NORMAL)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_clipped(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    max_w: i32,
    s: &str,
    fg: u32,
    scale: i32,
) -> i32 {
    let _ = (buf, bw, bh, stride, x, y, max_w, s, fg, scale);
    0
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_styled(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    s: &str,
    fg: u32,
    scale: i32,
    style: TextStyle,
) -> i32 {
    let _ = (buf, bw, bh, stride, x, y, s, fg, scale, style);
    0
}

#[allow(clippy::too_many_arguments)]
pub fn draw_bar(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    y_top: i32,
    scale: i32,
    text: &str,
    cursor_pos: i32,
    fg_rgb: u32,
    fg_alpha: u8,
    bg_rgb: u32,
    bg_alpha: u8,
) {
    let _ = (
        buf, bw, bh, y_top, scale, text, cursor_pos, fg_rgb, fg_alpha, bg_rgb, bg_alpha,
    );
}
