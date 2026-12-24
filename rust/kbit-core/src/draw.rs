use crate::color::{blend_premul_over, lerp_argb, lerp_xrgb, premul_px, rgb_to_xrgb};
use crate::font;
use crate::types::{Canvas, FONT_W, Image, ImgFmt, Rect, TextStyle, clamp_font_scale};

const IMG_TILE_W: usize = 512;

#[inline(always)]
const fn clamp_i32(v: i64) -> i32 {
    if v > i32::MAX as i64 {
        i32::MAX
    } else if v < i32::MIN as i64 {
        i32::MIN
    } else {
        v as i32
    }
}

#[inline(always)]
fn fill_rect_raw(px: &mut [u32], stride: i32, d: Rect, col: u32) {
    if d.w <= 0 || d.h <= 0 {
        return;
    }
    let stride_u = stride as usize;
    let w = d.w as usize;
    let h = d.h as usize;
    if d.x == 0 && d.w == stride {
        let start = (d.y as usize) * stride_u;
        px[start..start + w * h].fill(col);
        return;
    }
    let start = (d.y as usize) * stride_u + (d.x as usize);
    let end = start + (h - 1) * stride_u + w;
    match w {
        1 => {
            for row in px[start..end].chunks_mut(stride_u) {
                row[0] = col;
            }
        }
        2 => {
            for row in px[start..end].chunks_mut(stride_u) {
                row[0] = col;
                row[1] = col;
            }
        }
        3 => {
            for row in px[start..end].chunks_mut(stride_u) {
                row[0] = col;
                row[1] = col;
                row[2] = col;
            }
        }
        4 => {
            for row in px[start..end].chunks_mut(stride_u) {
                row[0] = col;
                row[1] = col;
                row[2] = col;
                row[3] = col;
            }
        }
        _ => {
            for row in px[start..end].chunks_mut(stride_u) {
                row[..w].fill(col);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn fill_rect_i64(
    px: &mut [u32],
    stride: i32,
    cx0: i64,
    cy0: i64,
    cx1: i64,
    cy1: i64,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    col: u32,
) {
    let rx0 = x0.max(cx0);
    let ry0 = y0.max(cy0);
    let rx1 = x1.min(cx1);
    let ry1 = y1.min(cy1);
    if rx1 > rx0 && ry1 > ry0 {
        fill_rect_raw(
            px,
            stride,
            Rect::new(rx0 as i32, ry0 as i32, (rx1 - rx0) as i32, (ry1 - ry0) as i32),
            col,
        );
    }
}

pub fn clear(c: &mut Canvas<'_>, rgb: u32) {
    if !c.is_valid() {
        return;
    }
    let col = rgb_to_xrgb(rgb);
    let w = c.w as usize;
    let h = c.h as usize;
    let stride = c.stride as usize;
    if stride == w {
        c.px[..w * h].fill(col);
        return;
    }
    for row in c.px[..(h - 1) * stride + w].chunks_mut(stride) {
        row[..w].fill(col);
    }
}

pub fn rect(c: &mut Canvas<'_>, r: Rect, rgb: u32) {
    if !c.is_valid() {
        return;
    }
    let clip = c.effective_clip();
    fill_rect_raw(c.px, c.stride, r.intersect(clip), rgb_to_xrgb(rgb));
}

pub fn hline(c: &mut Canvas<'_>, x: i32, y: i32, w: i32, rgb: u32, thick: i32) {
    if thick > 0 && w > 0 {
        rect(c, Rect::new(x, y, w, thick), rgb);
    }
}

pub fn vline(c: &mut Canvas<'_>, x: i32, y: i32, h: i32, rgb: u32, thick: i32) {
    if thick > 0 && h > 0 {
        rect(c, Rect::new(x, y, thick, h), rgb);
    }
}

pub fn rect_outline(c: &mut Canvas<'_>, r: Rect, rgb: u32, thick: i32) {
    if !c.is_valid() || r.w <= 0 || r.h <= 0 || thick <= 0 {
        return;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return;
    }
    let col = rgb_to_xrgb(rgb);
    let t = thick as i64;
    let x0 = r.x as i64;
    let y0 = r.y as i64;
    let x1 = x0 + (r.w as i64);
    let y1 = y0 + (r.h as i64);
    let cx0 = clip.x as i64;
    let cy0 = clip.y as i64;
    let cx1 = cx0 + (clip.w as i64);
    let cy1 = cy0 + (clip.h as i64);

    if t * 2 >= (r.w as i64) || t * 2 >= (r.h as i64) {
        fill_rect_i64(c.px, c.stride, cx0, cy0, cx1, cy1, x0, y0, x1, y1, col);
        return;
    }
    fill_rect_i64(c.px, c.stride, cx0, cy0, cx1, cy1, x0, y0, x1, y0 + t, col);
    fill_rect_i64(c.px, c.stride, cx0, cy0, cx1, cy1, x0, y1 - t, x1, y1, col);
    fill_rect_i64(c.px, c.stride, cx0, cy0, cx1, cy1, x0, y0 + t, x0 + t, y1 - t, col);
    fill_rect_i64(c.px, c.stride, cx0, cy0, cx1, cy1, x1 - t, y0 + t, x1, y1 - t, col);
}

pub fn circle(c: &mut Canvas<'_>, cx: i32, cy: i32, radius: i32, rgb: u32) {
    if !c.is_valid() || radius <= 0 {
        return;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return;
    }
    let col = rgb_to_xrgb(rgb);
    let cx64 = cx as i64;
    let cy64 = cy as i64;
    let r64 = radius as i64;
    let r2 = r64 * r64;
    let cy_min = clip.y as i64;
    let cy_max = (clip.y as i64) + (clip.h as i64) - 1;
    let cx_min = clip.x as i64;
    let cx_max = (clip.x as i64) + (clip.w as i64) - 1;
    let y0 = (cy64 - r64).max(cy_min);
    let y1 = (cy64 + r64).min(cy_max);
    let stride = c.stride as usize;

    for y in y0..=y1 {
        let dy = y - cy64;
        let rem = r2 - dy * dy;
        if rem < 0 {
            continue;
        }
        let mut span = (rem as f64).sqrt() as i64;
        while (span + 1) * (span + 1) <= rem {
            span += 1;
        }
        while span * span > rem {
            span -= 1;
        }
        let x0 = (cx64 - span).max(cx_min);
        let x1 = (cx64 + span).min(cx_max);
        if x1 >= x0 {
            let row_base = (y as usize) * stride;
            c.px[row_base + (x0 as usize)..=row_base + (x1 as usize)].fill(col);
        }
    }
}

pub fn focus_ring(c: &mut Canvas<'_>, r: Rect, color: u32) {
    if r.w > 0 && r.h > 0 {
        rect_outline(c, r, color, clamp_font_scale(c.scale));
    }
}

pub fn text(c: &mut Canvas<'_>, x: i32, y: i32, s: &str, rgb: u32) -> i32 {
    text_styled(c, x, y, s, rgb, TextStyle::NORMAL)
}

pub fn text_styled(
    c: &mut Canvas<'_>,
    x: i32,
    y: i32,
    s: &str,
    rgb: u32,
    style: TextStyle,
) -> i32 {
    if s.is_empty() || !c.is_valid() {
        return x;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return x;
    }
    let start = (clip.y as usize) * (c.stride as usize) + (clip.x as usize);
    let sub = &mut c.px[start..];
    let end_x = font::draw_text_styled(
        sub,
        clip.w,
        clip.h,
        c.stride,
        clamp_i32((x as i64) - (clip.x as i64)),
        clamp_i32((y as i64) - (clip.y as i64)),
        s,
        rgb,
        c.scale,
        style,
    );
    clamp_i32((clip.x as i64) + (end_x as i64))
}

pub fn text_clipped(c: &mut Canvas<'_>, x: i32, y: i32, max_w: i32, s: &str, rgb: u32) -> i32 {
    if s.is_empty() || max_w <= 0 || !c.is_valid() {
        return x;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return x;
    }
    let start = (clip.y as usize) * (c.stride as usize) + (clip.x as usize);
    let sub = &mut c.px[start..];
    let end_x = font::draw_text_clipped(
        sub,
        clip.w,
        clip.h,
        c.stride,
        clamp_i32((x as i64) - (clip.x as i64)),
        clamp_i32((y as i64) - (clip.y as i64)),
        max_w,
        s,
        rgb,
        c.scale,
    );
    clamp_i32((clip.x as i64) + (end_x as i64))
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
    if !c.is_valid() || s.is_empty() || max_w <= 0 {
        return x;
    }
    if style == TextStyle::NORMAL {
        return text_clipped(c, x, y, max_w, s, rgb);
    }
    let sc = clamp_font_scale(c.scale);
    if font::text_width(s, sc) <= max_w {
        return text_styled(c, x, y, s, rgb, style);
    }
    let dot_w = font::glyph_width(b'.' as u32, sc);
    let ell_w = dot_w.saturating_mul(3);
    if ell_w > max_w {
        let dots = if dot_w > 0 { (max_w / dot_w).min(3) } else { 3 };
        return match dots {
            0 => x,
            1 => text_styled(c, x, y, ".", rgb, style),
            2 => text_styled(c, x, y, "..", rgb, style),
            _ => text_styled(c, x, y, "...", rgb, style),
        };
    }

    let limit = max_w - ell_w;
    let mut used = 0i32;
    let mut cx = x;
    let mut chunk = [0u8; 256];
    let mut clen = 0usize;
    let custom = font::has_backend();
    let mono_w = FONT_W * sc;

    for (idx, ch) in s.char_indices() {
        let ctrl = ch == '\n' || ch == '\r' || ch == '\t';
        let cp = if ctrl { b' ' as u32 } else { ch as u32 };
        let gw = if custom {
            font::glyph_width(cp, sc)
        } else {
            mono_w
        };
        if gw > limit - used {
            break;
        }
        used += gw;
        let elen = if ctrl { 1 } else { ch.len_utf8() };
        if clen + elen > chunk.len() {
            if let Ok(piece) = core::str::from_utf8(&chunk[..clen]) {
                cx = text_styled(c, cx, y, piece, rgb, style);
            }
            clen = 0;
        }
        if ctrl {
            chunk[clen] = b' ';
            clen += 1;
        } else {
            let src = &s.as_bytes()[idx..idx + elen];
            chunk[clen..clen + elen].copy_from_slice(src);
            clen += elen;
        }
    }
    if clen > 0
        && let Ok(piece) = core::str::from_utf8(&chunk[..clen])
    {
        cx = text_styled(c, cx, y, piece, rgb, style);
    }
    text_styled(c, cx, y, "...", rgb, style)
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
    if !c.is_valid() || s.is_empty() {
        return;
    }
    let s0 = sel_start.min(sel_end).max(0);
    let s1 = sel_start.max(sel_end).max(0);
    if s0 >= s1 {
        text(c, x, y, s, fg);
        return;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return;
    }

    let sc = clamp_font_scale(c.scale);
    let line_h = font::line_height(sc);
    let bg_col = rgb_to_xrgb(sel_bg);
    let cx0 = clip.x as i64;
    let cy0 = clip.y as i64;
    let cx1 = cx0 + (clip.w as i64);
    let cy1 = cy0 + (clip.h as i64);
    let ry = clamp_i32((y as i64) - cy0);
    let sub_start = (clip.y as usize) * (c.stride as usize) + (clip.x as usize);
    let stride = c.stride;

    let mut cx = x as i64;
    if !font::has_backend() {
        let adv = (FONT_W * sc) as i64;
        for (idx, ch) in s.char_indices() {
            if cx >= cx1 {
                break;
            }
            if ch == '\n' || ch == '\r' {
                continue;
            }
            let cp = if ch == '\t' { b' ' as u32 } else { ch as u32 };
            let end_idx = idx + ch.len_utf8();
            let in_sel = (idx as i64) < (s1 as i64) && (end_idx as i64) > (s0 as i64);
            if cx + adv > cx0 {
                if in_sel && adv > 0 {
                    fill_rect_i64(
                        c.px,
                        stride,
                        cx0,
                        cy0,
                        cx1,
                        cy1,
                        cx,
                        y as i64,
                        cx + adv,
                        (y as i64) + (line_h as i64),
                        bg_col,
                    );
                }
                let sub = &mut c.px[sub_start..];
                font::draw_glyph(
                    sub,
                    clip.w,
                    clip.h,
                    stride,
                    clamp_i32(cx - cx0),
                    ry,
                    cp,
                    if in_sel { sel_fg } else { fg },
                    sc,
                );
            }
            cx += adv;
        }
        return;
    }

    let _ = font::with_backend(|b| {
        for (idx, ch) in s.char_indices() {
            if cx >= cx1 {
                break;
            }
            if ch == '\n' || ch == '\r' {
                continue;
            }
            let cp = if ch == '\t' { b' ' as u32 } else { ch as u32 };
            let adv = b.glyph_w(cp, sc).max(0) as i64;
            let end_idx = idx + ch.len_utf8();
            let in_sel = (idx as i64) < (s1 as i64) && (end_idx as i64) > (s0 as i64);
            if cx + adv > cx0 {
                if in_sel && adv > 0 {
                    fill_rect_i64(
                        c.px,
                        stride,
                        cx0,
                        cy0,
                        cx1,
                        cy1,
                        cx,
                        y as i64,
                        cx + adv,
                        (y as i64) + (line_h as i64),
                        bg_col,
                    );
                }
                let sub = &mut c.px[sub_start..];
                b.draw_glyph(
                    sub,
                    clip.w,
                    clip.h,
                    stride,
                    clamp_i32(cx - cx0),
                    ry,
                    cp,
                    if in_sel { sel_fg } else { fg },
                    sc,
                    TextStyle::NORMAL,
                );
            }
            cx += adv;
        }
    });
}

pub fn progress(c: &mut Canvas<'_>, r: Rect, frac: f32, track_rgb: u32, fill_rgb: u32) {
    if !c.is_valid() || r.w <= 0 || r.h <= 0 {
        return;
    }
    rect(c, r, track_rgb);
    if !frac.is_finite() || frac <= 0.0 {
        return;
    }
    let f = frac.min(1.0);
    let fw = ((r.w as f32) * f + 0.5) as i32;
    let clamped = fw.clamp(1, r.w);
    rect(c, Rect::new(r.x, r.y, clamped, r.h), fill_rgb);
}

#[allow(clippy::too_many_arguments)]
fn draw_scrollbar_axis(
    c: &mut Canvas<'_>,
    track: Rect,
    horiz: bool,
    total_px: i32,
    view_px: i32,
    scroll_px: i32,
    trk_rgb: u32,
    thm_rgb: u32,
) {
    if !c.is_valid() || track.w <= 0 || track.h <= 0 || total_px <= view_px || view_px <= 0 {
        return;
    }
    rect(c, track, trk_rgb);
    let span = if horiz { track.w } else { track.h };
    let min_thm = (16 * clamp_font_scale(c.scale)).min(span);
    let thm = ((((span as i64) * (view_px as i64)) / (total_px as i64)) as i32).clamp(min_thm, span);
    let max_s = total_px - view_px;
    let clamped_scroll = scroll_px.clamp(0, max_s);
    let off = if max_s > 0 {
        ((((span - thm) as i64) * (clamped_scroll as i64)) / (max_s as i64)) as i32
    } else {
        0
    };
    let th = if horiz {
        Rect::new(clamp_i32((track.x as i64) + (off as i64)), track.y, thm, track.h)
    } else {
        Rect::new(track.x, clamp_i32((track.y as i64) + (off as i64)), track.w, thm)
    };
    rect(c, th, thm_rgb);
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
    draw_scrollbar_axis(c, track, false, total_px, view_px, scroll_px, trk_rgb, thm_rgb);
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
    draw_scrollbar_axis(c, track, true, total_px, view_px, scroll_px, trk_rgb, thm_rgb);
}

#[inline(always)]
fn horiz_lerp_chunk8<const FORCE_OPAQUE: bool>(
    dst: &mut [u32; 8],
    p0: &[u32; 8],
    p1: &[u32; 8],
    fx: &[u8; 8],
) {
    let mut a = [0u16; 16];
    let mut b = [0u16; 16];
    let mut w1 = [0u16; 16];
    for i in 0..8 {
        a[i * 2] = p0[i] as u16;
        a[i * 2 + 1] = (p0[i] >> 16) as u16;
        b[i * 2] = p1[i] as u16;
        b[i * 2 + 1] = (p1[i] >> 16) as u16;
        let f = fx[i] as u16;
        w1[i * 2] = f;
        w1[i * 2 + 1] = f;
    }
    let mut o = [0u16; 16];
    for j in 0..16 {
        let f1 = w1[j];
        let a_lo = a[j] & 0x00FF;
        let b_lo = b[j] & 0x00FF;
        let lo = (a_lo << 8)
            .wrapping_add(128)
            .wrapping_add(b_lo.wrapping_sub(a_lo).wrapping_mul(f1))
            >> 8;
        let a_hi = a[j] >> 8;
        let b_hi = b[j] >> 8;
        let hi = (a[j] & 0xFF00)
            .wrapping_add(128)
            .wrapping_add(b_hi.wrapping_sub(a_hi).wrapping_mul(f1))
            & 0xFF00;
        o[j] = lo | hi;
    }
    for i in 0..8 {
        let px = (o[i * 2] as u32) | ((o[i * 2 + 1] as u32) << 16);
        dst[i] = if FORCE_OPAQUE { px | 0xFF00_0000 } else { px };
    }
}

#[inline(always)]
fn vert_lerp_chunk8(dst: &mut [u32; 8], h0: &[u32; 8], h1: &[u32; 8], w1: u16) {
    let mut a = [0u16; 16];
    let mut b = [0u16; 16];
    for i in 0..8 {
        a[i * 2] = h0[i] as u16;
        a[i * 2 + 1] = (h0[i] >> 16) as u16;
        b[i * 2] = h1[i] as u16;
        b[i * 2 + 1] = (h1[i] >> 16) as u16;
    }
    let mut o = [0u16; 16];
    for j in 0..16 {
        let a_lo = a[j] & 0x00FF;
        let b_lo = b[j] & 0x00FF;
        let lo = (a_lo << 8)
            .wrapping_add(128)
            .wrapping_add(b_lo.wrapping_sub(a_lo).wrapping_mul(w1))
            >> 8;
        let a_hi = a[j] >> 8;
        let b_hi = b[j] >> 8;
        let hi = (a[j] & 0xFF00)
            .wrapping_add(128)
            .wrapping_add(b_hi.wrapping_sub(a_hi).wrapping_mul(w1))
            & 0xFF00;
        o[j] = lo | hi;
    }
    for i in 0..8 {
        dst[i] = (o[i * 2] as u32) | ((o[i * 2 + 1] as u32) << 16);
    }
}

#[inline(always)]
fn premul_chunk8<const IS_RGBA: bool>(dst: &mut [u32; 8], src: &[u32; 8]) {
    const ODD_HI: [u16; 16] = [
        0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00,
    ];
    let mut sw = [0u16; 16];
    for i in 0..8 {
        sw[i * 2] = src[i] as u16;
        sw[i * 2 + 1] = (src[i] >> 16) as u16;
    }
    let mut av = [0u16; 16];
    for i in 0..8 {
        let sa = sw[i * 2 + 1] >> 8;
        av[i * 2] = sa;
        av[i * 2 + 1] = sa;
    }
    let mut s_lo = [0u16; 16];
    if IS_RGBA {
        for i in 0..8 {
            s_lo[i * 2] = sw[i * 2 + 1] & 0x00FF;
            s_lo[i * 2 + 1] = sw[i * 2] & 0x00FF;
        }
    } else {
        for j in 0..16 {
            s_lo[j] = sw[j] & 0x00FF;
        }
    }
    let mut ow = [0u16; 16];
    for j in 0..16 {
        let a = av[j];
        let lo = s_lo[j] * a;
        let hi = (sw[j] >> 8) * a;
        let lo = (lo + 1 + (lo >> 8)) >> 8;
        let hi = (hi + 1 + (hi >> 8)) >> 8;
        let hi_b = ((hi << 8) & !ODD_HI[j]) | ((a << 8) & ODD_HI[j]);
        ow[j] = lo | hi_b;
    }
    for i in 0..8 {
        dst[i] = (ow[i * 2] as u32) | ((ow[i * 2 + 1] as u32) << 16);
    }
}

#[inline(always)]
fn scale_premul_chunk8(buf: &mut [u32; 8], g16: u16) {
    let mut w = [0u16; 16];
    for i in 0..8 {
        w[i * 2] = buf[i] as u16;
        w[i * 2 + 1] = (buf[i] >> 16) as u16;
    }
    let mut o = [0u16; 16];
    for j in 0..16 {
        let lo = (w[j] & 0x00FF) * g16;
        let hi = (w[j] >> 8) * g16;
        let lo = (lo + 1 + (lo >> 8)) >> 8;
        let hi = (hi + 1 + (hi >> 8)) >> 8;
        o[j] = lo | (hi << 8);
    }
    for i in 0..8 {
        buf[i] = (o[i * 2] as u32) | ((o[i * 2 + 1] as u32) << 16);
    }
}

#[inline(always)]
fn blend_premul_chunk8(dst: &mut [u32; 8], src: &[u32; 8]) {
    const ODD_HI: [u16; 16] = [
        0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00,
    ];
    let mut qw = [0u16; 16];
    let mut dw = [0u16; 16];
    for i in 0..8 {
        qw[i * 2] = src[i] as u16;
        qw[i * 2 + 1] = (src[i] >> 16) as u16;
        dw[i * 2] = dst[i] as u16;
        dw[i * 2 + 1] = (dst[i] >> 16) as u16;
    }
    let mut av = [0u16; 16];
    for i in 0..8 {
        let sa = qw[i * 2 + 1] >> 8;
        av[i * 2] = sa;
        av[i * 2 + 1] = sa;
    }
    let mut ow = [0u16; 16];
    for j in 0..16 {
        let sa = av[j];
        let inv = 255 - sa;
        let d_lo = (dw[j] & 0x00FF) * inv;
        let d_hi = (dw[j] >> 8) * inv;
        let d_lo = (d_lo + 1 + (d_lo >> 8)) >> 8;
        let d_hi = (d_hi + 1 + (d_hi >> 8)) >> 8;
        let lo = (qw[j] & 0x00FF) + d_lo;
        let hi = (qw[j] >> 8) + d_hi;
        let a_hi = if sa != 0 { 0xFF00 } else { dw[j] & 0xFF00 };
        let hi_b = ((hi << 8) & !ODD_HI[j]) | (a_hi & ODD_HI[j]);
        ow[j] = lo | hi_b;
    }
    for i in 0..8 {
        dst[i] = (ow[i * 2] as u32) | ((ow[i * 2 + 1] as u32) << 16);
    }
}

#[inline(always)]
fn blend_xrgb_chunk8(dst: &mut [u32; 8], src: &[u32; 8], a: u16, inv: u16) {
    let mut sw = [0u16; 16];
    let mut dw = [0u16; 16];
    for i in 0..8 {
        sw[i * 2] = src[i] as u16;
        sw[i * 2 + 1] = (src[i] >> 16) as u16;
        dw[i * 2] = dst[i] as u16;
        dw[i * 2 + 1] = (dst[i] >> 16) as u16;
    }
    let mut ow = [0u16; 16];
    for j in 0..16 {
        let lo = (sw[j] & 0x00FF) * a + (dw[j] & 0x00FF) * inv;
        let hi = (sw[j] >> 8) * a + (dw[j] >> 8) * inv;
        let lo = (lo + 1 + (lo >> 8)) >> 8;
        let hi = (hi + 1 + (hi >> 8)) >> 8;
        ow[j] = lo | (hi << 8);
    }
    for i in 0..8 {
        dst[i] = (ow[i * 2] as u32) | ((ow[i * 2 + 1] as u32) << 16) | 0xFF00_0000;
    }
}

#[cfg(target_feature = "avx2")]
#[inline(always)]
const fn blend_argb_swar_avx2(d: u32, s_rb: u32, s_g: u32, a: u32) -> u32 {
    let inv = 255 - a;
    let rb = s_rb * a + (d & 0x00FF_00FF) * inv;
    let rb = ((rb + 0x0001_0001 + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let g = s_g * a + ((d >> 8) & 0xFF) * inv;
    let g = (g + 1 + (g >> 8)) & 0xFF00;
    let out_a = if a != 0 { 0xFF00_0000 } else { d & 0xFF00_0000 };
    out_a | rb | g
}

#[cfg(not(target_feature = "avx2"))]
#[inline(always)]
fn blend_alpha_chunk8<const IS_RGBA: bool, const HAS_GA: bool>(
    dst: &mut [u32; 8],
    src: &[u32; 8],
    g16: u16,
) {
    const ODD_HI: [u16; 16] = [
        0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00, 0, 0xFF00,
    ];
    let mut sw = [0u16; 16];
    let mut dw = [0u16; 16];
    for i in 0..8 {
        sw[i * 2] = src[i] as u16;
        sw[i * 2 + 1] = (src[i] >> 16) as u16;
        dw[i * 2] = dst[i] as u16;
        dw[i * 2 + 1] = (dst[i] >> 16) as u16;
    }
    let mut av = [0u16; 16];
    for i in 0..8 {
        let sa = sw[i * 2 + 1] >> 8;
        av[i * 2] = sa;
        av[i * 2 + 1] = sa;
    }
    if HAS_GA {
        for a in &mut av {
            let t = *a * g16;
            *a = (t + 1 + (t >> 8)) >> 8;
        }
    }
    let mut s_lo = [0u16; 16];
    if IS_RGBA {
        for i in 0..8 {
            s_lo[i * 2] = sw[i * 2 + 1] & 0x00FF;
            s_lo[i * 2 + 1] = sw[i * 2] & 0x00FF;
        }
    } else {
        for j in 0..16 {
            s_lo[j] = sw[j] & 0x00FF;
        }
    }
    let mut ow = [0u16; 16];
    for j in 0..16 {
        let a = av[j];
        let inv = 255 - a;
        let lo = s_lo[j] * a + (dw[j] & 0x00FF) * inv;
        let hi = (sw[j] >> 8) * a + (dw[j] >> 8) * inv;
        let lo = (lo + 1 + (lo >> 8)) >> 8;
        let hi = (hi + 1 + (hi >> 8)) >> 8;
        let a_hi = if a != 0 { 0xFF00 } else { dw[j] & 0xFF00 };
        let hi_b = ((hi << 8) & !ODD_HI[j]) | (a_hi & ODD_HI[j]);
        ow[j] = lo | hi_b;
    }
    for i in 0..8 {
        dst[i] = (ow[i * 2] as u32) | ((ow[i * 2 + 1] as u32) << 16);
    }
}

#[inline(always)]
fn blend_xrgb_scalar(d: u32, s: u32, a: u16, inv: u16) -> u32 {
    let w0 = ((s & 0xFF) as u16) * a + ((d & 0xFF) as u16) * inv;
    let w1 = (((s >> 8) & 0xFF) as u16) * a + (((d >> 8) & 0xFF) as u16) * inv;
    let w2 = (((s >> 16) & 0xFF) as u16) * a + (((d >> 16) & 0xFF) as u16) * inv;
    let b = ((w0 + 1 + (w0 >> 8)) >> 8) as u32;
    let g = ((w1 + 1 + (w1 >> 8)) >> 8) as u32;
    let r = ((w2 + 1 + (w2 >> 8)) >> 8) as u32;
    0xFF00_0000 | b | (g << 8) | (r << 16)
}

#[inline(always)]
fn blend_alpha_scalar<const IS_RGBA: bool, const HAS_GA: bool>(d: u32, sp: u32, g16: u16) -> u32 {
    let s = if IS_RGBA {
        (sp & 0xFF00_FF00) | ((sp & 0xFF) << 16) | ((sp >> 16) & 0xFF)
    } else {
        sp
    };
    let sa = (s >> 24) as u16;
    let a = if HAS_GA {
        let t = sa * g16;
        (t + 1 + (t >> 8)) >> 8
    } else {
        sa
    };
    let inv = 255 - a;
    let w0 = ((s & 0xFF) as u16) * a + ((d & 0xFF) as u16) * inv;
    let w1 = (((s >> 8) & 0xFF) as u16) * a + (((d >> 8) & 0xFF) as u16) * inv;
    let w2 = (((s >> 16) & 0xFF) as u16) * a + (((d >> 16) & 0xFF) as u16) * inv;
    let b = ((w0 + 1 + (w0 >> 8)) >> 8) as u32;
    let g = ((w1 + 1 + (w1 >> 8)) >> 8) as u32;
    let r = ((w2 + 1 + (w2 >> 8)) >> 8) as u32;
    let oa = if a != 0 { 0xFF00_0000 } else { d & 0xFF00_0000 };
    oa | b | (g << 8) | (r << 16)
}

#[inline]
fn blend_row(dst: &mut [u32], src: &[u32], fmt: ImgFmt, ga: u8) {
    let n = dst.len().min(src.len());
    let dst = &mut dst[..n];
    let src = &src[..n];

    match (fmt, ga) {
        (ImgFmt::Xrgb8888, 255) => {
            for (d, &s) in dst.iter_mut().zip(src.iter()) {
                *d = s | 0xFF00_0000;
            }
        }
        (ImgFmt::Xrgb8888, a8) => {
            let a = a8 as u16;
            let inv = 255 - a;
            let (dc, dr) = dst.as_chunks_mut::<8>();
            let (sc, sr) = src.as_chunks::<8>();
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                blend_xrgb_chunk8(d, s, a, inv);
            }
            for (d, &s) in dr.iter_mut().zip(sr.iter()) {
                *d = blend_xrgb_scalar(*d, s, a, inv);
            }
        }
        (ImgFmt::Argb8888, 255) => {
            let (dc, dr) = dst.as_chunks_mut::<8>();
            let (sc, sr) = src.as_chunks::<8>();
            #[cfg(target_feature = "avx2")]
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                for i in 0..8 {
                    let sp = s[i];
                    d[i] = blend_argb_swar_avx2(d[i], sp & 0x00FF_00FF, (sp >> 8) & 0xFF, sp >> 24);
                }
            }
            #[cfg(not(target_feature = "avx2"))]
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                blend_alpha_chunk8::<false, false>(d, s, 255);
            }
            for (d, &s) in dr.iter_mut().zip(sr.iter()) {
                *d = blend_alpha_scalar::<false, false>(*d, s, 255);
            }
        }
        (ImgFmt::Argb8888, a8) => {
            let g16 = a8 as u16;
            let (dc, dr) = dst.as_chunks_mut::<8>();
            let (sc, sr) = src.as_chunks::<8>();
            #[cfg(target_feature = "avx2")]
            {
                let g32 = a8 as u32;
                for (d, s) in dc.iter_mut().zip(sc.iter()) {
                    for i in 0..8 {
                        let sp = s[i];
                        let v = (sp >> 24) * g32;
                        let a = (v + 1 + (v >> 8)) >> 8;
                        d[i] = blend_argb_swar_avx2(d[i], sp & 0x00FF_00FF, (sp >> 8) & 0xFF, a);
                    }
                }
            }
            #[cfg(not(target_feature = "avx2"))]
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                blend_alpha_chunk8::<false, true>(d, s, g16);
            }
            for (d, &s) in dr.iter_mut().zip(sr.iter()) {
                *d = blend_alpha_scalar::<false, true>(*d, s, g16);
            }
        }
        (ImgFmt::Rgba8888, 255) => {
            let (dc, dr) = dst.as_chunks_mut::<8>();
            let (sc, sr) = src.as_chunks::<8>();
            #[cfg(target_feature = "avx2")]
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                for i in 0..8 {
                    let sp = s[i];
                    let s_rb = ((sp & 0xFF) << 16) | ((sp >> 16) & 0xFF);
                    d[i] = blend_argb_swar_avx2(d[i], s_rb, (sp >> 8) & 0xFF, sp >> 24);
                }
            }
            #[cfg(not(target_feature = "avx2"))]
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                blend_alpha_chunk8::<true, false>(d, s, 255);
            }
            for (d, &s) in dr.iter_mut().zip(sr.iter()) {
                *d = blend_alpha_scalar::<true, false>(*d, s, 255);
            }
        }
        (ImgFmt::Rgba8888, a8) => {
            let g16 = a8 as u16;
            let (dc, dr) = dst.as_chunks_mut::<8>();
            let (sc, sr) = src.as_chunks::<8>();
            #[cfg(target_feature = "avx2")]
            {
                let g32 = a8 as u32;
                for (d, s) in dc.iter_mut().zip(sc.iter()) {
                    for i in 0..8 {
                        let sp = s[i];
                        let v = (sp >> 24) * g32;
                        let a = (v + 1 + (v >> 8)) >> 8;
                        let s_rb = ((sp & 0xFF) << 16) | ((sp >> 16) & 0xFF);
                        d[i] = blend_argb_swar_avx2(d[i], s_rb, (sp >> 8) & 0xFF, a);
                    }
                }
            }
            #[cfg(not(target_feature = "avx2"))]
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                blend_alpha_chunk8::<true, true>(d, s, g16);
            }
            for (d, &s) in dr.iter_mut().zip(sr.iter()) {
                *d = blend_alpha_scalar::<true, true>(*d, s, g16);
            }
        }
    }
}

