#[inline(always)]
pub const fn div255(v: u32) -> u32 {
    (v + 1 + (v >> 8)) >> 8
}

#[inline(always)]
pub const fn div255_u16(v: u16) -> u8 {
    ((v + 1 + (v >> 8)) >> 8) as u8
}

#[inline(always)]
pub const fn pack_xrgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline(always)]
pub const fn pack_argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline(always)]
pub const fn rgb_to_xrgb(rgb: u32) -> u32 {
    0xFF00_0000 | (rgb & 0x00FF_FFFF)
}

#[inline(always)]
pub const fn channel_a(px: u32) -> u8 {
    (px >> 24) as u8
}

#[inline(always)]
pub const fn channel_r(px: u32) -> u8 {
    (px >> 16) as u8
}

#[inline(always)]
pub const fn channel_g(px: u32) -> u8 {
    (px >> 8) as u8
}

#[inline(always)]
pub const fn channel_b(px: u32) -> u8 {
    px as u8
}

#[inline(always)]
pub const fn rgba_to_argb(px: u32) -> u32 {
    (px & 0xFF00_FF00) | ((px & 0x0000_00FF) << 16) | ((px >> 16) & 0x0000_00FF)
}

#[inline(always)]
pub const fn premul_px(px: u32, is_rgba: bool) -> u32 {
    let argb = if is_rgba { rgba_to_argb(px) } else { px };
    let a = (argb >> 24) & 0xFF;
    let r = div255(((argb >> 16) & 0xFF) * a);
    let g = div255(((argb >> 8) & 0xFF) * a);
    let b = div255((argb & 0xFF) * a);
    (a << 24) | (r << 16) | (g << 8) | b
}

#[inline(always)]
pub const fn blend_rgb_alpha(dst: u32, src_rgb: u32, alpha: u8) -> u32 {
    let a = alpha as u32;
    let inv = 255 - a;
    let sr = (src_rgb >> 16) & 0xFF;
    let sg = (src_rgb >> 8) & 0xFF;
    let sb = src_rgb & 0xFF;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let r = div255(sr * a + dr * inv);
    let g = div255(sg * a + dg * inv);
    let b = div255(sb * a + db * inv);
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[inline(always)]
pub const fn blend_argb_over(dst: u32, src_argb: u32, global_alpha: u8) -> u32 {
    let sa = div255(((src_argb >> 24) & 0xFF) * (global_alpha as u32));
    let inv = 255 - sa;
    let sr = (src_argb >> 16) & 0xFF;
    let sg = (src_argb >> 8) & 0xFF;
    let sb = src_argb & 0xFF;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let r = div255(sr * sa + dr * inv);
    let g = div255(sg * sa + dg * inv);
    let b = div255(sb * sa + db * inv);
    let out_a = if sa != 0 { 0xFF00_0000 } else { dst & 0xFF00_0000 };
    out_a | (r << 16) | (g << 8) | b
}

#[inline(always)]
pub const fn blend_premul_over(dst: u32, src_premul: u32) -> u32 {
    let sa = (src_premul >> 24) & 0xFF;
    let inv = 255 - sa;
    let sr = (src_premul >> 16) & 0xFF;
    let sg = (src_premul >> 8) & 0xFF;
    let sb = src_premul & 0xFF;
    let dr = div255(((dst >> 16) & 0xFF) * inv);
    let dg = div255(((dst >> 8) & 0xFF) * inv);
    let db = div255((dst & 0xFF) * inv);
    let out_a = if sa != 0 { 0xFF00_0000 } else { dst & 0xFF00_0000 };
    out_a | ((sr + dr) << 16) | ((sg + dg) << 8) | (sb + db)
}

#[inline(always)]
pub const fn lerp_xrgb(p0: u32, p1: u32, fx: u32) -> u32 {
    let ifx = 256 - fx;
    let rb = (((p0 & 0x00FF_00FF) * ifx + (p1 & 0x00FF_00FF) * fx + 0x0080_0080) >> 8)
        & 0x00FF_00FF;
    let g = (((p0 >> 8) & 0xFF) * ifx + ((p1 >> 8) & 0xFF) * fx + 128) & 0xFF00;
    0xFF00_0000 | rb | g
}

#[inline(always)]
pub const fn lerp_argb(p0: u32, p1: u32, fx: u32) -> u32 {
    let ifx = 256 - fx;
    let rb = (((p0 & 0x00FF_00FF) * ifx + (p1 & 0x00FF_00FF) * fx + 0x0080_0080) >> 8)
        & 0x00FF_00FF;
    let ag = ((((p0 >> 8) & 0x00FF_00FF) * ifx + ((p1 >> 8) & 0x00FF_00FF) * fx + 0x0080_0080)
        >> 8)
        & 0x00FF_00FF;
    rb | (ag << 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn div255_exact_all_products() {
        for a in 0u32..=255 {
            for b in 0u32..=255 {
                let prod = a * b;
                assert_eq!(div255(prod), prod / 255);
            }
        }
    }

    #[test]
    fn premul_and_blend_invariants() {
        let p = premul_px(0x80_FF_80_40, false);
        assert_eq!(channel_a(p), 0x80);
        assert!(channel_r(p) <= channel_a(p));
        assert!(channel_g(p) <= channel_a(p));
        assert!(channel_b(p) <= channel_a(p));
        assert_eq!(blend_rgb_alpha(0xFF102030, 0xAABBCC, 255), 0xFFAABBCC);
        assert_eq!(blend_rgb_alpha(0xFF102030, 0xAABBCC, 0), 0xFF102030);
        assert_eq!(rgba_to_argb(0x80_33_22_11), 0x80_11_22_33);
    }
}
