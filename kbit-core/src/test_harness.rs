use crate::types::{
    BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, Canvas, DetailStr, IdStr, IPC_MAX_CLIENTS, LOOP_MAX_FDS,
    LOOP_MAX_TIMERS, LintIssue, LintKind, Node, Rect, TABLE_MAX_COLS, UI_MAX_NODES,
    UI_MAX_STACK, UI_OVERLAY_STACK_MAX, WIDGET_KIND_COUNT, WidgetKind, clamp_font_scale,
};
use crate::ui::{Ui, UiFrame};
use std::cell::RefCell;
use std::fs::File;
use std::io::Write;
use std::path::Path;

const PNG_MAX_DIM: i32 = 16384;
const PNG_BLK_BUF_SIZE: usize = 65540;
const ADLER_MOD: u32 = 65521;
const ADLER_NMAX: usize = 5552;

const CRC32_TAB: [[u32; 256]; 16] = {
    let mut tab = [[0u32; 256]; 16];
    let mut i = 0u32;
    while i < 256 {
        let mut c = i;
        let mut b = 0;
        while b < 8 {
            c = if (c & 1) != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            b += 1;
        }
        tab[0][i as usize] = c;
        i += 1;
    }
    let mut j = 0usize;
    while j < 256 {
        let mut c = tab[0][j];
        let mut t = 1usize;
        while t < 16 {
            c = (c >> 8) ^ tab[0][(c & 0xFF) as usize];
            tab[t][j] = c;
            t += 1;
        }
        j += 1;
    }
    tab
};

#[inline(always)]
fn crc4(t: usize, w: u32) -> u32 {
    CRC32_TAB[t + 3][(w & 0xFF) as usize]
        ^ CRC32_TAB[t + 2][((w >> 8) & 0xFF) as usize]
        ^ CRC32_TAB[t + 1][((w >> 16) & 0xFF) as usize]
        ^ CRC32_TAB[t][(w >> 24) as usize]
}

#[inline]
fn png_crc32(mut crc: u32, data: &[u8]) -> u32 {
    let (chunks, rem) = data.as_chunks::<16>();
    for c in chunks {
        let w0 = crc ^ u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        let w1 = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        let w2 = u32::from_le_bytes([c[8], c[9], c[10], c[11]]);
        let w3 = u32::from_le_bytes([c[12], c[13], c[14], c[15]]);
        crc = crc4(12, w0) ^ crc4(8, w1) ^ crc4(4, w2) ^ crc4(0, w3);
    }
    for &b in rem {
        crc = (crc >> 8) ^ CRC32_TAB[0][((crc ^ (b as u32)) & 0xFF) as usize];
    }
    crc
}

#[inline]
fn png_adler32(data: &[u8], s1_io: &mut u32, s2_io: &mut u32) {
    let mut s1 = *s1_io;
    let mut s2 = *s2_io;
    for block in data.chunks(ADLER_NMAX) {
        let mut lanes = [0u32; 16];
        let mut s2_lanes = [0u32; 16];
        let (chunks, rem) = block.as_chunks::<16>();
        let n_chunks = chunks.len() as u64;
        for c in chunks {
            for i in 0..16 {
                s2_lanes[i] += lanes[i];
                lanes[i] += c[i] as u32;
            }
        }
        let mut sum_bytes = 0u64;
        let mut sum_s2 = 0u64;
        let mut sum_w = 0u64;
        for i in 0..16 {
            let li = lanes[i] as u64;
            sum_bytes += li;
            sum_s2 += s2_lanes[i] as u64;
            sum_w += li * (16 - i as u64);
        }
        let s2_u64 = (s2 as u64) + ((n_chunks * (s1 as u64) + sum_s2) << 4) + sum_w;
        s1 = (((s1 as u64) + sum_bytes) % (ADLER_MOD as u64)) as u32;
        s2 = (s2_u64 % (ADLER_MOD as u64)) as u32;
        for &b in rem {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= ADLER_MOD;
        s2 %= ADLER_MOD;
    }
    *s1_io = s1;
    *s2_io = s2;
}

#[inline(always)]
fn pack_scanline_rgb(src: &[u32], dst: &mut [u8]) {
    dst[0] = 0;
    let (src_chunks, src_rem) = src.as_chunks::<8>();
    let (dst_chunks, dst_rem) = dst[1..].as_chunks_mut::<24>();
    for (sc, dc) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
        let q0 = (sc[0].swap_bytes() >> 8) as u64;
        let q1 = (sc[1].swap_bytes() >> 8) as u64;
        let q2 = (sc[2].swap_bytes() >> 8) as u64;
        let q3 = (sc[3].swap_bytes() >> 8) as u64;
        let q4 = (sc[4].swap_bytes() >> 8) as u64;
        let q5 = (sc[5].swap_bytes() >> 8) as u64;
        let q6 = (sc[6].swap_bytes() >> 8) as u64;
        let q7 = (sc[7].swap_bytes() >> 8) as u64;
        let u0 = q0 | (q1 << 24) | (q2 << 48);
        let u1 = (q2 >> 16) | (q3 << 8) | (q4 << 32) | (q5 << 56);
        let u2 = (q5 >> 8) | (q6 << 16) | (q7 << 40);
        dc[0..8].copy_from_slice(&u0.to_le_bytes());
        dc[8..16].copy_from_slice(&u1.to_le_bytes());
        dc[16..24].copy_from_slice(&u2.to_le_bytes());
    }
    let (rem_dst, _) = dst_rem.as_chunks_mut::<3>();
    for (&px, dc) in src_rem.iter().zip(rem_dst.iter_mut()) {
        dc[0] = (px >> 16) as u8;
        dc[1] = (px >> 8) as u8;
        dc[2] = px as u8;
    }
}

struct PngLayout {
    w_us: usize,
    h_us: usize,
    stride_us: usize,
    row_bytes: usize,
    rows_per_blk: usize,
    zlib_bytes: u32,
}

fn validate_png_layout(xrgb: &[u32], w: i32, h: i32, stride_px: i32) -> Option<PngLayout> {
    if w <= 0 || h <= 0 || stride_px < w || w > PNG_MAX_DIM || h > PNG_MAX_DIM {
        return None;
    }
    let w_us = w as usize;
    let h_us = h as usize;
    let stride_us = stride_px as usize;
    let needed = (h_us - 1).checked_mul(stride_us)?.checked_add(w_us)?;
    if xrgb.len() < needed {
        return None;
    }
    let row_bytes = 1 + w_us * 3;
    let rows_per_blk = 65535 / row_bytes;
    if rows_per_blk == 0 {
        return None;
    }
    let num_blocks = h_us.div_ceil(rows_per_blk);
    let zlib_bytes = 2usize
        .checked_add(row_bytes.checked_mul(h_us)?)?
        .checked_add(num_blocks.checked_mul(5)?)?
        .checked_add(4)?;
    if zlib_bytes > u32::MAX as usize {
        return None;
    }
    Some(PngLayout {
        w_us,
        h_us,
        stride_us,
        row_bytes,
        rows_per_blk,
        zlib_bytes: zlib_bytes as u32,
    })
}

#[inline]
fn build_png_header(w: u32, h: u32, zlib_bytes: u32) -> ([u8; 43], u32) {
    let mut hdr: [u8; 43] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 0, 0, 0, 0,
        0, 8, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, b'I', b'D', b'A', b'T', 0x78, 0x01,
    ];
    hdr[16..20].copy_from_slice(&w.to_be_bytes());
    hdr[20..24].copy_from_slice(&h.to_be_bytes());
    let ihdr_crc = png_crc32(0xFFFF_FFFF, &hdr[12..29]) ^ 0xFFFF_FFFF;
    hdr[29..33].copy_from_slice(&ihdr_crc.to_be_bytes());
    hdr[33..37].copy_from_slice(&zlib_bytes.to_be_bytes());
    let idat_crc = png_crc32(0xFFFF_FFFF, &hdr[37..43]);
    (hdr, idat_crc)
}