pub fn image(c: &mut Canvas<'_>, x: i32, y: i32, img: &Image<'_>, alpha: u8) {
    if !c.is_valid() || !img.is_valid() || alpha == 0 {
        return;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return;
    }

    let dx0 = (x as i64).max(clip.x as i64);
    let dy0 = (y as i64).max(clip.y as i64);
    let dx1 = ((x as i64) + (img.w as i64)).min((clip.x as i64) + (clip.w as i64));
    let dy1 = ((y as i64) + (img.h as i64)).min((clip.y as i64) + (clip.h as i64));
    if dx1 <= dx0 || dy1 <= dy0 {
        return;
    }

    let cw = (dx1 - dx0) as usize;
    let ch = (dy1 - dy0) as usize;
    let s_stride = img.stride as usize;
    let d_stride = c.stride as usize;
    let sx0 = (dx0 - (x as i64)) as usize;
    let sy0 = (dy0 - (y as i64)) as usize;
    let src_start = sy0 * s_stride + sx0;
    let dst_start = (dy0 as usize) * d_stride + (dx0 as usize);
    let src_end = src_start + (ch - 1) * s_stride + cw;
    let dst_end = dst_start + (ch - 1) * d_stride + cw;

    for (drow, srow) in c.px[dst_start..dst_end]
        .chunks_mut(d_stride)
        .zip(img.px[src_start..src_end].chunks(s_stride))
    {
        blend_row(&mut drow[..cw], &srow[..cw], img.fmt, alpha);
    }
}

