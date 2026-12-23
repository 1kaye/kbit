use crate::types::{Canvas, Image, Rect, TextStyle};

pub fn clear(c: &mut Canvas<'_>, rgb: u32) {
    let _ = (c, rgb);
}

pub fn rect(c: &mut Canvas<'_>, r: Rect, rgb: u32) {
    let _ = (c, r, rgb);
}

pub fn rect_outline(c: &mut Canvas<'_>, r: Rect, rgb: u32, thick: i32) {
    let _ = (c, r, rgb, thick);
}

pub fn hline(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, rgb: u32, thick: i32) {
    let _ = (c, x, y, w, rgb, thick);
}

pub fn vline(c: &mut Canvas<'_>, x: i32, y: i32, h: i32, rgb: u32, thick: i32) {
    let _ = (c, x, y, h, rgb, thick);
}

pub fn circle(c: &mut Canvas<'_>, cx: i32, cy: i32, radius: i32, rgb: u32) {
    let _ = (c, cx, cy, radius, rgb);
}

pub fn focus_ring(c: &mut Canvas<'_>, r: Rect, color: u32) {
    let _ = (c, r, color);
}

pub fn text(c: &mut Canvas<'_>, x: i32, y: i32, s: &str, rgb: u32) -> i32 {
    text_styled(c, x, y, s, rgb, TextStyle::NORMAL)
}

pub fn text_clipped(c: &mut Canvas<'_>, x: i32, y: i32, max_w: i32, s: &str, rgb: u32) -> i32 {
    text_styled_clipped(c, x, y, max_w, s, rgb, TextStyle::NORMAL)
}

pub fn text_styled(
    c: &mut Canvas<'_>,
    x: i32,
    y: i32,
    s: &str,
    rgb: u32,
    style: TextStyle,
) -> i32 {
    let _ = (c, x, y, s, rgb, style);
    0
}

pub fn text_styled_clipped(
    c: &mut Canvas<'_>,
    x: i32,
    y: i32,
    max_w: i32,
    s: &str,
    rgb: u32,
    style: TextStyle,
) -> i32 {
    let _ = (c, x, y, max_w, s, rgb, style);
    0
}

#[allow(clippy::too_many_arguments)]
pub fn text_selected(
    c: &mut Canvas<'_>,
    x: i32,
    y: i32,
    s: &str,
    sel_start: i32,
    sel_end: i32,
    fg: u32,
    sel_bg: u32,
    sel_fg: u32,
) {
    let _ = (c, x, y, s, sel_start, sel_end, fg, sel_bg, sel_fg);
}

pub fn progress(c: &mut Canvas<'_>, r: Rect, frac: f32, track_rgb: u32, fill_rgb: u32) {
    let _ = (c, r, frac, track_rgb, fill_rgb);
}

pub fn scrollbar(
    c: &mut Canvas<'_>,
    track: Rect,
    total_px: i32,
    view_px: i32,
    scroll_px: i32,
    trk_rgb: u32,
    thm_rgb: u32,
) {
    let _ = (c, track, total_px, view_px, scroll_px, trk_rgb, thm_rgb);
}

pub fn scrollbar_h(
    c: &mut Canvas<'_>,
    track: Rect,
    total_px: i32,
    view_px: i32,
    scroll_px: i32,
    trk_rgb: u32,
    thm_rgb: u32,
) {
    let _ = (c, track, total_px, view_px, scroll_px, trk_rgb, thm_rgb);
}

pub fn image(c: &mut Canvas<'_>, x: i32, y: i32, img: &Image<'_>, alpha: u8) {
    let _ = (c, x, y, img, alpha);
}

pub fn image_scaled(
    c: &mut Canvas<'_>,
    dst: Rect,
    img: &Image<'_>,
    bilinear: bool,
    alpha: u8,
) {
    let _ = (c, dst, img, bilinear, alpha);
}