#[inline]
fn build_png_tail(s1: u32, s2: u32, idat_crc: u32) -> [u8; 20] {
    let mut tail: [u8; 20] = [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];
    let adler = (s2 << 16) | s1;
    tail[0..4].copy_from_slice(&adler.to_be_bytes());
    let crc = png_crc32(idat_crc, &tail[0..4]) ^ 0xFFFF_FFFF;
    tail[4..8].copy_from_slice(&crc.to_be_bytes());
    tail
}

thread_local! {
    static PNG_BLK: RefCell<Box<[u8; PNG_BLK_BUF_SIZE]>> =
        RefCell::new(vec![0u8; PNG_BLK_BUF_SIZE].into_boxed_slice().try_into().unwrap());
    static LINT_SCRATCH: RefCell<LintScratch> = RefCell::new(LintScratch::new());
}

pub fn encode_png(xrgb: &[u32], w: i32, h: i32, stride_px: i32) -> Option<Vec<u8>> {
    let layout = validate_png_layout(xrgb, w, h, stride_px)?;
    let total_bytes = 41usize + (layout.zlib_bytes as usize) + 16usize;
    let mut out = vec![0u8; total_bytes];
    let (hdr, mut idat_crc) = build_png_header(w as u32, h as u32, layout.zlib_bytes);
    out[..43].copy_from_slice(&hdr);

    let mut pos = 43usize;
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    let mut y = 0usize;
    while y < layout.h_us {
        let nrows = (layout.h_us - y).min(layout.rows_per_blk);
        let chunk = nrows * layout.row_bytes;
        let l16 = chunk as u16;
        let nl16 = !l16;
        let blk = &mut out[pos..pos + 5 + chunk];
        blk[0] = if y + nrows == layout.h_us { 0x01 } else { 0x00 };
        blk[1] = (l16 & 0xFF) as u8;
        blk[2] = (l16 >> 8) as u8;
        blk[3] = (nl16 & 0xFF) as u8;
        blk[4] = (nl16 >> 8) as u8;

        let mut d_off = 5usize;
        for _ in 0..nrows {
            let row_start = y * layout.stride_us;
            pack_scanline_rgb(
                &xrgb[row_start..row_start + layout.w_us],
                &mut blk[d_off..d_off + layout.row_bytes],
            );
            d_off += layout.row_bytes;
            y += 1;
        }
        png_adler32(&blk[5..5 + chunk], &mut s1, &mut s2);
        idat_crc = png_crc32(idat_crc, blk);
        pos += 5 + chunk;
    }

    let tail = build_png_tail(s1, s2, idat_crc);
    out[pos..pos + 20].copy_from_slice(&tail);
    Some(out)
}

pub fn png_write(path: &Path, xrgb: &[u32], w: i32, h: i32, stride_px: i32) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    let Some(layout) = validate_png_layout(xrgb, w, h, stride_px) else {
        return false;
    };
    let Ok(mut fp) = File::create(path) else {
        return false;
    };

    let (hdr, mut idat_crc) = build_png_header(w as u32, h as u32, layout.zlib_bytes);
    if fp.write_all(&hdr).is_err() {
        return false;
    }

    let mut s1 = 1u32;
    let mut s2 = 0u32;

    let write_ok = PNG_BLK.with(|cell| {
        let mut blk = cell.borrow_mut();
        let mut y = 0usize;
        while y < layout.h_us {
            let nrows = (layout.h_us - y).min(layout.rows_per_blk);
            let chunk = nrows * layout.row_bytes;
            let l16 = chunk as u16;
            let nl16 = !l16;
            blk[0] = if y + nrows == layout.h_us { 0x01 } else { 0x00 };
            blk[1] = (l16 & 0xFF) as u8;
            blk[2] = (l16 >> 8) as u8;
            blk[3] = (nl16 & 0xFF) as u8;
            blk[4] = (nl16 >> 8) as u8;

            let mut d_off = 5usize;
            for _ in 0..nrows {
                let row_start = y * layout.stride_us;
                pack_scanline_rgb(
                    &xrgb[row_start..row_start + layout.w_us],
                    &mut blk[d_off..d_off + layout.row_bytes],
                );
                d_off += layout.row_bytes;
                y += 1;
            }
            png_adler32(&blk[5..5 + chunk], &mut s1, &mut s2);
            idat_crc = png_crc32(idat_crc, &blk[..5 + chunk]);
            if fp.write_all(&blk[..5 + chunk]).is_err() {
                return false;
            }
        }
        true
    });

    if !write_ok {
        return false;
    }

    let tail = build_png_tail(s1, s2, idat_crc);
    if fp.write_all(&tail).is_err() {
        return false;
    }
    fp.flush().is_ok()
}