#[inline(always)]
fn bilinear_coord(i: i64, src_n: i64, dst_n: i64) -> (i32, i32, u32) {
    if src_n <= 1 {
        return (0, 0, 0);
    }
    let prod = i * src_n;
    let mut q = prod / dst_n;
    let r = prod % dst_n;
    let den = 2 * dst_n;
    let mut num = 2 * r + src_n - dst_n;
    if num < 0 {
        let b = (-num + den - 1) / den;
        q -= b;
        num += b * den;
    } else if num >= den {
        let carry = num / den;
        q += carry;
        num -= carry * den;
    }
    if q < 0 {
        return (0, 0, 0);
    }
    if q >= src_n - 1 {
        let last = (src_n - 1) as i32;
        return (last, last, 0);
    }
    (q as i32, (q + 1) as i32, ((num * 256) / den) as u32)
}

#[allow(clippy::too_many_arguments)]
fn horiz_filter_xrgb(
    srow: &[u32],
    out: &mut [u32; IMG_TILE_W],
    src_w: usize,
    tw: usize,
    left_n: usize,
    right_start: usize,
    hx0: &[i32; IMG_TILE_W],
    hfx: &[u8; IMG_TILE_W],
) {
    let c0 = srow[0] | 0xFF00_0000;
    let c1 = srow[src_w - 1] | 0xFF00_0000;
    out[..left_n].fill(c0);
    if left_n < right_start && src_w >= 2 {
        let srow = &srow[..src_w];
        let max_x = src_w - 2;
        let (oc, or) = out[left_n..right_start].as_chunks_mut::<8>();
        let (xc, xr) = hx0[left_n..right_start].as_chunks::<8>();
        let (fc, fr) = hfx[left_n..right_start].as_chunks::<8>();
        for ((dst_c, x_c), f_c) in oc.iter_mut().zip(xc.iter()).zip(fc.iter()) {
            let mut p0 = [0u32; 8];
            let mut p1 = [0u32; 8];
            for k in 0..8 {
                let idx = (x_c[k] as usize).min(max_x);
                p0[k] = srow[idx];
                p1[k] = srow[idx + 1];
            }
            horiz_lerp_chunk8::<true>(dst_c, &p0, &p1, f_c);
        }
        for ((dst_px, &x0), &fx) in or.iter_mut().zip(xr.iter()).zip(fr.iter()) {
            let idx = (x0 as usize).min(max_x);
            *dst_px = lerp_xrgb(srow[idx], srow[idx + 1], fx as u32);
        }
    }
    out[right_start..tw].fill(c1);
}

#[allow(clippy::too_many_arguments)]
fn vert_blend_xrgb(
    drow: &mut [u32],
    h0: &[u32; IMG_TILE_W],
    h1: &[u32; IMG_TILE_W],
    vtmp: &mut [u32; IMG_TILE_W],
    tw: usize,
    fy: u32,
    ga: u8,
) {
    let drow = &mut drow[..tw];
    let h0 = &h0[..tw];
    let h1 = &h1[..tw];
    let w1 = fy as u16;
    if ga == 255 {
        if fy == 0 {
            drow.copy_from_slice(h0);
            return;
        }
        let (dc, dr) = drow.as_chunks_mut::<8>();
        let (c0, r0) = h0.as_chunks::<8>();
        let (c1, r1) = h1.as_chunks::<8>();
        for ((d, p0), p1) in dc.iter_mut().zip(c0.iter()).zip(c1.iter()) {
            vert_lerp_chunk8(d, p0, p1, w1);
        }
        for ((d, &p0), &p1) in dr.iter_mut().zip(r0.iter()).zip(r1.iter()) {
            *d = lerp_xrgb(p0, p1, fy);
        }
        return;
    }
    if fy == 0 {
        blend_row(drow, h0, ImgFmt::Xrgb8888, ga);
    } else {
        let vt = &mut vtmp[..tw];
        let (vc, vr) = vt.as_chunks_mut::<8>();
        let (c0, r0) = h0.as_chunks::<8>();
        let (c1, r1) = h1.as_chunks::<8>();
        for ((v, p0), p1) in vc.iter_mut().zip(c0.iter()).zip(c1.iter()) {
            vert_lerp_chunk8(v, p0, p1, w1);
        }
        for ((v, &p0), &p1) in vr.iter_mut().zip(r0.iter()).zip(r1.iter()) {
            *v = lerp_xrgb(p0, p1, fy);
        }
        blend_row(drow, vt, ImgFmt::Xrgb8888, ga);
    }
}