pub fn write_png(path: &Path, xrgb: &[u32], w: i32, h: i32, stride_px: i32) -> bool {
    png_write(path, xrgb, w, h, stride_px)
}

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
        if w <= 0 || h <= 0 || w > PNG_MAX_DIM || h > PNG_MAX_DIM {
            return None;
        }
        let n = (w as usize).checked_mul(h as usize)?;
        Some(Self {
            px: vec![0u32; n],
            w,
            h,
            scale: clamp_font_scale(scale),
            now_ms: 1000,
            ui: Ui::new(),
        })
    }

    pub fn new_logical(w: i32, h: i32, scale: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let sc = clamp_font_scale(scale);
        let pw = w.checked_mul(sc)?;
        let ph = h.checked_mul(sc)?;
        Self::new(pw, ph, sc)
    }

    pub fn resize(&mut self, w: i32, h: i32, scale: i32) -> bool {
        if w <= 0 || h <= 0 || w > PNG_MAX_DIM || h > PNG_MAX_DIM {
            return false;
        }
        let Some(n) = (w as usize).checked_mul(h as usize) else {
            return false;
        };
        self.px.clear();
        self.px.resize(n, 0);
        self.w = w;
        self.h = h;
        self.scale = clamp_font_scale(scale);
        true
    }

    pub fn frame<F>(&mut self, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        if self.px.is_empty() || self.w <= 0 || self.h <= 0 {
            return;
        }
        let canvas = Canvas::new(&mut self.px, self.w, self.h, self.w, self.scale);
        self.ui.frame(canvas, self.now_ms, &mut draw);
    }

    pub fn find(&self, id: &str) -> Option<&Node> {
        self.ui.find_node(id)
    }

    pub fn find_by_kind(&self, kind: WidgetKind) -> impl Iterator<Item = &Node> {
        self.ui.nodes.iter().filter(move |n| n.kind == kind)
    }

    pub fn find_by_text<'a>(&'a self, text: &'a str) -> Option<&'a Node> {
        self.ui
            .nodes
            .iter()
            .find(|n| n.label.eq_str(text) || n.value.eq_str(text))
    }

    pub fn assert_node_rect(&self, id: &str, expected: Rect) -> bool {
        self.find(id).is_some_and(|n| n.rect == expected)
    }

    pub fn assert_clean(&self) {
        assert!(
            !self.ui.overflowed(),
            "ui node overflow: {} dropped",
            self.ui.overflow_count()
        );
        let issues = self.lint(16);
        assert!(issues.is_empty(), "lint issues: {issues:?}");
    }

    fn resolve_rect<F>(&mut self, id: &str, draw: &mut F) -> Option<Rect>
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        if self.ui.nodes.is_empty() {
            self.frame(&mut *draw);
        }
        self.find(id).map(|n| n.rect)
    }

    fn btn_xy<F>(&mut self, x: i32, y: i32, btn: u32, pressed: bool, draw: &mut F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.ui.mouse_move(x, y);
        self.ui
            .mouse_button_time(x, y, btn, pressed, self.now_ms as u32);
        self.frame(&mut *draw);
    }

    fn clicks_xy<F>(&mut self, x: i32, y: i32, btn: u32, count: i32, draw: &mut F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        if count > 1
            && self.ui.last_click_btn == btn
            && (self.now_ms as u32).wrapping_sub(self.ui.last_click_ms as u32) <= 400
        {
            self.now_ms = self.now_ms.saturating_add(450);
        }
        for i in 0..count {
            if i > 0 {
                self.now_ms = self.now_ms.saturating_add(50);
            }
            self.btn_xy(x, y, btn, true, draw);
            self.btn_xy(x, y, btn, false, draw);
        }
    }

    fn clicks_id<F>(&mut self, id: &str, btn: u32, count: i32, draw: &mut F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let Some(r) = self.resolve_rect(id, draw) else {
            return false;
        };
        if r.w <= 0 || r.h <= 0 {
            return false;
        }
        self.clicks_xy(r.x + r.w / 2, r.y + r.h / 2, btn, count, draw);
        true
    }

    pub fn click<F>(&mut self, id: &str, mut draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_id(id, BTN_LEFT, 1, &mut draw)
    }

    pub fn click_xy<F>(&mut self, x: i32, y: i32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_xy(x, y, BTN_LEFT, 1, &mut draw);
    }

    pub fn move_to<F>(&mut self, x: i32, y: i32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.ui.mouse_move(x, y);
        self.frame(draw);
    }

    pub fn mouse_down<F>(&mut self, x: i32, y: i32, btn: u32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.btn_xy(x, y, btn, true, &mut draw);
    }

    pub fn mouse_up<F>(&mut self, x: i32, y: i32, btn: u32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.btn_xy(x, y, btn, false, &mut draw);
    }

    pub fn rclick<F>(&mut self, id: &str, mut draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_id(id, BTN_RIGHT, 1, &mut draw)
    }

    pub fn rclick_xy<F>(&mut self, x: i32, y: i32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_xy(x, y, BTN_RIGHT, 1, &mut draw);
    }

    pub fn mclick_xy<F>(&mut self, x: i32, y: i32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_xy(x, y, BTN_MIDDLE, 1, &mut draw);
    }

    pub fn dblclick<F>(&mut self, id: &str, mut draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_id(id, BTN_LEFT, 2, &mut draw)
    }

    pub fn dblclick_xy<F>(&mut self, x: i32, y: i32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_xy(x, y, BTN_LEFT, 2, &mut draw);
    }

    pub fn tripleclick_xy<F>(&mut self, x: i32, y: i32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.clicks_xy(x, y, BTN_LEFT, 3, &mut draw);
    }

    pub fn drag<F>(&mut self, id: &str, to_frac_x: f32, to_frac_y: f32, mut draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let Some(r) = self.resolve_rect(id, &mut draw) else {
            return false;
        };
        if r.w <= 0 || r.h <= 0 {
            return false;
        }
        let fx = if to_frac_x.is_finite() {
            to_frac_x.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fy = if to_frac_y.is_finite() {
            to_frac_y.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tx = r.x + (((r.w - 1) as f32) * fx + 0.5) as i32;
        let ty = r.y + (((r.h - 1) as f32) * fy + 0.5) as i32;
        self.drag_xy(r.x + r.w / 2, r.y + r.h / 2, tx, ty, 4, draw);
        true
    }

    pub fn drag_xy<F>(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, steps: i32, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let nsteps = steps.max(1) as i64;
        self.btn_xy(x0, y0, BTN_LEFT, true, &mut draw);
        for i in 1..=nsteps {
            let x = ((x0 as i64) + ((x1 as i64) - (x0 as i64)) * i / nsteps) as i32;
            let y = ((y0 as i64) + ((y1 as i64) - (y0 as i64)) * i / nsteps) as i32;
            self.move_to(x, y, &mut draw);
        }
        self.btn_xy(x1, y1, BTN_LEFT, false, &mut draw);
    }

    pub fn key<F>(&mut self, keysym: u32, mods: u32, draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.ui.key(keysym, mods, "");
        self.frame(draw);
    }

    pub fn type_text<F>(&mut self, utf8: &str, mut draw: F)
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        let mut buf = [0u8; 4];
        for ch in utf8.chars() {
            if ch == '\0' {
                break;
            }
            let s = ch.encode_utf8(&mut buf);
            self.ui.key(ch as u32, 0, s);
            self.frame(&mut draw);
        }
    }

    pub fn scroll<F>(&mut self, id: Option<&str>, delta_y: f64, draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        self.hscroll(id, 0.0, delta_y, draw)
    }

    pub fn hscroll<F>(&mut self, id: Option<&str>, dx: f64, dy: f64, mut draw: F) -> bool
    where
        F: FnMut(&mut UiFrame<'_, '_>),
    {
        if self.ui.nodes.is_empty() {
            self.frame(&mut draw);
        }
        if let Some(target) = id
            && !target.is_empty()
        {
            let Some(n) = self.find(target) else {
                return false;
            };
            let cx = n.rect.x + n.rect.w / 2;
            let cy = n.rect.y + n.rect.h / 2;
            self.ui.mouse_move(cx, cy);
        }
        self.ui.scroll_xy(dx, dy);
        self.frame(draw);
        true
    }

    pub fn advance_ms(&mut self, delta_ms: i64) {
        if delta_ms > 0 {
            self.now_ms = self.now_ms.saturating_add(delta_ms);
            self.ui.set_time(self.now_ms);
        }
    }

    pub fn drop_files(&mut self, x: i32, y: i32, paths: &str) {
        self.ui.drop_files(x, y, paths);
    }

    pub fn ime_preedit(&mut self, utf8: &str, c0: i32, c1: i32) {
        self.ui.ime_preedit(utf8, c0, c1);
    }

    pub fn ime_commit(&mut self, utf8: &str) {
        self.ui.ime_commit(utf8);
    }

    pub fn write_png(&self, path: &Path) -> bool {
        png_write(path, &self.px, self.w, self.h, self.w)
    }

    pub fn lint(&self, max_issues: usize) -> Vec<LintIssue> {
        let mut out = Vec::new();
        lint_with_viewport(&self.ui, self.w, self.h, &mut out, max_issues);
        out
    }

    pub fn tree_json(&self) -> String {
        tree_json_with_viewport(&self.ui, self.w, self.h, self.scale)
    }
}

#[inline]
fn push_i64(out: &mut String, v: i64) {
    let mut buf = [0u8; 24];
    let neg = v < 0;
    let mut u = if neg {
        v.wrapping_neg() as u64
    } else {
        v as u64
    };
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (u % 10) as u8;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    if neg {
        i -= 1;
        buf[i] = b'-';
    }
    if let Ok(s) = core::str::from_utf8(&buf[i..]) {
        out.push_str(s);
    }
}

#[inline]
fn push_i32(out: &mut String, v: i32) {
    push_i64(out, v as i64);
}

#[inline]
fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    let bytes = s.as_bytes();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let rep = match b {
            b'"' => Some("\\\""),
            b'\\' => Some("\\\\"),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            b'\t' => Some("\\t"),
            0x00..=0x1F => Some(""),
            _ => None,
        };
        if let Some(esc) = rep {
            if i > start {
                out.push_str(&s[start..i]);
            }
            if !esc.is_empty() {
                out.push_str(esc);
            }
            start = i + 1;
        }
    }
    if start < bytes.len() {
        out.push_str(&s[start..]);
    }
    out.push('"');
}

fn infer_viewport(ui: &Ui) -> (i32, i32) {
    if let Some(root) = ui.stack.first()
        && root.bounds.w > 0
        && root.bounds.h > 0
    {
        return (root.bounds.w, root.bounds.h);
    }
    let mut rw = 0i64;
    let mut rh = 0i64;
    let mut any_root = false;
    for n in &ui.nodes {
        if n.parent_idx < 0 && n.clip.w > 0 && n.clip.h > 0 {
            any_root = true;
            rw = rw.max(n.clip.right_i64());
            rh = rh.max(n.clip.bottom_i64());
        }
    }
    if any_root {
        return (rw.min(i32::MAX as i64) as i32, rh.min(i32::MAX as i64) as i32);
    }
    for n in &ui.nodes {
        if n.clip.w > 0 && n.clip.h > 0 {
            rw = rw.max(n.clip.right_i64());
            rh = rh.max(n.clip.bottom_i64());
        }
    }
    (rw.min(i32::MAX as i64) as i32, rh.min(i32::MAX as i64) as i32)
}

pub fn tree_json_with_viewport(ui: &Ui, w: i32, h: i32, scale: i32) -> String {
    let mut out = String::with_capacity(64 + ui.nodes.len() * 192);
    out.push_str("{\"width\":");
    push_i32(&mut out, w);
    out.push_str(",\"height\":");
    push_i32(&mut out, h);
    out.push_str(",\"scale\":");
    push_i32(&mut out, scale.max(1));
    out.push_str(",\"nodes\":[");
    for (i, nd) in ui.nodes.iter().enumerate() {
        out.push_str(if i > 0 { ",{\"id\":" } else { "{\"id\":" });
        push_json_escaped(&mut out, nd.id.as_str());
        out.push_str(",\"kind\":");
        push_json_escaped(&mut out, nd.kind.as_str());
        out.push_str(",\"label\":");
        push_json_escaped(&mut out, nd.label.as_str());
        out.push_str(",\"value\":");
        push_json_escaped(&mut out, nd.value.as_str());
        out.push_str(",\"x\":");
        push_i32(&mut out, nd.rect.x);
        out.push_str(",\"y\":");
        push_i32(&mut out, nd.rect.y);
        out.push_str(",\"w\":");
        push_i32(&mut out, nd.rect.w);
        out.push_str(",\"h\":");
        push_i32(&mut out, nd.rect.h);
        out.push_str(",\"layer\":");
        push_i32(&mut out, nd.layer);
        out.push_str(",\"interactive\":");
        out.push_str(if nd.interactive { "true" } else { "false" });
        out.push_str(",\"hovered\":");
        out.push_str(if nd.hovered { "true" } else { "false" });
        out.push_str(",\"focused\":");
        out.push_str(if nd.focused { "true" } else { "false" });
        out.push_str(",\"active\":");
        out.push_str(if nd.active { "true" } else { "false" });
        out.push('}');
    }
    out.push_str("]}");
    out
}

pub fn tree_json(ui: &Ui) -> String {
    let (w, h) = infer_viewport(ui);
    tree_json_with_viewport(ui, w, h, 1)
}

#[derive(Clone, Copy, Default)]
struct LintBox32 {
    layer: i32,
    idx: u32,
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
}

#[derive(Clone, Copy)]
struct LintBox64 {
    layer: i32,
    idx: u32,
    x0: i64,
    x1: i64,
    y0: i64,
    y1: i64,
}

#[derive(Clone, Copy)]
struct HtSlot {
    gen_id: u32,
    hash: u32,
    node_idx: u32,
    _pad: u32,
}

impl HtSlot {
    const EMPTY: Self = Self {
        gen_id: 0,
        hash: 0,
        node_idx: 0,
        _pad: 0,
    };
}

struct LintScratch {
    gen_id: u32,
    ht: Vec<HtSlot>,
    in_scroll: Vec<u8>,
    boxes32: Vec<LintBox32>,
    boxes64: Vec<LintBox64>,
}

impl LintScratch {
    fn new() -> Self {
        Self {
            gen_id: 0,
            ht: vec![HtSlot::EMPTY; 1024],
            in_scroll: vec![0u8; UI_MAX_NODES],
            boxes32: vec![LintBox32::default(); UI_MAX_NODES],
            boxes64: Vec::new(),
        }
    }

    #[inline(always)]
    fn prepare(&mut self, ncount: usize) -> usize {
        self.gen_id = self.gen_id.wrapping_add(1);
        let need_slots = (ncount.saturating_mul(2)).max(1024).next_power_of_two();
        if self.ht.len() < need_slots
            || self.in_scroll.len() < ncount
            || self.boxes32.len() < ncount
            || self.gen_id == 0
        {
            self.grow_or_reset(ncount, need_slots);
        }
        self.ht.len() - 1
    }

    #[cold]
    #[inline(never)]
    fn grow_or_reset(&mut self, ncount: usize, need_slots: usize) {
        if self.ht.len() < need_slots {
            self.ht.resize(need_slots, HtSlot::EMPTY);
        }
        if self.gen_id == 0 {
            self.gen_id = 1;
            self.ht.fill(HtSlot::EMPTY);
        }
        if self.in_scroll.len() < ncount {
            self.in_scroll.resize(ncount, 0);
        }
        if self.boxes32.len() < ncount {
            self.boxes32.resize(ncount, LintBox32::default());
        }
    }
}

#[inline(always)]
fn hash_id(bytes: &[u8]) -> u32 {
    const K1: u64 = 0x517c_c1b7_2722_0a95;
    const K2: u64 = 0xff51_afd7_ed55_8ccd;
    let len = bytes.len();
    let mut h = if len <= 8 {
        if len >= 4 {
            let lo = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
            let hi = u32::from_ne_bytes([
                bytes[len - 4],
                bytes[len - 3],
                bytes[len - 2],
                bytes[len - 1],
            ]) as u64;
            (lo ^ hi.rotate_left(17) ^ (len as u64)).wrapping_mul(K1)
        } else {
            let mut acc = len as u64;
            for &b in bytes {
                acc = (acc << 8) | (b as u64);
            }
            acc.wrapping_mul(K1)
        }
    } else {
        let mut acc = (len as u64).wrapping_mul(K1);
        let (chunks, rem) = bytes.as_chunks::<8>();
        for c in chunks {
            let w = u64::from_ne_bytes(*c);
            acc = (acc ^ w).wrapping_mul(K1);
        }
        if !rem.is_empty() {
            let tail = u64::from_ne_bytes([
                bytes[len - 8],
                bytes[len - 7],
                bytes[len - 6],
                bytes[len - 5],
                bytes[len - 4],
                bytes[len - 3],
                bytes[len - 2],
                bytes[len - 1],
            ]);
            acc = (acc ^ tail).wrapping_mul(K2);
        }
        acc
    };
    h ^= h >> 32;
    (h.wrapping_mul(K2) >> 32) as u32
}

#[cold]
#[inline(never)]
fn is_ancestor(nodes: &[Node], anc: usize, idx: usize) -> bool {
    let ncount = nodes.len();
    let mut cur = nodes[idx].parent_idx;
    let mut guard = 0usize;
    while cur >= 0 && (cur as usize) < ncount && guard < ncount {
        if cur as usize == anc {
            return true;
        }
        cur = nodes[cur as usize].parent_idx;
        guard += 1;
    }
    false
}

#[cold]
#[inline(never)]
fn record_overflow(out: &mut Vec<LintIssue>, max_issues: usize, issues: &mut usize, count: i32) {
    if *issues < max_issues {
        use core::fmt::Write as _;
        let mut d = DetailStr::new();
        let _ = write!(
            d,
            "node_overflow: {count} node(s) exceeded KBIT_UI_MAX_NODES ({UI_MAX_NODES})"
        );
        out.push(LintIssue {
            kind: LintKind::Oob,
            id_a: IdStr::from_str_trunc("node_overflow"),
            id_b: IdStr::new(),
            detail: d,
        });
    }
    *issues += 1;
}

#[cold]
#[inline(never)]
fn record_simple(
    out: &mut Vec<LintIssue>,
    max_issues: usize,
    issues: &mut usize,
    kind: LintKind,
    id_a: IdStr,
    id_b: IdStr,
    detail: &str,
) {
    if *issues < max_issues {
        out.push(LintIssue {
            kind,
            id_a,
            id_b,
            detail: DetailStr::from_str_trunc(detail),
        });
    }
    *issues += 1;
}

#[cold]
#[inline(never)]
fn record_oob_viewport(
    out: &mut Vec<LintIssue>,
    max_issues: usize,
    issues: &mut usize,
    a: &Node,
    vw: i32,
    vh: i32,
) {
    if *issues < max_issues {
        use core::fmt::Write as _;
        let mut d = DetailStr::new();
        let _ = write!(
            d,
            "rect ({},{} {}x{}) exceeds viewport {vw}x{vh}",
            a.rect.x, a.rect.y, a.rect.w, a.rect.h
        );
        out.push(LintIssue {
            kind: LintKind::Oob,
            id_a: a.id,
            id_b: IdStr::new(),
            detail: d,
        });
    }
    *issues += 1;
}