#[allow(clippy::too_many_arguments)]
fn horiz_filter_alpha(
    srow: &[u32],
    out: &mut [u32; IMG_TILE_W],
    src_w: usize,
    tw: usize,
    left_n: usize,
    right_start: usize,
    s_min: usize,
    s_span: usize,
    hx0: &[i32; IMG_TILE_W],
    hfx: &[u8; IMG_TILE_W],
    is_rgba: bool,
    pbuf: &mut [u32; 1024],
) {
    let use_pbuf = s_span > 0 && s_span <= 1024;
    if use_pbuf {
        let src_slice = &srow[s_min..s_min + s_span];
        let dst_slice = &mut pbuf[..s_span];
        let (dc, dr) = dst_slice.as_chunks_mut::<8>();
        let (sc, sr) = src_slice.as_chunks::<8>();
        if !is_rgba {
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                premul_chunk8::<false>(d, s);
            }
            for (slot, &sp) in dr.iter_mut().zip(sr.iter()) {
                *slot = premul_px(sp, false);
            }
        } else {
            for (d, s) in dc.iter_mut().zip(sc.iter()) {
                premul_chunk8::<true>(d, s);
            }
            for (slot, &sp) in dr.iter_mut().zip(sr.iter()) {
                *slot = premul_px(sp, true);
            }
        }
    }

    if left_n > 0 {
        out[..left_n].fill(premul_px(srow[0], is_rgba));
    }
    if use_pbuf && left_n < right_start && s_span >= 2 {
        let pb = &pbuf[..s_span];
        let max_x = s_span - 2;
        let (oc, or) = out[left_n..right_start].as_chunks_mut::<8>();
        let (xc, xr) = hx0[left_n..right_start].as_chunks::<8>();
        let (fc, fr) = hfx[left_n..right_start].as_chunks::<8>();
        for ((dst_c, x_c), f_c) in oc.iter_mut().zip(xc.iter()).zip(fc.iter()) {
            let mut p0 = [0u32; 8];
            let mut p1 = [0u32; 8];
            for k in 0..8 {
                let idx = (x_c[k] as usize).wrapping_sub(s_min).min(max_x);
                p0[k] = pb[idx];
                p1[k] = pb[idx + 1];
            }
            horiz_lerp_chunk8::<false>(dst_c, &p0, &p1, f_c);
        }
        for ((dst_px, &x0), &fx) in or.iter_mut().zip(xr.iter()).zip(fr.iter()) {
            let idx = (x0 as usize).wrapping_sub(s_min).min(max_x);
            *dst_px = lerp_argb(pb[idx], pb[idx + 1], fx as u32);
        }
    } else if !use_pbuf {
        for ((dst_px, &x0), &fx) in out[left_n..right_start]
            .iter_mut()
            .zip(&hx0[left_n..right_start])
            .zip(&hfx[left_n..right_start])
        {
            let idx = x0 as usize;
            let p0 = premul_px(srow[idx], is_rgba);
            let p1 = premul_px(srow[idx + 1], is_rgba);
            *dst_px = lerp_argb(p0, p1, fx as u32);
        }
    }
    if right_start < tw {
        out[right_start..tw].fill(premul_px(srow[src_w - 1], is_rgba));
    }
}

#[inline(always)]
const fn scale_premul_scalar(p: u32, g32: u32) -> u32 {
    let b = (p & 0xFF) * g32;
    let g = ((p >> 8) & 0xFF) * g32;
    let r = ((p >> 16) & 0xFF) * g32;
    let a = (p >> 24) * g32;
    let b = (b + 1 + (b >> 8)) >> 8;
    let g = (g + 1 + (g >> 8)) >> 8;
    let r = (r + 1 + (r >> 8)) >> 8;
    let a = (a + 1 + (a >> 8)) >> 8;
    b | (g << 8) | (r << 16) | (a << 24)
}

#[allow(clippy::too_many_arguments)]
fn vert_blend_alpha(
    drow: &mut [u32],
    h0: &[u32; IMG_TILE_W],
    h1: &[u32; IMG_TILE_W],
    vbuf: &mut [u32; IMG_TILE_W],
    tw: usize,
    fy: u32,
    ga: u8,
) {
    let drow = &mut drow[..tw];
    let h0 = &h0[..tw];
    let h1 = &h1[..tw];
    let w1 = fy as u16;

    let vp: &[u32] = if fy != 0 {
        let vt = &mut vbuf[..tw];
        let (vc, vr) = vt.as_chunks_mut::<8>();
        let (c0, r0) = h0.as_chunks::<8>();
        let (c1, r1) = h1.as_chunks::<8>();
        for ((v, p0), p1) in vc.iter_mut().zip(c0.iter()).zip(c1.iter()) {
            vert_lerp_chunk8(v, p0, p1, w1);
        }
        for ((v, &p0), &p1) in vr.iter_mut().zip(r0.iter()).zip(r1.iter()) {
            *v = lerp_argb(p0, p1, fy);
        }
        if ga != 255 {
            let g16 = ga as u16;
            let g32 = ga as u32;
            let (vc, vr) = vt.as_chunks_mut::<8>();
            for v in vc {
                scale_premul_chunk8(v, g16);
            }
            for v in vr {
                *v = scale_premul_scalar(*v, g32);
            }
        }
        &vbuf[..tw]
    } else if ga != 255 {
        let vt = &mut vbuf[..tw];
        vt.copy_from_slice(h0);
        let g16 = ga as u16;
        let g32 = ga as u32;
        let (vc, vr) = vt.as_chunks_mut::<8>();
        for v in vc {
            scale_premul_chunk8(v, g16);
        }
        for v in vr {
            *v = scale_premul_scalar(*v, g32);
        }
        &vbuf[..tw]
    } else {
        h0
    };

    let (dc, dr) = drow.as_chunks_mut::<8>();
    let (vc, vr) = vp.as_chunks::<8>();
    for (d, v) in dc.iter_mut().zip(vc.iter()) {
        blend_premul_chunk8(d, v);
    }
    for (d, &v) in dr.iter_mut().zip(vr.iter()) {
        *d = blend_premul_over(*d, v);
    }
}