#[cold]
#[inline(never)]
fn record_oob_parent(
    out: &mut Vec<LintIssue>,
    max_issues: usize,
    issues: &mut usize,
    a: &Node,
    pn: &Node,
) {
    if *issues < max_issues {
        let mut d = DetailStr::new();
        d.push_str("rect overflows parent ");
        d.push_str(pn.id.as_str());
        out.push(LintIssue {
            kind: LintKind::Oob,
            id_a: a.id,
            id_b: pn.id,
            detail: d,
        });
    }
    *issues += 1;
}

#[cold]
#[inline(never)]
fn resolve_scroll_chain(nodes: &[Node], in_scroll: &[u8], i: usize, p: i32) -> u8 {
    let ncount = nodes.len();
    let mut cur = p;
    let mut guard = 0usize;
    while cur >= 0 && (cur as usize) < ncount && guard < ncount {
        let cu = cur as usize;
        if nodes[cu].kind == WidgetKind::ScrollArea {
            return 1;
        }
        if cu < i {
            return in_scroll[cu];
        }
        cur = nodes[cu].parent_idx;
        guard += 1;
    }
    0
}

struct SweepCtx<'a> {
    nodes: &'a [Node],
    in_scroll: &'a [u8],
    any_scroll: bool,
    out: &'a mut Vec<LintIssue>,
    max_issues: usize,
    issues: usize,
}

#[cold]
#[inline(never)]
fn check_and_record_overlap(
    ctx: &mut SweepCtx<'_>,
    a_idx: usize,
    b_idx: usize,
    ix0: i64,
    ix1: i64,
    iy0: i64,
    iy1: i64,
) {
    if is_ancestor(ctx.nodes, a_idx, b_idx) || is_ancestor(ctx.nodes, b_idx, a_idx) {
        return;
    }
    if ctx.any_scroll && (ctx.in_scroll[a_idx] != 0 || ctx.in_scroll[b_idx] != 0) {
        let ra = ctx.nodes[a_idx].rect.intersect(ctx.nodes[a_idx].clip);
        let rb = ctx.nodes[b_idx].rect.intersect(ctx.nodes[b_idx].clip);
        let ci = ra.intersect(rb);
        if ci.w <= 0 || ci.h <= 0 {
            return;
        }
    }
    if ctx.issues < ctx.max_issues {
        use core::fmt::Write as _;
        let (f, s) = if a_idx < b_idx {
            (a_idx, b_idx)
        } else {
            (b_idx, a_idx)
        };
        let mut d = DetailStr::new();
        let _ = write!(d, "overlaps by {}x{} at ({ix0},{iy0})", ix1 - ix0, iy1 - iy0);
        ctx.out.push(LintIssue {
            kind: LintKind::Overlap,
            id_a: ctx.nodes[f].id,
            id_b: ctx.nodes[s].id,
            detail: d,
        });
    }
    ctx.issues += 1;
}

#[inline(never)]
fn sweep_boxes32<const BY_Y: bool>(boxes: &[LintBox32], ctx: &mut SweepCtx<'_>) {
    let nb = boxes.len();
    for i in 0..nb {
        let a = &boxes[i];
        let al = a.layer;
        let (aa1, ab0, ab1) = if BY_Y {
            (a.y1, a.x0, a.x1)
        } else {
            (a.x1, a.y0, a.y1)
        };
        for b in &boxes[i + 1..] {
            if b.layer != al {
                break;
            }
            let ba0 = if BY_Y { b.y0 } else { b.x0 };
            if ba0 >= aa1 {
                break;
            }
            let (bb0, bb1) = if BY_Y { (b.x0, b.x1) } else { (b.y0, b.y1) };
            if bb0 >= ab1 || ab0 >= bb1 {
                continue;
            }
            let ba1 = if BY_Y { b.y1 } else { b.x1 };
            let p0 = ba0 as i64;
            let p1 = aa1.min(ba1) as i64;
            let q0 = ab0.max(bb0) as i64;
            let q1 = ab1.min(bb1) as i64;
            let (ix0, ix1, iy0, iy1) = if BY_Y {
                (q0, q1, p0, p1)
            } else {
                (p0, p1, q0, q1)
            };
            check_and_record_overlap(ctx, a.idx as usize, b.idx as usize, ix0, ix1, iy0, iy1);
        }
    }
}

#[cold]
#[inline(never)]
fn sweep_boxes64<const BY_Y: bool>(boxes: &[LintBox64], ctx: &mut SweepCtx<'_>) {
    let nb = boxes.len();
    for i in 0..nb {
        let a = &boxes[i];
        let al = a.layer;
        let (aa1, ab0, ab1) = if BY_Y {
            (a.y1, a.x0, a.x1)
        } else {
            (a.x1, a.y0, a.y1)
        };
        for b in &boxes[i + 1..] {
            if b.layer != al {
                break;
            }
            let ba0 = if BY_Y { b.y0 } else { b.x0 };
            if ba0 >= aa1 {
                break;
            }
            let (bb0, bb1) = if BY_Y { (b.x0, b.x1) } else { (b.y0, b.y1) };
            if bb0 >= ab1 || ab0 >= bb1 {
                continue;
            }
            let ba1 = if BY_Y { b.y1 } else { b.x1 };
            let p0 = ba0;
            let p1 = aa1.min(ba1);
            let q0 = ab0.max(bb0);
            let q1 = ab1.min(bb1);
            let (ix0, ix1, iy0, iy1) = if BY_Y {
                (q0, q1, p0, p1)
            } else {
                (p0, p1, q0, q1)
            };
            check_and_record_overlap(ctx, a.idx as usize, b.idx as usize, ix0, ix1, iy0, iy1);
        }
    }
}

#[cold]
#[inline(never)]
fn lint_with_viewport_i64(
    ui: &Ui,
    vw: i32,
    vh: i32,
    out: &mut Vec<LintIssue>,
    max_issues: usize,
    sc: &mut LintScratch,
) -> usize {
    out.clear();
    let mut issues = 0usize;
    if ui.overflowed() {
        record_overflow(out, max_issues, &mut issues, ui.overflow_count());
    }
    let nodes = &ui.nodes;
    let ncount = nodes.len();
    let mask = sc.prepare(ncount);
    let gen_id = sc.gen_id;
    let ht = &mut sc.ht[..];
    let in_scroll = &mut sc.in_scroll[..ncount];
    sc.boxes64.clear();
    sc.boxes64.reserve(ncount);
    let boxes64 = &mut sc.boxes64;

    let mut sorted_x = true;
    let mut sorted_y = true;
    let mut sum_w = 0i128;
    let mut sum_h = 0i128;
    let mut min_x = i64::MAX;
    let mut max_x = i64::MIN;
    let mut min_y = i64::MAX;
    let mut max_y = i64::MIN;
    let mut prev_layer = i32::MIN;
    let mut prev_x0 = i64::MIN;
    let mut prev_y0 = i64::MIN;
    let mut any_scroll = false;

    for (i, a) in nodes.iter().enumerate() {
        if a.kind == WidgetKind::ScrollArea {
            any_scroll = true;
        }
        let p = a.parent_idx;
        let scroll_flag = if p < 0 || (p as usize) >= ncount {
            0u8
        } else if (p as usize) < i {
            let pu = p as usize;
            u8::from(nodes[pu].kind == WidgetKind::ScrollArea || in_scroll[pu] != 0)
        } else {
            let f = resolve_scroll_chain(nodes, in_scroll, i, p);
            if f != 0 {
                any_scroll = true;
            }
            f
        };
        in_scroll[i] = scroll_flag;

        if a.rect.w <= 0 || a.rect.h <= 0 {
            record_simple(
                out,
                max_issues,
                &mut issues,
                LintKind::ZeroSize,
                a.id,
                IdStr::new(),
                "widget has zero or negative dimensions",
            );
            continue;
        }

        let ax0 = a.rect.x as i64;
        let ay0 = a.rect.y as i64;
        let ax1 = ax0 + (a.rect.w as i64);
        let ay1 = ay0 + (a.rect.h as i64);

        if scroll_flag == 0 {
            if ax0 < 0 || ay0 < 0 || ax1 > vw as i64 || ay1 > vh as i64 {
                record_oob_viewport(out, max_issues, &mut issues, a, vw, vh);
            } else if p >= 0
                && (p as usize) < ncount
                && a.kind != WidgetKind::Toast
                && a.kind != WidgetKind::Modal
            {
                let pn = &nodes[p as usize];
                let px0 = pn.rect.x as i64;
                let py0 = pn.rect.y as i64;
                if ax0 < px0
                    || ay0 < py0
                    || ax1 > px0 + (pn.rect.w as i64)
                    || ay1 > py0 + (pn.rect.h as i64)
                {
                    record_oob_parent(out, max_issues, &mut issues, a, pn);
                }
            }
        }

        if !a.interactive {
            continue;
        }
        if a.clipped_label {
            record_simple(
                out,
                max_issues,
                &mut issues,
                LintKind::ClippedLabel,
                a.id,
                IdStr::new(),
                "interactive widget label is truncated",
            );
        }

        let id_bytes = a.id.as_bytes();
        if !id_bytes.is_empty() {
            let h = hash_id(id_bytes);
            let mut slot = (h as usize) & mask;
            loop {
                let e = ht[slot];
                if e.gen_id != gen_id {
                    ht[slot] = HtSlot {
                        gen_id,
                        hash: h,
                        node_idx: i as u32,
                        _pad: 0,
                    };
                    break;
                }
                if e.hash == h && nodes[e.node_idx as usize].id.as_bytes() == id_bytes {
                    record_simple(
                        out,
                        max_issues,
                        &mut issues,
                        LintKind::DupId,
                        nodes[e.node_idx as usize].id,
                        a.id,
                        "duplicate interactive widget id",
                    );
                }
                slot = (slot + 1) & mask;
            }
        }

        if prev_layer > a.layer || (prev_layer == a.layer && prev_x0 > ax0) {
            sorted_x = false;
        }
        if prev_layer > a.layer || (prev_layer == a.layer && prev_y0 > ay0) {
            sorted_y = false;
        }
        min_x = min_x.min(ax0);
        max_x = max_x.max(ax0);
        min_y = min_y.min(ay0);
        max_y = max_y.max(ay0);
        prev_layer = a.layer;
        prev_x0 = ax0;
        prev_y0 = ay0;
        sum_w += a.rect.w as i128;
        sum_h += a.rect.h as i128;

        boxes64.push(LintBox64 {
            layer: a.layer,
            idx: i as u32,
            x0: ax0,
            x1: ax1,
            y0: ay0,
            y1: ay1,
        });
    }

    if boxes64.len() <= 1 {
        return issues;
    }

    let span_x = (max_x as i128) - (min_x as i128) + 1;
    let span_y = (max_y as i128) - (min_y as i128) + 1;
    let sweep_y = sum_h * span_x < sum_w * span_y;
    let mut ctx = SweepCtx {
        nodes,
        in_scroll,
        any_scroll,
        out,
        max_issues,
        issues,
    };
    if sweep_y {
        if !sorted_y {
            boxes64.sort_unstable_by_key(|b| (b.layer, b.y0));
        }
        sweep_boxes64::<true>(boxes64, &mut ctx);
    } else {
        if !sorted_x {
            boxes64.sort_unstable_by_key(|b| (b.layer, b.x0));
        }
        sweep_boxes64::<false>(boxes64, &mut ctx);
    }
    ctx.issues
}

pub fn lint_with_viewport(
    ui: &Ui,
    vw: i32,
    vh: i32,
    out: &mut Vec<LintIssue>,
    max_issues: usize,
) -> usize {
    out.clear();
    let mut issues = 0usize;
    if ui.overflowed() {
        record_overflow(out, max_issues, &mut issues, ui.overflow_count());
    }

    let nodes = &ui.nodes;
    let ncount = nodes.len();
    if ncount == 0 {
        return issues;
    }

    LINT_SCRATCH.with(|cell| {
        let sc = &mut *cell.borrow_mut();
        let mask = sc.prepare(ncount);
        let gen_id = sc.gen_id;
        let ht = &mut sc.ht[..];
        let in_scroll = &mut sc.in_scroll[..ncount];
        let boxes = &mut sc.boxes32[..ncount];

        let mut sorted_x = true;
        let mut sorted_y = true;
        let mut any_scroll = false;
        let mut sum_w = 0i64;
        let mut sum_h = 0i64;
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        let mut prev_layer = i32::MIN;
        let mut prev_x0 = i32::MIN;
        let mut prev_y0 = i32::MIN;
        let mut nb = 0usize;

        for (i, a) in nodes.iter().enumerate() {
            if a.kind == WidgetKind::ScrollArea && !any_scroll {
                in_scroll[..i].fill(0);
                any_scroll = true;
            }
            let p = a.parent_idx;
            let scroll_flag = if (!any_scroll && p < i as i32) || p < 0 || (p as usize) >= ncount {
                0u8
            } else if (p as usize) < i {
                let pu = p as usize;
                u8::from(nodes[pu].kind == WidgetKind::ScrollArea || in_scroll[pu] != 0)
            } else {
                let f = resolve_scroll_chain(nodes, in_scroll, i, p);
                if f != 0 && !any_scroll {
                    in_scroll[..i].fill(0);
                    any_scroll = true;
                }
                f
            };
            if any_scroll {
                in_scroll[i] = scroll_flag;
            }

            if a.rect.w <= 0 || a.rect.h <= 0 {
                record_simple(
                    out,
                    max_issues,
                    &mut issues,
                    LintKind::ZeroSize,
                    a.id,
                    IdStr::new(),
                    "widget has zero or negative dimensions",
                );
                continue;
            }

            let (Some(ax1), Some(ay1)) =
                (a.rect.x.checked_add(a.rect.w), a.rect.y.checked_add(a.rect.h))
            else {
                issues = lint_with_viewport_i64(ui, vw, vh, out, max_issues, sc);
                return;
            };
            let ax0 = a.rect.x;
            let ay0 = a.rect.y;

            if scroll_flag == 0 {
                if ax0 < 0 || ay0 < 0 || ax1 > vw || ay1 > vh {
                    record_oob_viewport(out, max_issues, &mut issues, a, vw, vh);
                } else if p >= 0
                    && (p as usize) < ncount
                    && a.kind != WidgetKind::Toast
                    && a.kind != WidgetKind::Modal
                {
                    let pn = &nodes[p as usize];
                    let (Some(px1), Some(py1)) =
                        (pn.rect.x.checked_add(pn.rect.w), pn.rect.y.checked_add(pn.rect.h))
                    else {
                        issues = lint_with_viewport_i64(ui, vw, vh, out, max_issues, sc);
                        return;
                    };
                    if ax0 < pn.rect.x || ay0 < pn.rect.y || ax1 > px1 || ay1 > py1 {
                        record_oob_parent(out, max_issues, &mut issues, a, pn);
                    }
                }
            }

            if !a.interactive {
                continue;
            }

            if a.clipped_label {
                record_simple(
                    out,
                    max_issues,
                    &mut issues,
                    LintKind::ClippedLabel,
                    a.id,
                    IdStr::new(),
                    "interactive widget label is truncated",
                );
            }

            let id_bytes = a.id.as_bytes();
            if !id_bytes.is_empty() {
                let h = hash_id(id_bytes);
                let mut slot = (h as usize) & mask;
                loop {
                    let e = ht[slot];
                    if e.gen_id != gen_id {
                        ht[slot] = HtSlot {
                            gen_id,
                            hash: h,
                            node_idx: i as u32,
                            _pad: 0,
                        };
                        break;
                    }
                    if e.hash == h && nodes[e.node_idx as usize].id.as_bytes() == id_bytes {
                        record_simple(
                            out,
                            max_issues,
                            &mut issues,
                            LintKind::DupId,
                            nodes[e.node_idx as usize].id,
                            a.id,
                            "duplicate interactive widget id",
                        );
                    }
                    slot = (slot + 1) & mask;
                }
            }

            if prev_layer > a.layer || (prev_layer == a.layer && prev_x0 > ax0) {
                sorted_x = false;
            }
            if prev_layer > a.layer || (prev_layer == a.layer && prev_y0 > ay0) {
                sorted_y = false;
            }
            min_x = min_x.min(ax0);
            max_x = max_x.max(ax0);
            min_y = min_y.min(ay0);
            max_y = max_y.max(ay0);
            prev_layer = a.layer;
            prev_x0 = ax0;
            prev_y0 = ay0;
            sum_w += a.rect.w as i64;
            sum_h += a.rect.h as i64;

            boxes[nb] = LintBox32 {
                layer: a.layer,
                idx: i as u32,
                x0: ax0,
                x1: ax1,
                y0: ay0,
                y1: ay1,
            };
            nb += 1;
        }

        if nb <= 1 {
            return;
        }

        let boxes = &mut boxes[..nb];
        let span_x = (max_x as i128) - (min_x as i128) + 1;
        let span_y = (max_y as i128) - (min_y as i128) + 1;
        let sweep_y = (sum_h as i128) * span_x < (sum_w as i128) * span_y;

        let mut ctx = SweepCtx {
            nodes,
            in_scroll,
            any_scroll,
            out,
            max_issues,
            issues,
        };
        if sweep_y {
            if !sorted_y {
                boxes.sort_unstable_by_key(|b| (b.layer, b.y0));
            }
            sweep_boxes32::<true>(boxes, &mut ctx);
        } else {
            if !sorted_x {
                boxes.sort_unstable_by_key(|b| (b.layer, b.x0));
            }
            sweep_boxes32::<false>(boxes, &mut ctx);
        }
        issues = ctx.issues;
    });

    issues
}