pub fn image_scaled(
    c: &mut Canvas<'_>,
    dst: Rect,
    img: &Image<'_>,
    bilinear: bool,
    alpha: u8,
) {
    if !c.is_valid() || !img.is_valid() || alpha == 0 || dst.w <= 0 || dst.h <= 0 {
        return;
    }
    if dst.w == img.w && dst.h == img.h {
        image(c, dst.x, dst.y, img, alpha);
        return;
    }
    let clip = c.effective_clip();
    if clip.is_empty() {
        return;
    }

    let dx0 = (dst.x as i64).max(clip.x as i64);
    let dy0 = (dst.y as i64).max(clip.y as i64);
    let dx1 = ((dst.x as i64) + (dst.w as i64)).min((clip.x as i64) + (clip.w as i64));
    let dy1 = ((dst.y as i64) + (dst.h as i64)).min((clip.y as i64) + (clip.h as i64));
    if dx1 <= dx0 || dy1 <= dy0 {
        return;
    }

    let src_w = img.w as i64;
    let src_h = img.h as i64;
    let dst_w = dst.w as i64;
    let dst_h = dst.h as i64;
    let start_x = dx0 - (dst.x as i64);
    let cw = (dx1 - dx0) as usize;
    let d_stride = c.stride as usize;
    let s_stride = img.stride as usize;

    if !bilinear {
        let prod0 = (start_x as u64) * (src_w as u64);
        let dw_u = dst_w as u64;
        let sw_u = src_w as u64;
        let fp0 = ((prod0 / dw_u) << 32) | (((prod0 % dw_u) << 32) / dw_u);
        let step = ((sw_u / dw_u) << 32) | (((sw_u % dw_u) << 32) / dw_u);
        let mut prev_sy = -1i64;
        let mut prev_dst_start = 0usize;
        let mut tmp = [0u32; IMG_TILE_W];
        let src_w_u = img.w as usize;

        for dy in dy0..dy1 {
            let sy = ((dy - (dst.y as i64)) * src_h) / dst_h;
            let dst_start = (dy as usize) * d_stride + (dx0 as usize);
            if img.fmt == ImgFmt::Xrgb8888 && alpha == 255 && sy == prev_sy {
                c.px.copy_within(prev_dst_start..prev_dst_start + cw, dst_start);
                continue;
            }
            let sy_off = (sy as usize) * s_stride;
            let srow = &img.px[sy_off..sy_off + src_w_u];
            let mut fp = fp0;
            if img.fmt == ImgFmt::Xrgb8888 && alpha == 255 {
                let drow = &mut c.px[dst_start..dst_start + cw];
                let (chunks, rem) = drow.as_chunks_mut::<4>();
                for chunk in chunks {
                    let i0 = (fp >> 32) as usize;
                    fp = fp.wrapping_add(step);
                    let i1 = (fp >> 32) as usize;
                    fp = fp.wrapping_add(step);
                    let i2 = (fp >> 32) as usize;
                    fp = fp.wrapping_add(step);
                    let i3 = (fp >> 32) as usize;
                    fp = fp.wrapping_add(step);
                    chunk[0] = srow[i0] | 0xFF00_0000;
                    chunk[1] = srow[i1] | 0xFF00_0000;
                    chunk[2] = srow[i2] | 0xFF00_0000;
                    chunk[3] = srow[i3] | 0xFF00_0000;
                }
                for d in rem {
                    *d = srow[(fp >> 32) as usize] | 0xFF00_0000;
                    fp = fp.wrapping_add(step);
                }
                prev_sy = sy;
                prev_dst_start = dst_start;
            } else {
                let drow = &mut c.px[dst_start..dst_start + cw];
                let mut tx = 0usize;
                while tx < cw {
                    let tw = (cw - tx).min(IMG_TILE_W);
                    for slot in &mut tmp[..tw] {
                        *slot = srow[(fp >> 32) as usize];
                        fp = fp.wrapping_add(step);
                    }
                    blend_row(&mut drow[tx..tx + tw], &tmp[..tw], img.fmt, alpha);
                    tx += tw;
                }
            }
        }
        return;
    }

    let src_w_u = img.w as usize;
    let mut hx0 = [0i32; IMG_TILE_W];
    let mut hfx = [0u8; IMG_TILE_W];

    if img.fmt == ImgFmt::Xrgb8888 {
        let mut hbuf = [[0u32; IMG_TILE_W]; 2];
        let mut vbuf = [0u32; IMG_TILE_W];
        let mut tx = 0usize;
        while tx < cw {
            let tw = (cw - tx).min(IMG_TILE_W);
            let mut left_n = 0usize;
            let mut right_start = tw;
            for i in 0..tw {
                let (x0, x1, fx) = bilinear_coord(start_x + (tx + i) as i64, src_w, dst_w);
                hx0[i] = x0;
                hfx[i] = fx as u8;
                if x0 == 0 && x1 == 0 {
                    left_n = i + 1;
                } else if x0 == img.w - 1 && x1 == img.w - 1 && right_start == tw {
                    right_start = i;
                }
            }
            if right_start < left_n {
                right_start = left_n;
            }
            let mut cached_y = [-1i32; 2];
            let mut next_slot = 0usize;
            for dy in dy0..dy1 {
                let (y0, y1, fy) = bilinear_coord(dy - (dst.y as i64), src_h, dst_h);
                let s0 = if cached_y[0] == y0 {
                    0
                } else if cached_y[1] == y0 {
                    1
                } else {
                    let slot = if cached_y[0] == y1 {
                        1
                    } else if cached_y[1] == y1 {
                        0
                    } else {
                        next_slot
                    };
                    next_slot = slot ^ 1;
                    cached_y[slot] = y0;
                    let sy_off = (y0 as usize) * s_stride;
                    horiz_filter_xrgb(
                        &img.px[sy_off..sy_off + src_w_u],
                        &mut hbuf[slot],
                        src_w_u,
                        tw,
                        left_n,
                        right_start,
                        &hx0,
                        &hfx,
                    );
                    slot
                };
                let s1 = if y1 != y0 && fy != 0 {
                    if cached_y[0] == y1 {
                        0
                    } else if cached_y[1] == y1 {
                        1
                    } else {
                        let slot = s0 ^ 1;
                        next_slot = s0;
                        cached_y[slot] = y1;
                        let sy_off = (y1 as usize) * s_stride;
                        horiz_filter_xrgb(
                            &img.px[sy_off..sy_off + src_w_u],
                            &mut hbuf[slot],
                            src_w_u,
                            tw,
                            left_n,
                            right_start,
                            &hx0,
                            &hfx,
                        );
                        slot
                    }
                } else {
                    s0
                };
                let dst_start = (dy as usize) * d_stride + (dx0 as usize) + tx;
                vert_blend_xrgb(
                    &mut c.px[dst_start..dst_start + tw],
                    &hbuf[s0],
                    &hbuf[s1],
                    &mut vbuf,
                    tw,
                    if y1 == y0 { 0 } else { fy },
                    alpha,
                );
            }
            tx += tw;
        }
        return;
    }

    let is_rgba = img.fmt == ImgFmt::Rgba8888;
    let mut hbuf = [[0u32; IMG_TILE_W]; 2];
    let mut vbuf = [0u32; IMG_TILE_W];
    let mut pbuf = [0u32; 1024];

    let mut tx = 0usize;
    while tx < cw {
        let tw = (cw - tx).min(IMG_TILE_W);
        let mut left_n = 0usize;
        let mut right_start = tw;
        let mut s_min = src_w_u;
        let mut s_max = -1i32;

        for i in 0..tw {
            let (x0, x1, fx) = bilinear_coord(start_x + (tx + i) as i64, src_w, dst_w);
            hx0[i] = x0;
            hfx[i] = fx as u8;
            if (x0 as usize) < s_min {
                s_min = x0 as usize;
            }
            if x1 > s_max {
                s_max = x1;
            }
            if x0 == 0 && x1 == 0 {
                left_n = i + 1;
            } else if x0 == img.w - 1 && x1 == img.w - 1 && right_start == tw {
                right_start = i;
            }
        }
        if right_start < left_n {
            right_start = left_n;
        }
        let s_span = if s_max >= s_min as i32 {
            (s_max as usize) - s_min + 1
        } else {
            0
        };

        let mut cached_y = [-1i32; 2];
        let mut next_slot = 0usize;

        for dy in dy0..dy1 {
            let (y0, y1, fy) = bilinear_coord(dy - (dst.y as i64), src_h, dst_h);
            let s0 = if cached_y[0] == y0 {
                0
            } else if cached_y[1] == y0 {
                1
            } else {
                let slot = if cached_y[0] == y1 {
                    1
                } else if cached_y[1] == y1 {
                    0
                } else {
                    next_slot
                };
                next_slot = slot ^ 1;
                cached_y[slot] = y0;
                let sy_off = (y0 as usize) * s_stride;
                horiz_filter_alpha(
                    &img.px[sy_off..sy_off + src_w_u],
                    &mut hbuf[slot],
                    src_w_u,
                    tw,
                    left_n,
                    right_start,
                    s_min,
                    s_span,
                    &hx0,
                    &hfx,
                    is_rgba,
                    &mut pbuf,
                );
                slot
            };

            let s1 = if y1 != y0 && fy != 0 {
                if cached_y[0] == y1 {
                    0
                } else if cached_y[1] == y1 {
                    1
                } else {
                    let slot = s0 ^ 1;
                    next_slot = s0;
                    cached_y[slot] = y1;
                    let sy_off = (y1 as usize) * s_stride;
                    horiz_filter_alpha(
                        &img.px[sy_off..sy_off + src_w_u],
                        &mut hbuf[slot],
                        src_w_u,
                        tw,
                        left_n,
                        right_start,
                        s_min,
                        s_span,
                        &hx0,
                        &hfx,
                        is_rgba,
                        &mut pbuf,
                    );
                    slot
                }
            } else {
                s0
            };

            let dst_start = (dy as usize) * d_stride + (dx0 as usize) + tx;
            vert_blend_alpha(
                &mut c.px[dst_start..dst_start + tw],
                &hbuf[s0],
                &hbuf[s1],
                &mut vbuf,
                tw,
                if y1 == y0 { 0 } else { fy },
                alpha,
            );
        }
        tx += tw;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{blend_argb_over, blend_rgb_alpha};
    use crate::types::FontBackend;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn canvas_clipping_and_clear() {
        let mut px = [0u32; 32 * 32];
        let mut c = Canvas::new(&mut px, 32, 32, 32, 1);
        clear(&mut c, 0x000000);

        let prev = c.clip(Rect::new(8, 8, 8, 8));
        rect(&mut c, Rect::new(0, 0, 32, 32), 0xFF0000);
        c.unclip(prev);

        for y in 0..32 {
            for x in 0..32 {
                let inside = (8..16).contains(&x) && (8..16).contains(&y);
                assert_eq!(px[y * 32 + x] & 0xFFFFFF, if inside { 0xFF0000 } else { 0x000000 });
            }
        }
    }

    #[test]
    fn invalid_stride_and_overflow_safety() {
        let mut guard = [0xDEAD_BEEFu32; 64];
        let img_px = [0xFFFF_FFFFu32; 4];
        let img = Image::new(&img_px, 2, 2, 2, ImgFmt::Xrgb8888);
        for &bad_stride in &[i32::MIN, -100, -1, 0, 1, 7] {
            let mut c = Canvas {
                px: &mut guard,
                w: 8,
                h: 8,
                stride: bad_stride,
                scale: 1,
                clip: Rect::new(0, 0, 8, 8),
            };
            clear(&mut c, 0x112233);
            rect(&mut c, Rect::new(0, 0, 8, 8), 0x112233);
            hline(&mut c, 0, 0, 8, 0x112233, 2);
            vline(&mut c, 0, 0, 8, 0x112233, 2);
            rect_outline(&mut c, Rect::new(0, 0, 8, 8), 0x112233, 2);
            circle(&mut c, 4, 4, 3, 0x112233);
            progress(&mut c, Rect::new(0, 0, 8, 4), 0.5, 0x111111, 0x222222);
            scrollbar(&mut c, Rect::new(0, 0, 4, 8), 100, 10, 5, 0x111111, 0x222222);
            scrollbar_h(&mut c, Rect::new(0, 0, 8, 4), 100, 10, 5, 0x111111, 0x222222);
            text(&mut c, 0, 0, "hi", 0xFFFFFF);
            text_clipped(&mut c, 0, 0, 8, "hi", 0xFFFFFF);
            text_selected(&mut c, 0, 0, "hi", 0, 1, 0xFFFFFF, 0x111111, 0x000000);
            image(&mut c, 0, 0, &img, 255);
            image_scaled(&mut c, Rect::new(0, 0, 8, 8), &img, true, 255);
        }
        assert!(guard.iter().all(|&p| p == 0xDEAD_BEEF));

        let mut px = [0u32; 32 * 32];
        let mut c = Canvas::new(&mut px, 32, 32, 32, 2);
        rect_outline(&mut c, Rect::new(i32::MAX - 5, 0, 20, 20), 0xFFFFFF, i32::MAX / 2 + 1);
        circle(&mut c, i32::MAX, i32::MIN, i32::MAX, 0xFFFFFF);
        circle(&mut c, 16, 16, i32::MAX, 0xFFFFFF);
        text(&mut c, i32::MAX - 4, 0, "overflow", 0xFFFFFF);
        text_clipped(&mut c, i32::MAX - 4, 0, 100, "overflow", 0xFFFFFF);
        text_selected(&mut c, i32::MAX - 4, 0, "overflow", 0, 4, 0xFFFFFF, 0x222222, 0x000000);
    }

    #[test]
    fn draw_image_and_scaled_parity() {
        let mut dst = [0u32; 32 * 32];
        let mut c = Canvas::new(&mut dst, 32, 32, 32, 1);

        let src_xrgb = [0x00FF0000u32, 0x0000FF00, 0x000000FF, 0x00FFFFFF];
        let img_x = Image::new(&src_xrgb, 2, 2, 2, ImgFmt::Xrgb8888);
        clear(&mut c, 0x101010);
        image(&mut c, 4, 4, &img_x, 255);
        assert_eq!(c.px[4 * 32 + 4] & 0xFFFFFF, 0xFF0000);
        assert_eq!(c.px[4 * 32 + 5] & 0xFFFFFF, 0x00FF00);
        assert_eq!(c.px[5 * 32 + 4] & 0xFFFFFF, 0x0000FF);
        assert_eq!(c.px[5 * 32 + 5] & 0xFFFFFF, 0xFFFFFF);

        clear(&mut c, 0x223344);
        image(&mut c, 0, 0, &img_x, 0);
        assert_eq!(c.px[0] & 0xFFFFFF, 0x223344);

        let src_argb = [0x00FF0000u32, 0x800000FF];
        let img_a = Image::new(&src_argb, 2, 1, 2, ImgFmt::Argb8888);
        clear(&mut c, 0x000000);
        image(&mut c, 2, 2, &img_a, 255);
        assert_eq!(c.px[2 * 32 + 2] & 0xFFFFFF, 0x000000);
        let b_chan = c.px[2 * 32 + 3] & 0xFF;
        assert!((120..=135).contains(&b_chan));

        let src_rgba = [0xFF2000FFu32];
        let img_r = Image::new(&src_rgba, 1, 1, 1, ImgFmt::Rgba8888);
        clear(&mut c, 0x000000);
        image(&mut c, 1, 1, &img_r, 255);
        assert_eq!(c.px[32 + 1] & 0xFFFFFF, 0xFF0020);

        clear(&mut c, 0x000000);
        let prev = c.clip(Rect::new(5, 5, 4, 4));
        image_scaled(&mut c, Rect::new(0, 0, 16, 16), &img_x, false, 255);
        c.unclip(prev);
        assert_eq!(c.px[4 * 32 + 5] & 0xFFFFFF, 0x000000);
        assert_eq!(c.px[5 * 32 + 5] & 0xFFFFFF, 0xFF0000);
        assert_eq!(c.px[9 * 32 + 5] & 0xFFFFFF, 0x000000);

        clear(&mut c, 0x000000);
        image_scaled(&mut c, Rect::new(0, 0, 8, 8), &img_x, false, 255);
        assert_eq!(c.px[3 * 32 + 3] & 0xFFFFFF, 0xFF0000);

        clear(&mut c, 0x000000);
        image_scaled(&mut c, Rect::new(0, 0, 8, 8), &img_x, true, 255);
        let mid = c.px[3 * 32 + 3] & 0xFFFFFF;
        assert!(((mid >> 16) & 0xFF) > 0 && ((mid >> 8) & 0xFF) > 0 && (mid & 0xFF) > 0);
    }

    #[test]
    fn swar_blend_exact_matches_scalar() {
        let mut rng = 0x1234_5678_9ABC_DEF0u64;
        let mut next = || {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            rng.wrapping_mul(2685821657736338717)
        };
        let mut d_xrgb = [0u32; 32];
        let mut d_argb = [0u32; 32];
        let mut d_rgba = [0u32; 32];
        let mut s_buf = [0u32; 32];
        for ga in [0u8, 1, 127, 128, 180, 254, 255] {
            for i in 0..32 {
                let d = next() as u32;
                let s = next() as u32;
                d_xrgb[i] = d;
                d_argb[i] = d;
                d_rgba[i] = d;
                s_buf[i] = s;
            }
            let d_orig = d_xrgb;
            blend_row(&mut d_xrgb, &s_buf, ImgFmt::Xrgb8888, ga);
            blend_row(&mut d_argb, &s_buf, ImgFmt::Argb8888, ga);
            blend_row(&mut d_rgba, &s_buf, ImgFmt::Rgba8888, ga);
            for i in 0..32 {
                assert_eq!(d_xrgb[i], blend_rgb_alpha(d_orig[i], s_buf[i], ga));
                assert_eq!(d_argb[i], blend_argb_over(d_orig[i], s_buf[i], ga));
                let s_swizzled = crate::color::rgba_to_argb(s_buf[i]);
                assert_eq!(d_rgba[i], blend_argb_over(d_orig[i], s_swizzled, ga));
            }
        }
    }

    #[test]
    fn styled_text_and_selected_and_custom_backend() {
        let mut px = [0u32; 128 * 40];
        let mut c = Canvas::new(&mut px, 128, 40, 128, 1);

        clear(&mut c, 0x000000);
        text_styled(&mut c, 4, 4, "H", 0xFFFFFF, TextStyle::NORMAL);
        let norm_px = c.px.iter().filter(|&&p| (p & 0xFFFFFF) != 0).count();

        clear(&mut c, 0x000000);
        text_styled(&mut c, 4, 4, "H", 0xFFFFFF, TextStyle::BOLD);
        let bold_px = c.px.iter().filter(|&&p| (p & 0xFFFFFF) != 0).count();
        assert!(bold_px > norm_px);

        clear(&mut c, 0x000000);
        text_styled(&mut c, 4, 4, "A", 0x00FFFF, TextStyle::ITALIC);
        assert!(c.px.iter().any(|&p| (p & 0xFFFFFF) == 0x00FFFF));

        clear(&mut c, 0x000000);
        text_styled(&mut c, 4, 4, "AB", 0xFF0000, TextStyle::UNDERLINE | TextStyle::STRIKE);
        assert_eq!(c.px[18 * 128 + 4] & 0xFFFFFF, 0xFF0000);
        assert_eq!(c.px[18 * 128 + 19] & 0xFFFFFF, 0xFF0000);
        assert_eq!(c.px[12 * 128 + 4] & 0xFFFFFF, 0xFF0000);
        assert_eq!(c.px[12 * 128 + 19] & 0xFFFFFF, 0xFF0000);

        clear(&mut c, 0x000000);
        text_selected(&mut c, 4, 4, "ABCD", 1, 3, 0xFFFFFF, 0x0000FF, 0xFFFF00);
        assert_eq!(c.px[4 * 128 + 4 + 8] & 0xFFFFFF, 0x0000FF);

        struct MockBackend(Cell<usize>);
        impl FontBackend for MockBackend {
            fn line_h(&self, scale: i32) -> i32 { 16 * scale }
            fn glyph_w(&self, _cp: u32, scale: i32) -> i32 { 10 * scale }
            fn draw_glyph(
                &self,
                buf: &mut [u32],
                bw: i32,
                bh: i32,
                stride: i32,
                x: i32,
                y: i32,
                _cp: u32,
                fg: u32,
                _scale: i32,
                _style: TextStyle,
            ) {
                self.0.set(self.0.get() + 1);
                if x >= 0 && y >= 0 && x < bw && y < bh {
                    buf[(y as usize) * (stride as usize) + (x as usize)] = rgb_to_xrgb(fg);
                }
            }
        }
        let mb = Rc::new(MockBackend(Cell::new(0)));
        font::set_backend(Some(mb.clone()));
        let end_x = text_styled_clipped(
            &mut c,
            2,
            2,
            30,
            "WWWWWW",
            0x00FF00,
            TextStyle::BOLD | TextStyle::UNDERLINE,
        );
        assert!(mb.0.get() > 0);
        assert!(end_x <= 32);
        font::set_backend(None);
    }

    #[test]
    fn image_blit_bounds_fuzz() {
        fn next(rng: &mut u64) -> u64 {
            *rng ^= *rng >> 12;
            *rng ^= *rng << 25;
            *rng ^= *rng >> 27;
            rng.wrapping_mul(2685821657736338717)
        }
        fn range(rng: &mut u64, lo: i32, hi: i32) -> i32 {
            if hi <= lo {
                lo
            } else {
                lo + (next(rng) % (hi - lo + 1) as u64) as i32
            }
        }
        let mut rng = 0x5EED_1234_CAFE_BABEu64;
        let fmts = [ImgFmt::Xrgb8888, ImgFmt::Argb8888, ImgFmt::Rgba8888];
        for _ in 0..200 {
            let dw = range(&mut rng, 1, 48);
            let dh = range(&mut rng, 1, 48);
            let sw = range(&mut rng, 1, 16);
            let sh = range(&mut rng, 1, 16);
            let mut dst = vec![0xFF11_2233u32; (dw * dh) as usize];
            let mut src = vec![0u32; (sw * sh) as usize];
            for p in &mut src {
                *p = next(&mut rng) as u32;
            }
            let clip = Rect::new(
                range(&mut rng, -5, dw),
                range(&mut rng, -5, dh),
                range(&mut rng, 0, dw + 5),
                range(&mut rng, 0, dh + 5),
            );
            let fmt = fmts[(next(&mut rng) % 3) as usize];
            let alpha = (next(&mut rng) & 0xFF) as u8;
            let dr = Rect::new(
                range(&mut rng, -10, dw),
                range(&mut rng, -10, dh),
                range(&mut rng, -2, dw + 20),
                range(&mut rng, -2, dh + 20),
            );
            let bilin = (next(&mut rng) & 1) != 0;

            let img = Image::new(&src, sw, sh, sw, fmt);
            let mut c = Canvas::new(&mut dst, dw, dh, dw, 1);
            let prev = c.clip(clip);
            image(&mut c, dr.x, dr.y, &img, alpha);
            image_scaled(&mut c, dr, &img, bilin, alpha);
            c.unclip(prev);

            let eff = clip.intersect(Rect::new(0, 0, dw, dh));
            for y in 0..dh {
                for x in 0..dw {
                    if !eff.contains(x, y) {
                        assert_eq!(dst[(y * dw + x) as usize], 0xFF11_2233);
                    }
                }
            }
        }
    }

    #[test]
    fn circle_progress_scrollbar_and_focus_ring() {
        let mut px = [0u32; 64 * 64];
        let mut c = Canvas::new(&mut px, 64, 64, 64, 1);

        clear(&mut c, 0x000000);
        circle(&mut c, 32, 32, 10, 0x00FF00);
        assert_eq!(c.px[32 * 64 + 32] & 0xFFFFFF, 0x00FF00);
        assert_eq!(c.px[22 * 64 + 32] & 0xFFFFFF, 0x00FF00);
        assert_eq!(c.px[21 * 64 + 32] & 0xFFFFFF, 0x000000);

        clear(&mut c, 0x000000);
        progress(&mut c, Rect::new(4, 4, 20, 4), 0.5, 0x111111, 0x22AA44);
        assert_eq!(c.px[4 * 64 + 4] & 0xFFFFFF, 0x22AA44);
        assert_eq!(c.px[4 * 64 + 13] & 0xFFFFFF, 0x22AA44);
        assert_eq!(c.px[4 * 64 + 14] & 0xFFFFFF, 0x111111);
        progress(&mut c, Rect::new(4, 10, 20, 4), f32::NAN, 0x111111, 0x22AA44);
        assert_eq!(c.px[10 * 64 + 4] & 0xFFFFFF, 0x111111);

        clear(&mut c, 0x000000);
        scrollbar(&mut c, Rect::new(50, 0, 8, 60), 200, 50, 75, 0x101010, 0x808080);
        assert_eq!(c.px[50] & 0xFFFFFF, 0x101010);
        assert_eq!(c.px[30 * 64 + 50] & 0xFFFFFF, 0x808080);

        clear(&mut c, 0x000000);
        scrollbar_h(&mut c, Rect::new(0, 50, 60, 8), 200, 50, 150, 0x101010, 0x808080);
        assert_eq!(c.px[50 * 64] & 0xFFFFFF, 0x101010);
        assert_eq!(c.px[50 * 64 + 59] & 0xFFFFFF, 0x808080);

        clear(&mut c, 0x000000);
        focus_ring(&mut c, Rect::new(10, 10, 12, 12), 0xABCDEF);
        assert_eq!(c.px[10 * 64 + 10] & 0xFFFFFF, 0xABCDEF);
        assert_eq!(c.px[11 * 64 + 11] & 0xFFFFFF, 0x000000);
    }

    #[test]
    fn bilinear_all_formats_and_partial_alpha() {
        let src_argb = [0x80FF0000u32, 0xFF00FF00, 0x400000FF, 0xC0FFFFFF];
        let src_rgba = [0x800000FFu32, 0xFF00FF00, 0x40FF0000, 0xC0FFFFFF];
        let mut dst_a = [0xFF20_3040u32; 16 * 16];
        let mut dst_r = [0xFF20_3040u32; 16 * 16];

        for alpha in [255u8, 128] {
            dst_a.fill(0xFF20_3040);
            dst_r.fill(0xFF20_3040);
            let mut ca = Canvas::new(&mut dst_a, 16, 16, 16, 1);
            let mut cr = Canvas::new(&mut dst_r, 16, 16, 16, 1);
            let img_a = Image::new(&src_argb, 2, 2, 2, ImgFmt::Argb8888);
            let img_r = Image::new(&src_rgba, 2, 2, 2, ImgFmt::Rgba8888);
            image_scaled(&mut ca, Rect::new(0, 0, 12, 12), &img_a, true, alpha);
            image_scaled(&mut cr, Rect::new(0, 0, 12, 12), &img_r, true, alpha);
            assert_eq!(dst_a, dst_r);
        }
    }
}