pub fn lint(ui: &Ui, max_issues: usize) -> Vec<LintIssue> {
    let mut out = Vec::new();
    lint_into(ui, &mut out, max_issues);
    out
}

pub fn lint_into(ui: &Ui, out: &mut Vec<LintIssue>, max_issues: usize) -> usize {
    let (vw, vh) = infer_viewport(ui);
    lint_with_viewport(ui, vw, vh, out, max_issues)
}

pub fn capabilities_json() -> String {
    format!(
        "{{\"framework\":\"kbit\",\"version\":\"{}\",\"version_major\":{},\"version_minor\":{},\
         \"version_patch\":{},\"language\":\"Rust\",\"threads\":1,\"malloc_per_frame\":false,\
         \"limits\":{{\"ui_max_nodes\":{},\"ui_max_stack\":{},\"overlay_stack_max\":{},\
         \"loop_max_fds\":{},\"loop_max_timers\":{},\"table_max_cols\":{},\"ipc_max_clients\":{}}},\
         \"widget_count\":{},\"features\":[\"wayland\",\"fractional_scale\",\"csd\",\"ssd\",\
         \"clipboard\",\"primary_selection\",\"ime\",\"dnd\",\"popups\",\"subsurfaces\",\
         \"headless_test\",\"layout_linter\",\"png_snapshot\",\"toml\",\"ipc\",\"proc\",\
         \"portal_picker\",\"inspect_socket\"],\"inspect_commands\":[\"INFO\",\"TREE\",\"LINT\",\
         \"CLICK\",\"MOVE\",\"DRAG\",\"DBLCLICK\",\"RCLICK\",\"SCROLL\",\"HSCROLL\",\"KEY\",\
         \"TYPE\",\"SNAP\",\"QUIT\"]}}",
        crate::VERSION_STR,
        crate::VERSION_MAJOR,
        crate::VERSION_MINOR,
        crate::VERSION_PATCH,
        UI_MAX_NODES,
        UI_MAX_STACK,
        UI_OVERLAY_STACK_MAX,
        LOOP_MAX_FDS,
        LOOP_MAX_TIMERS,
        TABLE_MAX_COLS,
        IPC_MAX_CLIENTS,
        WIDGET_KIND_COUNT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::LabelStr;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_tmp(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        PathBuf::from(format!(
            "/tmp/kbit_rs_test_{}_{}_{}",
            std::process::id(),
            nanos,
            name
        ))
    }

    fn make_node(
        id: &str,
        label: &str,
        kind: WidgetKind,
        rect: Rect,
        clip: Rect,
        parent_idx: i32,
        interactive: bool,
    ) -> Node {
        Node {
            id: IdStr::from_str_trunc(id),
            label: LabelStr::from_str_trunc(label),
            kind,
            rect,
            clip,
            parent_idx,
            interactive,
            ..Node::default()
        }
    }

    #[test]
    fn capabilities_json_fields() {
        let json = capabilities_json();
        assert!(json.contains("\"framework\":\"kbit\""));
        assert!(json.contains("\"version\":\"0.5.0\""));
        assert!(json.contains("\"threads\":1"));
        assert!(json.contains("\"malloc_per_frame\":false"));
        assert!(json.contains("\"ui_max_nodes\":384"));
        assert!(json.contains("\"ui_max_stack\":24"));
        assert!(json.contains("\"overlay_stack_max\":4"));
        assert!(json.contains("\"widget_count\":34"));
        assert!(json.contains("\"INFO\""));
        assert!(json.contains("\"LINT\""));
        assert!(json.contains("\"TREE\""));
    }

    #[test]
    fn png_encode_write_and_checksums() {
        assert!(encode_png(&[], 0, 10, 10).is_none());
        assert!(encode_png(&[0; 10], 5, 2, 4).is_none());
        assert!(encode_png(&[0; 10], 16385, 1, 16385).is_none());

        let dims = [(1, 1), (7, 3), (64, 64), (257, 131)];
        let mut seed = 0xCAFE_BABEu32;
        for (w, h) in dims {
            let mut px = vec![0u32; (w * h) as usize];
            for p in &mut px {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                *p = seed;
            }
            let bytes = encode_png(&px, w, h, w).unwrap();
            assert_eq!(&bytes[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
            assert_eq!(&bytes[12..16], b"IHDR");
            assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), w as u32);
            assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), h as u32);
            assert_eq!(&bytes[37..41], b"IDAT");
            assert_eq!(&bytes[bytes.len() - 8..bytes.len() - 4], b"IEND");

            let path = unique_tmp(&format!("snap_{w}x{h}.png"));
            assert!(png_write(&path, &px, w, h, w));
            let disk = fs::read(&path).unwrap();
            let _ = fs::remove_file(&path);
            assert_eq!(disk, bytes);
        }

        let mut s1 = 1u32;
        let mut s2 = 0u32;
        let sample = b"Wikipedia";
        png_adler32(sample, &mut s1, &mut s2);
        assert_eq!((s2 << 16) | s1, 0x11E6_0398);

        let crc = png_crc32(0xFFFF_FFFF, b"123456789") ^ 0xFFFF_FFFF;
        assert_eq!(crc, 0xCBF4_3926);
    }

    #[test]
    fn png_stride_padding() {
        let w = 5;
        let h = 3;
        let stride = 8;
        let mut px = vec![0xDEAD_BEEFu32; (stride * h) as usize];
        for y in 0..h {
            for x in 0..w {
                px[(y * stride + x) as usize] = 0xFF00_0000 | ((x as u32) << 16) | ((y as u32) << 8);
            }
        }
        let with_stride = encode_png(&px, w, h, stride).unwrap();
        let mut packed = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                packed.push(px[(y * stride + x) as usize]);
            }
        }
        let without_stride = encode_png(&packed, w, h, w).unwrap();
        assert_eq!(with_stride, without_stride);
    }

    #[test]
    fn linter_detects_all_issue_kinds_and_tree_json_escapes() {
        let mut h = TestHarness::new(300, 200, 1).unwrap();
        let vp = Rect::new(0, 0, 300, 200);
        h.ui.nodes.push(make_node(
            "dup",
            "A",
            WidgetKind::Button,
            Rect::new(10, 10, 80, 30),
            vp,
            -1,
            true,
        ));
        h.ui.nodes.push(make_node(
            "dup",
            "B",
            WidgetKind::Button,
            Rect::new(40, 20, 80, 30),
            vp,
            -1,
            true,
        ));
        h.ui.nodes.push(make_node(
            "oob",
            "C",
            WidgetKind::Button,
            Rect::new(280, 10, 80, 30),
            vp,
            -1,
            true,
        ));
        h.ui.nodes.push(make_node(
            "zero",
            "D",
            WidgetKind::Button,
            Rect::new(10, 80, 0, 20),
            vp,
            -1,
            true,
        ));
        let mut clipped = make_node(
            "bad\"\\id_0",
            "Long\nLabel",
            WidgetKind::Button,
            Rect::new(10, 120, 80, 30),
            vp,
            -1,
            true,
        );
        clipped.clipped_label = true;
        h.ui.nodes.push(clipped);

        let issues = h.lint(16);
        assert!(issues.iter().any(|i| i.kind == LintKind::Oob));
        assert!(issues.iter().any(|i| i.kind == LintKind::Overlap));
        assert!(issues.iter().any(|i| i.kind == LintKind::ZeroSize));
        assert!(issues.iter().any(|i| i.kind == LintKind::DupId));
        assert!(issues.iter().any(|i| i.kind == LintKind::ClippedLabel));

        let json = h.tree_json();
        assert!(json.contains("\"width\":300,\"height\":200,\"scale\":1"));
        assert!(json.contains("bad\\\"\\\\id_0"));
        assert!(json.contains("Long\\nLabel"));
    }

    #[test]
    fn linter_scales_to_thousands_of_nodes() {
        let mut ui = Ui::new();
        let vp = Rect::new(0, 0, 4000, 4000);
        for row in 0..50 {
            for col in 0..40 {
                let id = format!("n_{row}_{col}");
                ui.nodes.push(make_node(
                    &id,
                    &id,
                    WidgetKind::Button,
                    Rect::new(col * 90 + 10, row * 40 + 10, 80, 30),
                    vp,
                    -1,
                    true,
                ));
            }
        }
        assert_eq!(ui.nodes.len(), 2000);
        let mut out = Vec::new();
        let total = lint_with_viewport(&ui, 4000, 4000, &mut out, 32);
        assert_eq!(total, 0);
        assert!(out.is_empty());

        ui.nodes.push(make_node(
            "n_25_20",
            "conflict",
            WidgetKind::Button,
            Rect::new(20 * 90 + 15, 25 * 40 + 15, 80, 30),
            vp,
            -1,
            true,
        ));
        let total2 = lint_with_viewport(&ui, 4000, 4000, &mut out, 32);
        assert_eq!(total2, 2);
        assert!(out.iter().any(|i| i.kind == LintKind::DupId));
        assert!(out.iter().any(|i| i.kind == LintKind::Overlap));
    }

    #[test]
    fn harness_basic_lifecycle_and_lookup() {
        assert!(TestHarness::new(0, 100, 1).is_none());
        assert!(TestHarness::new(100, -1, 1).is_none());
        let mut h = TestHarness::new(320, 240, 2).unwrap();
        assert_eq!(h.px.len(), 320 * 240);
        assert_eq!(h.scale, 2);
        assert_eq!(h.now_ms, 1000);

        h.advance_ms(250);
        assert_eq!(h.now_ms, 1250);
        h.advance_ms(-100);
        assert_eq!(h.now_ms, 1250);

        assert!(h.resize(400, 300, 99));
        assert_eq!(h.w, 400);
        assert_eq!(h.h, 300);
        assert_eq!(h.scale, 16);
        assert_eq!(h.px.len(), 400 * 300);

        h.ui.nodes.push(make_node(
            "btn_1",
            "Click Me",
            WidgetKind::Button,
            Rect::new(10, 20, 100, 30),
            Rect::new(0, 0, 400, 300),
            -1,
            true,
        ));
        assert_eq!(h.find_by_kind(WidgetKind::Button).count(), 1);
        assert_eq!(h.find_by_text("Click Me").unwrap().id.as_str(), "btn_1");
    }

    #[test]
    fn linter_edge_cases_scroll_parent_overflow_and_i64_coords() {
        let mut ui = Ui::new();
        let vp = Rect::new(0, 0, 400, 300);
        ui.nodes.push(make_node(
            "panel",
            "",
            WidgetKind::Container,
            Rect::new(10, 10, 100, 100),
            vp,
            -1,
            false,
        ));
        ui.nodes.push(make_node(
            "child_oob",
            "",
            WidgetKind::Button,
            Rect::new(90, 20, 40, 20),
            vp,
            0,
            true,
        ));
        ui.nodes.push(make_node(
            "toast_ok",
            "",
            WidgetKind::Toast,
            Rect::new(200, 200, 100, 30),
            vp,
            0,
            false,
        ));
        ui.nodes.push(make_node(
            "scroll",
            "",
            WidgetKind::ScrollArea,
            Rect::new(10, 120, 100, 100),
            vp,
            -1,
            false,
        ));
        ui.nodes.push(make_node(
            "s_item_off",
            "",
            WidgetKind::Button,
            Rect::new(10, 350, 80, 20),
            Rect::new(10, 120, 100, 100),
            3,
            true,
        ));
        ui.nodes.push(make_node(
            "s_item_off2",
            "",
            WidgetKind::Button,
            Rect::new(10, 350, 80, 20),
            Rect::new(10, 120, 100, 100),
            3,
            true,
        ));

        let mut out = Vec::new();
        let total = lint_with_viewport(&ui, 400, 300, &mut out, 32);
        assert_eq!(total, 1);
        assert_eq!(out[0].kind, LintKind::Oob);
        assert_eq!(out[0].id_a.as_str(), "child_oob");
        assert_eq!(out[0].id_b.as_str(), "panel");

        ui.node_overflow_count = 3;
        let total_ov = lint_with_viewport(&ui, 400, 300, &mut out, 32);
        assert_eq!(total_ov, 2);
        assert_eq!(out[0].id_a.as_str(), "node_overflow");

        let mut ui64 = Ui::new();
        ui64.nodes.push(make_node(
            "huge_a",
            "",
            WidgetKind::Button,
            Rect::new(i32::MAX - 10, 10, 50, 20),
            vp,
            -1,
            true,
        ));
        ui64.nodes.push(make_node(
            "huge_b",
            "",
            WidgetKind::Button,
            Rect::new(i32::MAX - 5, 15, 50, 20),
            vp,
            -1,
            true,
        ));
        let total64 = lint_with_viewport(&ui64, 400, 300, &mut out, 32);
        assert!(total64 >= 3);
        assert!(out.iter().any(|i| i.kind == LintKind::Overlap));
    }

    #[test]
    fn harness_assert_clean_passes_and_catches_issues() {
        let mut h = TestHarness::new(320, 240, 1).unwrap();
        h.frame(|f| {
            f.col("root", 0, 0, 8, 8, |f| {
                f.label("lbl", "Clean", f.theme.text_pri);
            });
        });
        h.assert_clean();

        let mut bad = TestHarness::new(320, 240, 1).unwrap();
        bad.ui.nodes.push(make_node(
            "oob",
            "",
            WidgetKind::Button,
            Rect::new(300, 10, 50, 20),
            Rect::new(0, 0, 320, 240),
            -1,
            true,
        ));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bad.assert_clean()));
        assert!(caught.is_err());

        let mut ov = TestHarness::new(320, 240, 1).unwrap();
        ov.ui.node_overflow_count = 1;
        let caught_ov = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ov.assert_clean()));
        assert!(caught_ov.is_err());
    }
}
