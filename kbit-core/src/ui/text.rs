use crate::draw;
use crate::font;
use crate::types::{
    BTN_MIDDLE, Canvas, Cursor, FONT_H, FONT_W, FontBackend, IdStr, InputOutcome, KEY_BACKSPACE,
    KEY_DELETE, KEY_DOWN, KEY_END, KEY_ESCAPE, KEY_HOME, KEY_ISO_LEFT_TAB, KEY_LEFT, KEY_PAGE_DOWN,
    KEY_PAGE_UP, KEY_RIGHT, KEY_TAB, KEY_UP, LayoutDir, MOD_ALT, MOD_CTRL, MOD_SHIFT, Rect,
    TextAreaOpts, TextInputOpts, TextStyle, UI_ID_MAX, WidgetKind, fnv1a, is_enter_key,
};
use crate::ui::scroll::{make_suffixed_id, sb_rects};
use crate::ui::{SbLayout, Ui, UiFrame};

const TEXT_SLOT_COUNT: usize = 16;
const UNDO_MAX_NODES: usize = 32;
const UNDO_ARENA_SIZE: usize = 32768;
const UNDO_MAX_SNAP: usize = 4096;
const UNDO_COALESCE_MS: i64 = 1500;
const WRAP_CACHE_SLOTS: usize = 8;
const WRAP_CHECKPOINTS: usize = 64;
const CLIP_MAX_BYTES: usize = 4096;

const MASK_STARS: &str = "****************************************************************************************************************************************************************************************************************************************************************";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
enum UndoKind {
    #[default]
    None = 0,
    Ins = 1,
    Bs = 2,
    Del = 3,
    Other = 4,
}

#[derive(Clone, Copy, Default)]
struct TextSlot {
    id: IdStr,
    scroll_x: i32,
    caret_pos: i32,
    sel_anchor: i32,
    sel_head: i32,
    last_edit_caret: i32,
    last_edit_len: i32,
    last_used: u64,
    last_edit_ms: i64,
    last_edit_kind: UndoKind,
    used: bool,
    last_edit_space: bool,
}

#[derive(Clone, Copy, Default)]
struct UndoNode {
    seq: u32,
    id: IdStr,
    arena_off: usize,
    len: usize,
    caret: i32,
    is_redo: bool,
    valid: bool,
}

#[derive(Clone, Copy)]
struct WrapCacheEntry {
    fb_tag: u64,
    id_hash: u32,
    len: usize,
    chash: u64,
    last_used: u64,
    inner_w: i32,
    scale: i32,
    total_lines: i32,
    max_line_w: i32,
    cp_stride: usize,
    cp_count: usize,
    cp_off: [usize; WRAP_CHECKPOINTS],
    word_wrap: bool,
    has_tail: bool,
    used: bool,
}

impl Default for WrapCacheEntry {
    fn default() -> Self {
        Self {
            fb_tag: 0,
            id_hash: 0,
            len: 0,
            chash: 0,
            last_used: 0,
            inner_w: 0,
            scale: 1,
            total_lines: 0,
            max_line_w: 0,
            cp_stride: 1,
            cp_count: 0,
            cp_off: [0; WRAP_CHECKPOINTS],
            word_wrap: false,
            has_tail: false,
            used: false,
        }
    }
}

pub(crate) struct TextRuntime {
    slots: [TextSlot; TEXT_SLOT_COUNT],
    slot_tick: u64,
    focus_track_id: IdStr,
    undo_nodes: [UndoNode; UNDO_MAX_NODES],
    undo_arena: Vec<u8>,
    undo_tmp: Vec<u8>,
    undo_head: usize,
    undo_seq: u32,
    wcache: [WrapCacheEntry; WRAP_CACHE_SLOTS],
    wcache_tick: u64,
    clip_buf: String,
    clean_buf: String,
}

impl Default for TextRuntime {
    fn default() -> Self {
        Self {
            slots: [TextSlot::default(); TEXT_SLOT_COUNT],
            slot_tick: 0,
            focus_track_id: IdStr::new(),
            undo_nodes: [UndoNode::default(); UNDO_MAX_NODES],
            undo_arena: Vec::new(),
            undo_tmp: Vec::new(),
            undo_head: 0,
            undo_seq: 0,
            wcache: [WrapCacheEntry::default(); WRAP_CACHE_SLOTS],
            wcache_tick: 0,
            clip_buf: String::new(),
            clean_buf: String::new(),
        }
    }
}

impl TextRuntime {
    fn slot_lookup(&mut self, nid: &str, create: bool) -> Option<usize> {
        if nid.is_empty() {
            return None;
        }
        let mut pick = 0usize;
        for i in 0..TEXT_SLOT_COUNT {
            if self.slots[i].used && self.slots[i].id.eq_str(nid) {
                self.slot_tick = self.slot_tick.wrapping_add(1);
                self.slots[i].last_used = self.slot_tick;
                return Some(i);
            }
            if !self.slots[i].used
                || (self.slots[pick].used && self.slots[i].last_used < self.slots[pick].last_used)
            {
                pick = i;
            }
        }
        if !create {
            return None;
        }
        self.slot_tick = self.slot_tick.wrapping_add(1);
        self.slots[pick] = TextSlot {
            id: IdStr::from_str_trunc(nid),
            last_used: self.slot_tick,
            used: true,
            ..TextSlot::default()
        };
        Some(pick)
    }

    fn undo_reset_coalesce(&mut self, slot: Option<usize>) {
        if let Some(si) = slot {
            self.slots[si].last_edit_kind = UndoKind::None;
            self.slots[si].last_edit_space = false;
        }
    }

    fn undo_push(&mut self, nid: &str, text: &str, caret: i32, is_redo: bool) {
        let len = text.len();
        if nid.is_empty() || len > UNDO_MAX_SNAP {
            return;
        }
        let mut off = 0usize;
        if len > 0 {
            if self.undo_arena.len() < UNDO_ARENA_SIZE {
                self.undo_arena.resize(UNDO_ARENA_SIZE, 0);
            }
            if self.undo_head + len > UNDO_ARENA_SIZE {
                self.undo_head = 0;
            }
            off = self.undo_head;
            let end = off + len;
            for node in &mut self.undo_nodes {
                if node.valid
                    && node.len > 0
                    && node.arena_off < end
                    && node.arena_off + node.len > off
                {
                    node.valid = false;
                }
            }
            self.undo_arena[off..end].copy_from_slice(text.as_bytes());
            self.undo_head = end;
        }
        let mut pick = 0usize;
        let mut oldest = u32::MAX;
        for (i, node) in self.undo_nodes.iter().enumerate() {
            if !node.valid {
                pick = i;
                break;
            }
            if node.seq <= oldest {
                oldest = node.seq;
                pick = i;
            }
        }
        self.undo_seq = self.undo_seq.wrapping_add(1);
        self.undo_nodes[pick] = UndoNode {
            seq: self.undo_seq,
            id: IdStr::from_str_trunc(nid),
            arena_off: off,
            len,
            caret,
            is_redo,
            valid: true,
        };
    }

    #[allow(clippy::too_many_arguments)]
    fn undo_before_edit(
        &mut self,
        nid: &str,
        slot: Option<usize>,
        buf: &str,
        caret: i32,
        now_ms: i64,
        kind: UndoKind,
        sp: bool,
        force_new: bool,
    ) {
        for node in &mut self.undo_nodes {
            if node.valid && node.is_redo && node.id.eq_str(nid) {
                node.valid = false;
            }
        }
        let len = buf.len() as i32;
        let coal = !force_new
            && slot.is_some_and(|si| {
                let s = &self.slots[si];
                matches!(kind, UndoKind::Ins | UndoKind::Bs | UndoKind::Del)
                    && s.last_edit_kind == kind
                    && s.last_edit_caret == caret
                    && s.last_edit_len == len
                    && now_ms >= s.last_edit_ms
                    && now_ms - s.last_edit_ms <= UNDO_COALESCE_MS
                    && (kind != UndoKind::Ins || !(s.last_edit_space && !sp))
            });
        if !coal {
            self.undo_push(nid, buf, caret, false);
        }
    }

    fn undo_after_edit(
        &mut self,
        slot: Option<usize>,
        now_ms: i64,
        kind: UndoKind,
        caret: i32,
        len: i32,
        sp: bool,
    ) {
        if let Some(si) = slot {
            let s = &mut self.slots[si];
            s.last_edit_ms = now_ms;
            s.last_edit_caret = caret;
            s.last_edit_len = len;
            s.last_edit_kind = kind;
            s.last_edit_space = sp;
        }
    }

    fn undo_apply(
        &mut self,
        nid: &str,
        slot: Option<usize>,
        buf: &mut String,
        max_bytes: usize,
        caret_io: &mut i32,
        redo: bool,
    ) -> bool {
        let mut pick: Option<usize> = None;
        let mut best = 0u32;
        for (i, node) in self.undo_nodes.iter().enumerate() {
            if node.valid
                && node.is_redo == redo
                && node.id.eq_str(nid)
                && (pick.is_none() || node.seq >= best)
            {
                best = node.seq;
                pick = Some(i);
            }
        }
        let pi = match pick {
            Some(i) => i,
            None => return false,
        };
        let nlen = self.undo_nodes[pi].len.min(UNDO_MAX_SNAP);
        let tc = self.undo_nodes[pi].caret;
        let off = self.undo_nodes[pi].arena_off;
        self.undo_tmp.clear();
        if nlen > 0 && off + nlen <= self.undo_arena.len() {
            self.undo_tmp
                .extend_from_slice(&self.undo_arena[off..off + nlen]);
        }
        self.undo_nodes[pi].valid = false;

        self.undo_push(nid, buf.as_str(), *caret_io, !redo);

        let actual_len = self.undo_tmp.len();
        let mut take = actual_len.min(max_bytes);
        while take > 0 && take < actual_len && (self.undo_tmp[take] & 0xC0) == 0x80 {
            take -= 1;
        }
        if let Ok(restored) = core::str::from_utf8(&self.undo_tmp[..take]) {
            buf.clear();
            buf.push_str(restored);
        }
        *caret_io = utf8_snap_boundary(buf.as_str(), tc) as i32;
        self.undo_reset_coalesce(slot);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn wcache_get(
        &mut self,
        id_h: u32,
        s: &str,
        chash: u64,
        iw: i32,
        sc: i32,
        wrap: bool,
        tail: bool,
    ) -> usize {
        let fb = font_backend_tag(sc);
        let len = s.len();
        let mut pick = 0usize;
        for i in 0..WRAP_CACHE_SLOTS {
            let e = &self.wcache[i];
            if e.used
                && e.id_hash == id_h
                && e.len == len
                && e.chash == chash
                && e.inner_w == iw
                && e.scale == sc
                && e.fb_tag == fb
                && e.word_wrap == wrap
                && e.has_tail == tail
            {
                self.wcache_tick = self.wcache_tick.wrapping_add(1);
                self.wcache[i].last_used = self.wcache_tick;
                return i;
            }
            if !e.used || (self.wcache[pick].used && e.last_used < self.wcache[pick].last_used) {
                pick = i;
            }
        }
        let mut entry = WrapCacheEntry {
            fb_tag: fb,
            id_hash: id_h,
            len,
            chash,
            inner_w: iw,
            scale: sc,
            cp_stride: 1,
            word_wrap: wrap,
            has_tail: tail,
            used: true,
            ..WrapCacheEntry::default()
        };
        let mut lines = 0usize;
        let mut max_px = 0i32;
        let mut off = 0usize;
        let mut done_tail = false;
        while lines < 1_000_000 {
            let Some((ls, vl)) = ml_next_line(s, iw, sc, wrap, tail, &mut off, &mut done_tail)
            else {
                break;
            };
            if lines == entry.cp_count * entry.cp_stride {
                if entry.cp_count == WRAP_CHECKPOINTS {
                    for k in 0..(WRAP_CHECKPOINTS / 2) {
                        entry.cp_off[k] = entry.cp_off[k * 2];
                    }
                    entry.cp_count = WRAP_CHECKPOINTS / 2;
                    entry.cp_stride *= 2;
                }
                if lines == entry.cp_count * entry.cp_stride {
                    entry.cp_off[entry.cp_count] = ls;
                    entry.cp_count += 1;
                }
            }
            if !wrap && vl > 0 {
                let w = font::text_width_bytes(&s.as_bytes()[ls..ls + vl], sc);
                if w > max_px {
                    max_px = w;
                }
            }
            lines += 1;
        }
        entry.total_lines = if tail && lines == 0 { 1 } else { lines as i32 };
        entry.max_line_w = max_px;
        self.wcache_tick = self.wcache_tick.wrapping_add(1);
        entry.last_used = self.wcache_tick;
        self.wcache[pick] = entry;
        pick
    }
}

#[inline]
fn font_backend_tag(scale: i32) -> u64 {
    if !font::has_backend() {
        return 0;
    }
    font::with_backend(|b| {
        let ptr = (b as *const dyn FontBackend).cast::<()>() as usize as u64;
        let lh = b.line_h(scale) as u64;
        let gw = b.glyph_w(b'M' as u32, scale) as u64;
        ptr ^ lh.rotate_left(17) ^ gw.rotate_left(37) ^ 1
    })
    .unwrap_or(0)
}

#[inline(always)]
fn clamp_i64(v: i64, lo: i64, hi: i64) -> i64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline(always)]
fn i64_to_int_pos(v: i64) -> i32 {
    if v < 0 {
        0
    } else if v > i32::MAX as i64 {
        i32::MAX
    } else {
        v as i32
    }
}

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

#[inline]
fn utf8_snap_boundary(s: &str, pos: i32) -> usize {
    let len = s.len();
    if len == 0 || pos <= 0 {
        return 0;
    }
    let mut p = (pos as usize).min(len);
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

#[inline]
fn utf8_char_count_upto(s: &str, bp: usize) -> usize {
    let p = utf8_snap_boundary(s, bp.min(i32::MAX as usize) as i32);
    s[..p].chars().count()
}

#[inline]
fn utf8_byte_for_char(s: &str, tc: usize) -> usize {
    if tc == 0 || s.is_empty() {
        return 0;
    }
    match s.char_indices().nth(tc) {
        Some((idx, _)) => idx,
        None => s.len(),
    }
}

#[inline]
fn text_x_for_byte(s: &str, bp: i32, sc: i32, pw: bool) -> i32 {
    let b = utf8_snap_boundary(s, bp);
    if pw {
        (utf8_char_count_upto(s, b) as i32)
            .saturating_mul(FONT_W)
            .saturating_mul(sc)
    } else {
        font::x_for_byte_n(s.as_bytes(), b as i32, sc)
    }
}

#[inline]
fn text_byte_for_x(s: &str, tx: i32, sc: i32, pw: bool) -> usize {
    if s.is_empty() || tx <= 0 {
        return 0;
    }
    if pw {
        let adv = FONT_W * sc;
        if adv <= 0 {
            return 0;
        }
        let total_chars = s.chars().count();
        let ch = ((tx + adv / 2) / adv).clamp(0, total_chars as i32) as usize;
        utf8_byte_for_char(s, ch)
    } else {
        utf8_snap_boundary(s, font::byte_for_x_n(s.as_bytes(), tx, sc))
    }
}

#[inline]
fn text_total_w(s: &str, sc: i32, pw: bool) -> i32 {
    if s.is_empty() {
        return 0;
    }
    if pw {
        (s.chars().count() as i32)
            .saturating_mul(FONT_W)
            .saturating_mul(sc)
    } else {
        font::text_width_bytes(s.as_bytes(), sc)
    }
}

#[inline]
fn word_cls(c: u8) -> u8 {
    if c.is_ascii_whitespace() {
        0
    } else if c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80 {
        1
    } else {
        2
    }
}

fn word_bounds_at(s: &str, pos: usize) -> (usize, usize) {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len == 0 {
        return (0, 0);
    }
    let mut p = utf8_snap_boundary(s, pos.min(i32::MAX as usize) as i32);
    if p == len {
        p = utf8_prev_byte(s, len);
    }
    let cls = word_cls(bytes[p]);
    let mut lo = p;
    let mut hi = p;
    while lo > 0 {
        let prev = utf8_prev_byte(s, lo);
        if word_cls(bytes[prev]) != cls {
            break;
        }
        lo = prev;
    }
    while hi < len && word_cls(bytes[hi]) == cls {
        hi = utf8_next_byte(s, hi);
    }
    (lo, hi)
}

fn logical_line_bounds(s: &str, pos: usize) -> (usize, usize) {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len == 0 {
        return (0, 0);
    }
    let p = utf8_snap_boundary(s, pos.min(i32::MAX as usize) as i32);
    let mut lo = p;
    let mut hi = p;
    while lo > 0 && bytes[lo - 1] != b'\n' {
        lo -= 1;
    }
    while hi < len && bytes[hi] != b'\n' {
        hi += 1;
    }
    (lo, hi)
}

#[inline]
fn sel_owns(ui: &Ui, nid: &str) -> bool {
    !ui.sel_id.is_empty() && !nid.is_empty() && ui.sel_id.eq_str(nid)
}

#[inline]
fn sel_get_range(ui: &Ui, nid: &str, s: &str) -> Option<(usize, usize)> {
    if !sel_owns(ui, nid) {
        return None;
    }
    let a = utf8_snap_boundary(s, ui.sel_anchor);
    let h = utf8_snap_boundary(s, ui.sel_head);
    let (lo, hi) = if a <= h { (a, h) } else { (h, a) };
    if lo < hi { Some((lo, hi)) } else { None }
}

#[inline]
fn sel_set(ui: &mut Ui, nid: &str, a: usize, h: usize) {
    ui.sel_id.set(nid);
    ui.sel_anchor = a as i32;
    ui.sel_head = h as i32;
}

#[inline]
fn sel_collapse(ui: &mut Ui, nid: &str, pos: usize) {
    sel_set(ui, nid, pos, pos);
    ui.text_select_all = false;
}

#[inline]
fn sel_clear_if_owner(ui: &mut Ui, nid: &str) {
    if nid.is_empty() || sel_owns(ui, nid) {
        ui.sel_id.clear();
        ui.sel_anchor = 0;
        ui.sel_head = 0;
        ui.text_dragging = false;
        ui.text_select_all = false;
    }
}

#[inline(never)]
fn hash_bytes64(bytes: &[u8]) -> u64 {
    let len = bytes.len();
    let (chunks32, tail32) = bytes.as_chunks::<32>();
    #[cfg(target_feature = "avx2")]
    let mut h = {
        const K0: u64 = 0x9E37_79B1;
        const K1: u64 = 0x85EB_CA77;
        let mut acc: [u64; 4] = [
            0x9E37_79B9_7F4A_7C15u64 ^ (len as u64),
            0xBF58_476D_1CE4_E5B9u64,
            0x94D0_49BB_1331_11EBu64,
            0xD6E8_FEB8_6659_FD93u64,
        ];
        let mut mix: [u64; 4] = [0; 4];
        for c in chunks32 {
            let mut w = [0u64; 4];
            for i in 0..4 {
                let b = i * 8;
                w[i] = u64::from_le_bytes([
                    c[b],
                    c[b + 1],
                    c[b + 2],
                    c[b + 3],
                    c[b + 4],
                    c[b + 5],
                    c[b + 6],
                    c[b + 7],
                ]);
            }
            for i in 0..4 {
                let lo = (w[i] ^ K0) & 0xFFFF_FFFF;
                let hi = (w[i] >> 32) ^ K1;
                let p = lo.wrapping_mul(hi).wrapping_add(w[i]);
                acc[i] = acc[i].wrapping_add(p);
                mix[i] = mix[i].wrapping_add(acc[i]);
            }
        }
        (acc[0] ^ mix[2].rotate_left(13))
            .wrapping_add((acc[1] ^ mix[3].rotate_left(29)).rotate_left(7))
            .wrapping_add((acc[2] ^ mix[0].rotate_left(19)).rotate_left(17))
            .wrapping_add((acc[3] ^ mix[1].rotate_left(37)).rotate_left(31))
    };
    #[cfg(not(target_feature = "avx2"))]
    let mut h = {
        let mut h0 = 0x9E37_79B9_7F4A_7C15u64 ^ (len as u64);
        let mut h1 = 0xBF58_476D_1CE4_E5B9u64;
        let mut h2 = 0x94D0_49BB_1331_11EBu64;
        let mut h3 = 0xD6E8_FEB8_6659_FD93u64;
        for c in chunks32 {
            let w0 = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
            let w1 = u64::from_ne_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
            let w2 = u64::from_ne_bytes([c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23]]);
            let w3 = u64::from_ne_bytes([c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31]]);
            h0 = (h0 ^ w0).wrapping_mul(0x9E37_79B1_85EB_CA87);
            h1 = (h1 ^ w1).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
            h2 = (h2 ^ w2).wrapping_mul(0x1656_67B1_9E37_79F9);
            h3 = (h3 ^ w3).wrapping_mul(0x85EB_CA77_C2B2_AE63);
        }
        h0 ^ (h1 << 1) ^ (h2 >> 1) ^ (h3 << 3)
    };
    let (chunks8, tail8) = tail32.as_chunks::<8>();
    for c in chunks8 {
        let w = u64::from_ne_bytes(*c);
        h = (h ^ w).wrapping_mul(0x9E37_79B1_85EB_CA87);
    }
    for &b in tail8 {
        h = (h ^ (b as u64)).wrapping_mul(0x0100_0000_01B3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h
}

fn ml_next_line(
    s: &str,
    max_w: i32,
    sc: i32,
    wrap: bool,
    tail: bool,
    off_io: &mut usize,
    done_tail: &mut bool,
) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if *off_io < len {
        let st = *off_io;
        if wrap && max_w >= FONT_W * sc {
            let mut ll = font::wrap_next(s, max_w, sc, off_io)?;
            if *off_io <= st {
                return None;
            }
            while ll > 0 && matches!(bytes[st + ll - 1], b'\n' | b'\r') {
                ll -= 1;
            }
            return Some((st, ll));
        }
        if wrap && !tail {
            *off_io = len;
            return Some((st, 0));
        }
        let nl = bytes[st..].iter().position(|&b| b == b'\n');
        let (p, next_off) = match nl {
            Some(rel) => (st + rel, st + rel + 1),
            None => (len, len),
        };
        let vis = if p > st && bytes[p - 1] == b'\r' {
            p - 1
        } else {
            p
        };
        *off_io = next_off;
        return Some((st, vis - st));
    }
    if tail && !*done_tail && (len == 0 || bytes[len - 1] == b'\n') {
        *done_tail = true;
        return Some((len, 0));
    }
    None
}

#[inline]
fn wcache_seek_line(ce: &WrapCacheEntry, target: i32) -> (i32, usize) {
    if ce.cp_count == 0 || target <= 0 {
        return (0, 0);
    }
    let mut slot = (target as usize) / ce.cp_stride.max(1);
    if slot >= ce.cp_count {
        slot = ce.cp_count - 1;
    }
    ((slot * ce.cp_stride) as i32, ce.cp_off[slot])
}

#[inline]
fn wcache_seek_byte(ce: &WrapCacheEntry, bp: usize) -> (i32, usize) {
    if ce.cp_count == 0 || bp == 0 {
        return (0, 0);
    }
    let mut lo = 0usize;
    let mut hi = ce.cp_count - 1;
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if ce.cp_off[mid] <= bp {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    ((lo * ce.cp_stride) as i32, ce.cp_off[lo])
}

#[allow(clippy::too_many_arguments)]
fn ml_byte_at_line_x(
    ce: &WrapCacheEntry,
    s: &str,
    mw: i32,
    sc: i32,
    wrap: bool,
    tail: bool,
    target_line: i32,
    rx: i32,
) -> usize {
    if s.is_empty() || target_line < 0 || (wrap && !tail && mw < FONT_W * sc) {
        return 0;
    }
    let (mut cur, mut off) = wcache_seek_line(ce, target_line);
    let mut last_ls = off;
    let mut last_vl = 0usize;
    let mut dt = false;
    while cur < 1_000_000 {
        let Some((ls, vl)) = ml_next_line(s, mw, sc, wrap, tail, &mut off, &mut dt) else {
            break;
        };
        last_ls = ls;
        last_vl = vl;
        if cur == target_line {
            let b = if vl > 0 && rx > 0 {
                let line = &s[ls..ls + vl];
                utf8_snap_boundary(line, font::byte_for_x_n(line.as_bytes(), rx, sc))
            } else {
                0
            };
            return ls + b;
        }
        cur += 1;
    }
    last_ls + last_vl
}

fn ml_pos_info(
    ce: &WrapCacheEntry,
    s: &str,
    mw: i32,
    sc: i32,
    wrap: bool,
    byte_pos: i32,
) -> (i32, i32, usize, usize) {
    let len = s.len();
    let bp = utf8_snap_boundary(s, byte_pos);
    let (mut cur, mut off) = wcache_seek_byte(ce, bp);
    let mut lls = off;
    let mut lvl = 0usize;
    let mut dt = false;
    let bytes = s.as_bytes();
    while cur < 1_000_000 {
        let Some((ls, vl)) = ml_next_line(s, mw, sc, wrap, true, &mut off, &mut dt) else {
            break;
        };
        lls = ls;
        lvl = vl;
        if (ls == len && vl == 0)
            || (bp >= ls && bp < off)
            || (off == len && bp == len && (len == 0 || bytes[len - 1] != b'\n'))
        {
            break;
        }
        cur += 1;
    }
    let rel = bp.saturating_sub(lls).min(lvl);
    let line = if off == len && !dt && cur > 0 && lls < len && bp > lls + lvl {
        cur - 1
    } else {
        cur
    };
    let x = if rel > 0 && lvl > 0 {
        font::x_for_byte_n(&bytes[lls..lls + lvl], rel as i32, sc)
    } else {
        0
    };
    (line, x, lls, lls + lvl)
}

fn ml_move_vertical(
    ce: &WrapCacheEntry,
    s: &str,
    mw: i32,
    sc: i32,
    wrap: bool,
    pos: i32,
    dl: i32,
) -> usize {
    let (cl, cx, _, _) = ml_pos_info(ce, s, mw, sc, wrap, pos);
    ml_byte_at_line_x(ce, s, mw, sc, wrap, true, cl.saturating_add(dl), cx)
}

#[derive(Clone, Copy)]
struct MlLayout {
    ce_idx: usize,
    sbl: SbLayout,
    text_rect: Rect,
    inner_w: i32,
    view_h: i32,
    max_scroll_x: i32,
    total_h: i64,
    max_scroll: i64,
    has_sb: bool,
    has_hsb: bool,
}

fn sanitize_text(src: &str, dst: &mut String, max_cap: usize, ml: bool) {
    dst.clear();
    if max_cap == 0 {
        return;
    }
    let mut trimmed = src;
    if !ml {
        trimmed = trimmed.trim_end_matches(['\n', '\r']);
    }
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        let out_ch = match ch {
            '\r' => {
                if ml && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if ml { '\n' } else { ' ' }
            }
            '\n' => {
                if ml { '\n' } else { ' ' }
            }
            '\t' => ' ',
            c if (c as u32) < 0x20 || (c as u32) == 0x7F => continue,
            c => c,
        };
        if dst.len() + out_ch.len_utf8() > max_cap {
            break;
        }
        dst.push(out_ch);
    }
}

fn text_insert_utf8(buf: &mut String, max_bytes: usize, caret: &mut i32, src: &str) -> bool {
    if src.is_empty() || buf.len() >= max_bytes {
        return false;
    }
    let c = utf8_snap_boundary(buf.as_str(), *caret);
    let avail = max_bytes - buf.len();
    let mut take = src.len().min(avail);
    while take > 0 && !src.is_char_boundary(take) {
        take -= 1;
    }
    if take == 0 {
        return false;
    }
    buf.insert_str(c, &src[..take]);
    *caret = (c + take) as i32;
    true
}

fn text_delete_range(buf: &mut String, lo: usize, hi: usize, caret: Option<&mut i32>) {
    let a = utf8_snap_boundary(buf.as_str(), lo.min(i32::MAX as usize) as i32);
    let b = utf8_snap_boundary(buf.as_str(), hi.min(i32::MAX as usize) as i32);
    if b <= a {
        return;
    }
    buf.drain(a..b);
    if let Some(c) = caret {
        *c = a as i32;
    }
}

fn push_primary(ui: &mut Ui, s: &str, lo: usize, hi: usize) {
    if hi > lo && hi <= s.len() && s.is_char_boundary(lo) && s.is_char_boundary(hi) {
        let _ = ui.primary_write(&s[lo..hi]);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_chunk_sel(
    c: &mut Canvas<'_>,
    cx: i32,
    y: i32,
    chunk: &str,
    pos: usize,
    take: usize,
    slo: usize,
    shi: usize,
    fg: u32,
    sbg: u32,
    sfg: u32,
) {
    if shi > slo && slo < pos + take && shi > pos {
        let s0 = slo.max(pos) - pos;
        let s1 = shi.min(pos + take) - pos;
        draw::text_selected(c, cx, y, chunk, s0 as i32, s1 as i32, fg, sbg, sfg);
    } else {
        draw::text(c, cx, y, chunk, fg);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_slice_with_sel(
    c: &mut Canvas<'_>,
    x: i32,
    y: i32,
    s: &str,
    slo: usize,
    shi: usize,
    pw: bool,
    fg: u32,
    sbg: u32,
    sfg: u32,
) {
    if !c.is_valid() || s.is_empty() {
        return;
    }
    let sc = c.scale.max(1);
    let cl = c.clip.x;
    let cr = c.clip.x.saturating_add(c.clip.w);
    if pw {
        let tot = s.chars().count();
        let adv = FONT_W * sc;
        let m0 = utf8_char_count_upto(s, slo.min(s.len()));
        let m1 = utf8_char_count_upto(s, shi.min(s.len()));
        let mut pos = 0usize;
        let mut cx = x;
        while pos < tot && cx < cr {
            let take = (tot - pos).min(MASK_STARS.len());
            let cw = (take as i32).saturating_mul(adv);
            if cx.saturating_add(cw) > cl {
                draw_chunk_sel(c, cx, y, &MASK_STARS[..take], pos, take, m0, m1, fg, sbg, sfg);
            }
            cx = cx.saturating_add(cw);
            pos += take;
        }
        return;
    }
    let len = s.len();
    let mut pos = 0usize;
    let mut cx = x;
    while pos < len && cx < cr {
        let mut take = (len - pos).min(511);
        while take > 0 && !s.is_char_boundary(pos + take) {
            take -= 1;
        }
        if take == 0 {
            take = utf8_next_byte(s, pos) - pos;
        }
        let chunk = &s[pos..pos + take];
        let cw = if cx < cl || pos + take < len {
            font::text_width_bytes(chunk.as_bytes(), sc)
        } else {
            0
        };
        if cx >= cl || cx.saturating_add(cw) > cl {
            draw_chunk_sel(c, cx, y, chunk, pos, take, slo, shi, fg, sbg, sfg);
        }
        cx = cx.saturating_add(cw);
        pos += take;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line_with_ime(
    c: &mut Canvas<'_>,
    x: i32,
    y: i32,
    max_rx: i32,
    src: &str,
    cp_in: i32,
    slo: usize,
    shi: usize,
    pre: &str,
    c0: i32,
    c1: i32,
    fg: u32,
    sbg: u32,
    sfg: u32,
    ccol: u32,
) {
    if !c.is_valid() {
        return;
    }
    let sc = c.scale.max(1);
    let len = src.len();
    let cp = utf8_snap_boundary(src, cp_in);
    let mut cx = x;
    if cp > 0 {
        let ps = shi > slo && slo < cp;
        draw_slice_with_sel(
            c,
            cx,
            y,
            &src[..cp],
            if ps { slo } else { 0 },
            if ps { shi.min(cp) } else { 0 },
            false,
            fg,
            sbg,
            sfg,
        );
        cx = cx.saturating_add(font::text_width_bytes(&src.as_bytes()[..cp], sc));
    }
    if !pre.is_empty() {
        if max_rx > cx {
            draw::text_styled_clipped(c, cx, y, max_rx - cx, pre, fg, TextStyle::UNDERLINE);
        }
        if c0 >= 0 || c1 >= 0 {
            let ic = (if c1 >= 0 { c1 } else { c0 }).clamp(0, pre.len() as i32);
            let ix = cx + font::x_for_byte_n(pre.as_bytes(), ic, sc);
            draw::rect(c, Rect::new(ix, y, sc * 2, FONT_H * sc), ccol);
        }
        cx = cx.saturating_add(font::text_width_bytes(pre.as_bytes(), sc));
    }
    if cp < len {
        let suffix = &src[cp..];
        let slen = suffix.len();
        let ss = shi > slo && shi > cp;
        draw_slice_with_sel(
            c,
            cx,
            y,
            suffix,
            if ss { slo.saturating_sub(cp) } else { 0 },
            if ss { (shi - cp).min(slen) } else { 0 },
            false,
            fg,
            sbg,
            sfg,
        );
    }
}

enum TextBuf<'a> {
    ReadOnly(&'a str),
    Editable(&'a mut String, usize),
}

impl<'a> TextBuf<'a> {
    #[inline]
    fn as_str(&self) -> &str {
        match self {
            TextBuf::ReadOnly(s) => s,
            TextBuf::Editable(s, _) => s.as_str(),
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.as_str().len()
    }
}

enum XyMapper {
    SingleLine { sc: i32, pw: bool },
    MultiLine {
        ce_idx: usize,
        iw: i32,
        sc: i32,
        lh: i32,
        wrap: bool,
        tail: bool,
    },
}

impl XyMapper {
    fn map(&self, rt: &TextRuntime, s: &str, rx: i32, ry: i32) -> usize {
        match *self {
            XyMapper::SingleLine { sc, pw } => text_byte_for_x(s, rx, sc, pw),
            XyMapper::MultiLine {
                ce_idx,
                iw,
                sc,
                lh,
                wrap,
                tail,
            } => {
                if ry < 0 {
                    0
                } else {
                    let line = ry / lh.max(1);
                    ml_byte_at_line_x(&rt.wcache[ce_idx], s, iw, sc, wrap, tail, line, rx)
                }
            }
        }
    }
}

struct PtrParams {
    hit_r: Rect,
    text_r: Rect,
    layer: i32,
    v_step: i32,
    h_step: i32,
    max_sy: i32,
    max_sx: i32,
    was_f: bool,
    ml: bool,
    edit: bool,
    pw: bool,
    sel_all_f: bool,
    blocked: bool,
    has_v: bool,
    has_h: bool,
    h_prop: bool,
    track_slot: bool,
    xy: XyMapper,
}

struct KeyParams {
    ce_idx: Option<usize>,
    inner_w: i32,
    view_h: i32,
    line_h: i32,
    max_sy: i32,
    ml: bool,
    edit_keys: bool,
    ro: bool,
    pw: bool,
    scroll_only: bool,
    wrap: bool,
}

impl<'ui, 'fb> UiFrame<'ui, 'fb> {
    pub(crate) fn set_ime_rect(&mut self, r: Rect) {
        self.ui.ime_want_active = true;
        self.ui.ime_rect = r;
    }

    fn slot_save(&mut self, slot: Option<usize>, nid: &str, txt: &str, sx: i32) {
        if let Some(si) = slot {
            let caret = utf8_snap_boundary(txt, self.ui.caret_pos) as i32;
            let owns = sel_owns(self.ui, nid);
            let anc = if owns {
                utf8_snap_boundary(txt, self.ui.sel_anchor) as i32
            } else {
                caret
            };
            let head = if owns {
                utf8_snap_boundary(txt, self.ui.sel_head) as i32
            } else {
                caret
            };
            let s = &mut self.ui.text_rt.slots[si];
            s.scroll_x = sx;
            s.caret_pos = caret;
            s.sel_anchor = anc;
            s.sel_head = head;
        }
    }

    fn text_sync_focus(
        &mut self,
        nid: &str,
        s: &str,
        auto_focus: bool,
        sel_all_focus: bool,
        allow_sx: bool,
    ) -> (bool, bool, Option<usize>) {
        let len = s.len();
        let was_f = self.ui.is_focused(nid);
        let mut foc = was_f;
        let mut slot = if was_f || allow_sx {
            self.ui.text_rt.slot_lookup(nid, false)
        } else {
            None
        };

        if was_f
            && !nid.is_empty()
            && !self.ui.text_focus_select_all
            && !self.ui.text_rt.focus_track_id.eq_str(nid)
        {
            if let Some(si) = slot {
                let sl = self.ui.text_rt.slots[si];
                self.ui.text_scroll_x = if allow_sx { sl.scroll_x } else { 0 };
                let a = utf8_snap_boundary(s, sl.sel_anchor);
                let h = utf8_snap_boundary(s, sl.sel_head);
                self.ui.caret_pos = utf8_snap_boundary(s, sl.caret_pos) as i32;
                sel_set(self.ui, nid, a, h);
                self.ui.text_select_all =
                    len > 0 && ((a == 0 && h == len) || (a == len && h == 0));
                self.ui.text_rt.undo_reset_coalesce(Some(si));
            } else {
                self.ui.text_scroll_x = 0;
                let c = utf8_snap_boundary(s, self.ui.caret_pos);
                self.ui.caret_pos = c as i32;
                sel_collapse(self.ui, nid, c);
                slot = self.ui.text_rt.slot_lookup(nid, true);
            }
            self.ui.text_rt.focus_track_id.set(nid);
        }

        if auto_focus && !was_f && self.ui.focus_id.is_empty() && !nid.is_empty() {
            self.ui.set_focus_id(nid);
            foc = true;
            slot = self.ui.text_rt.slot_lookup(nid, true);
            self.ui.text_scroll_x = if allow_sx {
                slot.map_or(0, |si| self.ui.text_rt.slots[si].scroll_x)
            } else {
                0
            };
            self.ui.caret_pos = len as i32;
            if sel_all_focus && len > 0 {
                sel_set(self.ui, nid, 0, len);
                self.ui.text_select_all = true;
            } else {
                sel_collapse(self.ui, nid, len);
            }
            self.ui.text_rt.focus_track_id.set(nid);
        }

        if foc && self.ui.text_focus_select_all {
            self.ui.text_focus_select_all = false;
            self.ui.caret_pos = len as i32;
            sel_set(self.ui, nid, 0, len);
            self.ui.text_select_all = len > 0;
            slot = self.ui.text_rt.slot_lookup(nid, true);
            self.ui.text_rt.focus_track_id.set(nid);
        }

        if foc && self.ui.text_select_all && !sel_owns(self.ui, nid) && len > 0 {
            sel_set(self.ui, nid, 0, len);
        }
        if foc {
            self.ui.caret_pos = utf8_snap_boundary(s, self.ui.caret_pos) as i32;
        }
        (was_f, foc, slot)
    }

    #[allow(clippy::too_many_arguments)]
    fn ml_compute_layout(
        &mut self,
        id_h: u32,
        s: &str,
        chash: u64,
        r: Rect,
        px: i32,
        py: i32,
        lh: i32,
        wrap: bool,
        tail: bool,
        allow_h: bool,
    ) -> MlLayout {
        let sc = self.scale();
        let sbs = self.sc_px(8);
        let fvh = if r.h > py * 2 { r.h - py * 2 } else { 0 };
        let fiw = if r.w > px * 2 { r.w - px * 2 } else { 0 };
        let mut ce_idx = self.ui.text_rt.wcache_get(id_h, s, chash, fiw, sc, wrap, tail);
        let mut th = (self.ui.text_rt.wcache[ce_idx].total_lines as i64) * (lh as i64);
        let mut sb = th > fvh as i64 && fvh > 0;
        let mut sbr = if sb { sbs } else { 0 };
        let max_lw0 = self.ui.text_rt.wcache[ce_idx].max_line_w;
        let hsb = allow_h && !wrap && max_lw0 > fiw - sbr && fiw > sbr;
        let hsbr = if hsb { sbs } else { 0 };
        if hsb && !sb && th > (fvh - hsbr) as i64 && fvh > hsbr {
            sb = true;
            sbr = sbs;
        }
        let iw = if fiw > sbr { fiw - sbr } else { 0 };
        let vh = if fvh > hsbr { fvh - hsbr } else { 0 };
        if wrap && sb {
            ce_idx = self.ui.text_rt.wcache_get(id_h, s, chash, iw, sc, true, tail);
            th = (self.ui.text_rt.wcache[ce_idx].total_lines as i64) * (lh as i64);
            sb = th > vh as i64 && vh > 0 && sbr > 0;
        }
        let max_lw = self.ui.text_rt.wcache[ce_idx].max_line_w;
        let mg = sc * 4;
        let sbl = sb_rects(r, sc, sb, hsb);
        let max_scroll = if sb && th > vh as i64 {
            clamp_i64(th - (vh as i64), 0, i32::MAX as i64)
        } else {
            0
        };
        let max_scroll_x = if allow_h && !wrap && iw > mg && max_lw > iw - mg {
            max_lw - (iw - mg)
        } else {
            0
        };
        MlLayout {
            ce_idx,
            sbl,
            text_rect: Rect::new(r.x + px, r.y + py, iw, vh),
            inner_w: iw,
            view_h: vh,
            max_scroll_x,
            total_h: th,
            max_scroll,
            has_sb: sb,
            has_hsb: hsb,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_pointer_interact(
        &mut self,
        nid: &str,
        buf: &mut TextBuf<'_>,
        p: &PtrParams,
        foc: &mut bool,
        slot: &mut Option<usize>,
        sy_io: Option<&mut i32>,
        sx_io: Option<&mut i32>,
        mut out_edited: Option<&mut bool>,
        mut out_sel: Option<&mut bool>,
    ) -> bool {
        let mut sx = sx_io.as_deref().copied().unwrap_or(0);
        let mut sy = sy_io.as_deref().copied().unwrap_or(0);

        if !p.blocked && self.hit_visible_layer(p.hit_r, p.layer) {
            self.ui.cursor = Cursor::Text;
            if self.ui.mouse_pressed {
                if !p.was_f {
                    self.ui.set_focus_id(nid);
                    *foc = true;
                    if sx_io.is_some() {
                        self.ui.text_scroll_x = sx;
                    }
                    if p.track_slot {
                        self.ui.text_rt.focus_track_id.set(nid);
                    }
                }
                if p.track_slot {
                    *slot = self.ui.text_rt.slot_lookup(nid, true);
                    self.ui.text_rt.undo_reset_coalesce(*slot);
                }
                let s = buf.as_str();
                let len = s.len();
                let b = utf8_snap_boundary(
                    s,
                    p.xy.map(
                        &self.ui.text_rt,
                        s,
                        self.ui.mouse_x - p.text_r.x + sx,
                        self.ui.mouse_y - p.text_r.y + sy,
                    ) as i32,
                );
                if self.ui.click_count >= 2 || (!p.was_f && p.sel_all_f && len > 0) {
                    let (lo, hi) = if self.ui.click_count >= 3 && p.ml {
                        logical_line_bounds(s, b)
                    } else if self.ui.click_count == 2 {
                        word_bounds_at(s, b)
                    } else {
                        (0, len)
                    };
                    sel_set(self.ui, nid, lo, hi);
                    self.ui.caret_pos = hi as i32;
                    self.ui.text_select_all = lo == 0 && hi == len && len > 0;
                    self.ui.text_dragging = false;
                    if !p.pw {
                        push_primary(self.ui, s, lo, hi);
                    }
                } else if (self.ui.key_mods & MOD_SHIFT) != 0 && (p.was_f || sel_owns(self.ui, nid)) {
                    let anc = if sel_owns(self.ui, nid) {
                        utf8_snap_boundary(s, self.ui.sel_anchor)
                    } else {
                        utf8_snap_boundary(s, self.ui.caret_pos)
                    };
                    sel_set(self.ui, nid, anc, b);
                    self.ui.caret_pos = b as i32;
                    self.ui.text_select_all =
                        len > 0 && ((anc == 0 && b == len) || (anc == len && b == 0));
                    self.ui.text_dragging = true;
                } else {
                    sel_collapse(self.ui, nid, b);
                    self.ui.caret_pos = b as i32;
                    self.ui.text_dragging = true;
                }
                if let Some(os) = out_sel.as_deref_mut() {
                    *os = true;
                }
                self.ui.wants_redraw = true;
            } else if p.edit && self.ui.primary.is_some() && self.ui.mouse_pressed(BTN_MIDDLE) {
                if !p.was_f {
                    self.ui.set_focus_id(nid);
                    *foc = true;
                    if sx_io.is_some() {
                        self.ui.text_scroll_x = sx;
                    }
                    if p.track_slot {
                        self.ui.text_rt.focus_track_id.set(nid);
                    }
                }
                if p.track_slot {
                    *slot = self.ui.text_rt.slot_lookup(nid, true);
                }
                if let TextBuf::Editable(ebuf, max_bytes) = buf {
                    let b = utf8_snap_boundary(
                        ebuf.as_str(),
                        p.xy.map(
                            &self.ui.text_rt,
                            ebuf.as_str(),
                            self.ui.mouse_x - p.text_r.x + sx,
                            self.ui.mouse_y - p.text_r.y + sy,
                        ) as i32,
                    );
                    let read_ok = self
                        .ui
                        .primary
                        .as_mut()
                        .is_some_and(|c| c.read(&mut self.ui.text_rt.clip_buf));
                    if read_ok && !self.ui.text_rt.clip_buf.is_empty() {
                        let rt = &mut self.ui.text_rt;
                        sanitize_text(rt.clip_buf.as_str(), &mut rt.clean_buf, CLIP_MAX_BYTES, p.ml);
                        if !rt.clean_buf.is_empty() {
                            let now_ms = self.ui.now_ms;
                            rt.undo_before_edit(
                                nid,
                                *slot,
                                ebuf.as_str(),
                                b as i32,
                                now_ms,
                                UndoKind::Other,
                                false,
                                true,
                            );
                            let sel_rng = sel_get_range(self.ui, nid, ebuf.as_str());
                            if let Some((slo, shi)) = sel_rng {
                                if b >= slo && b <= shi {
                                    text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                                    if let Some(oe) = out_edited.as_deref_mut() {
                                        *oe = true;
                                    }
                                } else {
                                    self.ui.caret_pos = b as i32;
                                }
                            } else {
                                self.ui.caret_pos = b as i32;
                            }
                            if text_insert_utf8(
                                ebuf,
                                *max_bytes,
                                &mut self.ui.caret_pos,
                                self.ui.text_rt.clean_buf.as_str(),
                            ) && let Some(oe) = out_edited
                            {
                                *oe = true;
                            }
                            self.ui.text_rt.undo_reset_coalesce(*slot);
                            let cp = self.ui.caret_pos as usize;
                            sel_collapse(self.ui, nid, cp);
                            self.ui.wants_redraw = true;
                        }
                    }
                }
            }
        }

        if self.ui.text_dragging && !self.ui.left_drag_held() {
            let mine = *foc && sel_owns(self.ui, nid);
            self.ui.text_dragging = false;
            if mine && !p.pw {
                let s = buf.as_str();
                if let Some((slo, shi)) = sel_get_range(self.ui, nid, s) {
                    push_primary(self.ui, s, slo, shi);
                }
            }
            return false;
        }

        let drag = *foc && !p.blocked && self.ui.text_dragging && sel_owns(self.ui, nid);
        if drag {
            if p.has_v
                && let Some(sy_ref) = sy_io
            {
                if self.ui.mouse_y < p.text_r.y {
                    *sy_ref = (*sy_ref - p.v_step).clamp(0, p.max_sy);
                } else if self.ui.mouse_y > p.text_r.y + p.text_r.h {
                    *sy_ref = (*sy_ref + p.v_step).clamp(0, p.max_sy);
                }
                sy = *sy_ref;
            }
            if p.has_h
                && let Some(sx_ref) = sx_io
            {
                let dx = if self.ui.mouse_x < p.text_r.x {
                    if p.h_prop {
                        -((p.text_r.x - self.ui.mouse_x) / 2).clamp(p.h_step, i32::MAX)
                    } else {
                        -p.h_step
                    }
                } else if self.ui.mouse_x > p.text_r.x + p.text_r.w {
                    if p.h_prop {
                        ((self.ui.mouse_x - (p.text_r.x + p.text_r.w)) / 2)
                            .clamp(p.h_step, i32::MAX)
                    } else {
                        p.h_step
                    }
                } else {
                    0
                };
                if dx != 0 {
                    *sx_ref = (*sx_ref + dx).clamp(0, p.max_sx);
                    sx = *sx_ref;
                    self.ui.text_scroll_x = sx;
                }
            }
            let s = buf.as_str();
            let b = utf8_snap_boundary(
                s,
                p.xy.map(
                    &self.ui.text_rt,
                    s,
                    self.ui.mouse_x - p.text_r.x + sx,
                    self.ui.mouse_y - p.text_r.y + sy,
                ) as i32,
            );
            if b as i32 != self.ui.sel_head
                && let Some(os) = out_sel
            {
                *os = true;
            }
            self.ui.sel_head = b as i32;
            self.ui.caret_pos = b as i32;
            let len = s.len();
            self.ui.text_select_all = sel_get_range(self.ui, nid, s)
                .is_some_and(|(slo, shi)| slo == 0 && shi == len && len > 0);
            self.ui.cursor = Cursor::Text;
            self.ui.wants_redraw = true;
        }
        drag
    }

    #[allow(clippy::too_many_arguments)]
    fn text_handle_key_edit(
        &mut self,
        nid: &str,
        buf: &mut TextBuf<'_>,
        k: &KeyParams,
        foc: &mut bool,
        slot: Option<usize>,
        sy_io: Option<&mut i32>,
        out_sub: Option<&mut bool>,
        mut out_edited: Option<&mut bool>,
        mut out_sel: Option<&mut bool>,
        out_moved: Option<&mut bool>,
    ) {
        if !*foc || (!self.ui.has_key && self.ui.ime_commit.is_empty()) {
            return;
        }
        let sc = self.scale();
        self.ui.caret_pos = utf8_snap_boundary(buf.as_str(), self.ui.caret_pos) as i32;
        let mut moved = false;

        if k.edit_keys && !self.ui.ime_commit.is_empty() {
            let commit = self.ui.ime_commit;
            self.ui.ime_commit.clear();
            sanitize_text(commit.as_str(), &mut self.ui.text_rt.clean_buf, 128, k.ml);
            if !self.ui.text_rt.clean_buf.is_empty()
                && !k.ro
                && let TextBuf::Editable(ebuf, max_bytes) = buf
            {
                let sel_range = sel_get_range(self.ui, nid, ebuf.as_str());
                let has_sel = sel_range.is_some();
                let (slo, shi) = sel_range.unwrap_or((0, 0));
                let now_ms = self.ui.now_ms;
                self.ui.text_rt.undo_before_edit(
                    nid,
                    slot,
                    ebuf.as_str(),
                    self.ui.caret_pos,
                    now_ms,
                    UndoKind::Other,
                    false,
                    true,
                );
                if has_sel {
                    text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                    if let Some(oe) = out_edited.as_deref_mut() {
                        *oe = true;
                    }
                }
                if text_insert_utf8(
                    ebuf,
                    *max_bytes,
                    &mut self.ui.caret_pos,
                    self.ui.text_rt.clean_buf.as_str(),
                ) && let Some(oe) = out_edited.as_deref_mut()
                {
                    *oe = true;
                }
                self.ui.text_rt.undo_reset_coalesce(slot);
                let cp2 = self.ui.caret_pos as usize;
                sel_collapse(self.ui, nid, cp2);
                moved = true;
            }
        }

        if !self.ui.has_key {
            if moved
                && let Some(om) = out_moved
            {
                *om = true;
            }
            return;
        }

        let sym = self.ui.key_sym;
        if sym == KEY_TAB || sym == KEY_ISO_LEFT_TAB {
            if moved
                && let Some(om) = out_moved
            {
                *om = true;
            }
            return;
        }
        let ctrl = (self.ui.key_mods & MOD_CTRL) != 0;
        let alt = (self.ui.key_mods & MOD_ALT) != 0;
        let shift = (self.ui.key_mods & MOD_SHIFT) != 0;
        let sel_range = sel_get_range(self.ui, nid, buf.as_str());
        let has_sel = sel_range.is_some();
        let (slo, shi) = sel_range.unwrap_or((0, 0));
        let mut consumed = true;

        if k.edit_keys && is_enter_key(sym) {
            if !k.ml {
                if let Some(os) = out_sub {
                    *os = true;
                }
            } else if !k.ro
                && let TextBuf::Editable(ebuf, max_bytes) = buf
            {
                let now_ms = self.ui.now_ms;
                self.ui.text_rt.undo_before_edit(
                    nid,
                    slot,
                    ebuf.as_str(),
                    self.ui.caret_pos,
                    now_ms,
                    UndoKind::Other,
                    false,
                    true,
                );
                if has_sel {
                    text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                    if let Some(oe) = out_edited.as_deref_mut() {
                        *oe = true;
                    }
                }
                if text_insert_utf8(ebuf, *max_bytes, &mut self.ui.caret_pos, "\n")
                    && let Some(oe) = out_edited
                {
                    *oe = true;
                }
                self.ui.text_rt.undo_reset_coalesce(slot);
                let cp = self.ui.caret_pos as usize;
                sel_collapse(self.ui, nid, cp);
                moved = true;
            }
        } else if sym == KEY_ESCAPE {
            if k.ml && k.edit_keys && has_sel {
                let cp = self.ui.caret_pos as usize;
                sel_collapse(self.ui, nid, cp);
            } else {
                self.ui.focus_id.clear();
                sel_clear_if_owner(self.ui, nid);
                if k.edit_keys {
                    self.ui.text_rt.focus_track_id.clear();
                }
                *foc = false;
                if let Some(os) = out_sel.as_deref_mut() {
                    *os = true;
                }
            }
        } else if ctrl && (sym == b'a' as u32 || sym == b'A' as u32) {
            let len = buf.len();
            sel_set(self.ui, nid, 0, len);
            self.ui.caret_pos = len as i32;
            self.ui.text_select_all = len > 0;
            if !k.pw && len > 0 {
                push_primary(self.ui, buf.as_str(), 0, len);
            }
            self.ui.text_rt.undo_reset_coalesce(slot);
            if let Some(os) = out_sel.as_deref_mut() {
                *os = true;
            }
        } else if ctrl && (sym == b'c' as u32 || sym == b'C' as u32) {
            let s = buf.as_str();
            if !k.pw && self.ui.clipboard.is_some() && !s.is_empty() {
                if has_sel {
                    let _ = self.ui.clipboard_write(&s[slo..shi]);
                    push_primary(self.ui, s, slo, shi);
                } else {
                    let _ = self.ui.clipboard_write(s);
                }
                if let Some(os) = out_sel.as_deref_mut() {
                    *os = true;
                }
            }
        } else if k.edit_keys
            && ctrl
            && matches!(
                sym,
                x if x == b'z' as u32 || x == b'Z' as u32 || x == b'y' as u32 || x == b'Y' as u32
            )
        {
            if !k.ro
                && let TextBuf::Editable(ebuf, max_bytes) = buf
            {
                let redo = sym == b'y' as u32 || sym == b'Y' as u32 || shift;
                if self.ui.text_rt.undo_apply(
                    nid,
                    slot,
                    ebuf,
                    *max_bytes,
                    &mut self.ui.caret_pos,
                    redo,
                ) {
                    let cp = self.ui.caret_pos as usize;
                    sel_collapse(self.ui, nid, cp);
                    if let Some(oe) = out_edited {
                        *oe = true;
                    }
                    moved = true;
                }
            }
        } else if k.edit_keys && ctrl && (sym == b'x' as u32 || sym == b'X' as u32) {
            if !k.ro
                && !k.pw
                && has_sel
                && let TextBuf::Editable(ebuf, _) = buf
            {
                let now_ms = self.ui.now_ms;
                self.ui.text_rt.undo_before_edit(
                    nid,
                    slot,
                    ebuf.as_str(),
                    self.ui.caret_pos,
                    now_ms,
                    UndoKind::Other,
                    false,
                    true,
                );
                let _ = self.ui.clipboard_write(&ebuf[slo..shi]);
                text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                let cp = self.ui.caret_pos as usize;
                sel_collapse(self.ui, nid, cp);
                self.ui.text_rt.undo_reset_coalesce(slot);
                if let Some(oe) = out_edited {
                    *oe = true;
                }
                moved = true;
            }
        } else if k.edit_keys && ctrl && (sym == b'v' as u32 || sym == b'V' as u32) {
            if !k.ro
                && self.ui.clipboard.is_some()
                && let TextBuf::Editable(ebuf, max_bytes) = buf
            {
                let read_ok = self
                    .ui
                    .clipboard
                    .as_mut()
                    .is_some_and(|c| c.read(&mut self.ui.text_rt.clip_buf));
                if read_ok && !self.ui.text_rt.clip_buf.is_empty() {
                    let rt = &mut self.ui.text_rt;
                    sanitize_text(rt.clip_buf.as_str(), &mut rt.clean_buf, CLIP_MAX_BYTES, k.ml);
                    if has_sel || !rt.clean_buf.is_empty() {
                        let now_ms = self.ui.now_ms;
                        rt.undo_before_edit(
                            nid,
                            slot,
                            ebuf.as_str(),
                            self.ui.caret_pos,
                            now_ms,
                            UndoKind::Other,
                            false,
                            true,
                        );
                    }
                    if has_sel {
                        text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                        if let Some(oe) = out_edited.as_deref_mut() {
                            *oe = true;
                        }
                    }
                    if text_insert_utf8(
                        ebuf,
                        *max_bytes,
                        &mut self.ui.caret_pos,
                        self.ui.text_rt.clean_buf.as_str(),
                    ) && let Some(oe) = out_edited
                    {
                        *oe = true;
                    }
                    self.ui.text_rt.undo_reset_coalesce(slot);
                    let cp = self.ui.caret_pos as usize;
                    sel_collapse(self.ui, nid, cp);
                    moved = true;
                }
            }
        } else if k.edit_keys
            && ctrl
            && matches!(
                sym,
                x if x == b'u' as u32 || x == b'U' as u32 || x == b'w' as u32 || x == b'W' as u32
            )
        {
            if !k.ro
                && let TextBuf::Editable(ebuf, _) = buf
            {
                let cp = self.ui.caret_pos as usize;
                let range = if has_sel {
                    Some((slo, shi))
                } else if cp > 0 {
                    let dlo = if sym == b'w' as u32 || sym == b'W' as u32 {
                        utf8_prev_word(ebuf.as_str(), cp)
                    } else if k.ml {
                        logical_line_bounds(ebuf.as_str(), cp).0
                    } else {
                        0
                    };
                    if cp > dlo { Some((dlo, cp)) } else { None }
                } else {
                    None
                };
                if let Some((dlo, dhi)) = range {
                    let now_ms = self.ui.now_ms;
                    self.ui.text_rt.undo_before_edit(
                        nid,
                        slot,
                        ebuf.as_str(),
                        self.ui.caret_pos,
                        now_ms,
                        UndoKind::Other,
                        false,
                        true,
                    );
                    text_delete_range(ebuf, dlo, dhi, Some(&mut self.ui.caret_pos));
                    if let Some(oe) = out_edited {
                        *oe = true;
                    }
                }
                self.ui.text_rt.undo_reset_coalesce(slot);
                let cp2 = self.ui.caret_pos as usize;
                sel_collapse(self.ui, nid, cp2);
                moved = true;
            }
        } else if k.scroll_only
            && k.max_sy > 0
            && matches!(
                sym,
                KEY_UP | KEY_DOWN | KEY_PAGE_UP | KEY_PAGE_DOWN | KEY_HOME | KEY_END
            )
        {
            if let Some(sy_ref) = sy_io {
                let pg = if k.view_h > k.line_h {
                    (k.view_h - k.line_h) as i64
                } else {
                    k.line_h as i64
                };
                let mut sp = *sy_ref as i64;
                if sym == KEY_UP {
                    sp -= k.line_h as i64;
                } else if sym == KEY_DOWN {
                    sp += k.line_h as i64;
                } else if sym == KEY_PAGE_UP {
                    sp -= pg;
                } else if sym == KEY_PAGE_DOWN {
                    sp += pg;
                } else if sym == KEY_HOME {
                    sp = 0;
                } else {
                    sp = k.max_sy as i64;
                }
                *sy_ref = i64_to_int_pos(clamp_i64(sp, 0, k.max_sy as i64));
            }
        } else if !k.scroll_only
            && ((k.edit_keys
                && (matches!(sym, KEY_LEFT | KEY_RIGHT | KEY_HOME | KEY_END)
                    || (k.ml
                        && matches!(sym, KEY_UP | KEY_DOWN | KEY_PAGE_UP | KEY_PAGE_DOWN))))
                || (!k.edit_keys
                    && shift
                    && matches!(sym, KEY_LEFT | KEY_RIGHT | KEY_HOME | KEY_END)))
        {
            let s = buf.as_str();
            let len = s.len();
            let oc = self.ui.caret_pos as usize;
            let pg = if k.line_h > 0 && k.view_h > k.line_h {
                k.view_h / k.line_h
            } else {
                1
            };
            let mut np = oc;
            if sym == KEY_LEFT {
                np = if !shift && !ctrl && has_sel {
                    slo
                } else if ctrl {
                    utf8_prev_word(s, oc)
                } else {
                    utf8_prev_byte(s, oc)
                };
            } else if sym == KEY_RIGHT {
                np = if !shift && !ctrl && has_sel {
                    shi
                } else if ctrl {
                    utf8_next_word(s, oc)
                } else {
                    utf8_next_byte(s, oc)
                };
            } else if sym == KEY_UP {
                if let Some(ci) = k.ce_idx {
                    np = ml_move_vertical(
                        &self.ui.text_rt.wcache[ci],
                        s,
                        k.inner_w,
                        sc,
                        k.wrap,
                        oc as i32,
                        -1,
                    );
                }
            } else if sym == KEY_DOWN {
                if let Some(ci) = k.ce_idx {
                    np = ml_move_vertical(
                        &self.ui.text_rt.wcache[ci],
                        s,
                        k.inner_w,
                        sc,
                        k.wrap,
                        oc as i32,
                        1,
                    );
                }
            } else if sym == KEY_PAGE_UP {
                if let Some(ci) = k.ce_idx {
                    np = ml_move_vertical(
                        &self.ui.text_rt.wcache[ci],
                        s,
                        k.inner_w,
                        sc,
                        k.wrap,
                        oc as i32,
                        -pg,
                    );
                }
            } else if sym == KEY_PAGE_DOWN {
                if let Some(ci) = k.ce_idx {
                    np = ml_move_vertical(
                        &self.ui.text_rt.wcache[ci],
                        s,
                        k.inner_w,
                        sc,
                        k.wrap,
                        oc as i32,
                        pg,
                    );
                }
            } else if sym == KEY_HOME {
                if !k.ml || ctrl {
                    np = 0;
                } else if let Some(ci) = k.ce_idx {
                    np = ml_pos_info(&self.ui.text_rt.wcache[ci], s, k.inner_w, sc, k.wrap, oc as i32).2;
                }
            } else if !k.ml || ctrl {
                np = len;
            } else if let Some(ci) = k.ce_idx {
                np = ml_pos_info(&self.ui.text_rt.wcache[ci], s, k.inner_w, sc, k.wrap, oc as i32).3;
            }

            np = utf8_snap_boundary(s, np as i32);
            if shift {
                let anc = if sel_owns(self.ui, nid) {
                    utf8_snap_boundary(s, self.ui.sel_anchor)
                } else {
                    oc
                };
                sel_set(self.ui, nid, anc, np);
                if let Some((nlo, nhi)) = sel_get_range(self.ui, nid, s) {
                    if !k.pw {
                        push_primary(self.ui, s, nlo, nhi);
                    }
                    self.ui.text_select_all = nlo == 0 && nhi == len && len > 0;
                } else {
                    self.ui.text_select_all = false;
                }
            } else {
                sel_collapse(self.ui, nid, np);
            }
            self.ui.caret_pos = np as i32;
            self.ui.text_rt.undo_reset_coalesce(slot);
            if let Some(os) = out_sel {
                *os = true;
            }
            moved = true;
        } else if k.edit_keys && (sym == KEY_BACKSPACE || sym == KEY_DELETE) {
            if !k.ro
                && let TextBuf::Editable(ebuf, _) = buf
            {
                let bs = sym == KEY_BACKSPACE;
                let cp = self.ui.caret_pos as usize;
                let now_ms = self.ui.now_ms;
                if has_sel {
                    self.ui.text_rt.undo_before_edit(
                        nid,
                        slot,
                        ebuf.as_str(),
                        self.ui.caret_pos,
                        now_ms,
                        UndoKind::Other,
                        false,
                        true,
                    );
                    text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                    self.ui.text_rt.undo_reset_coalesce(slot);
                    if let Some(oe) = out_edited {
                        *oe = true;
                    }
                } else if (bs && cp > 0) || (!bs && cp < ebuf.len()) {
                    let uk = if bs { UndoKind::Bs } else { UndoKind::Del };
                    self.ui.text_rt.undo_before_edit(
                        nid,
                        slot,
                        ebuf.as_str(),
                        self.ui.caret_pos,
                        now_ms,
                        uk,
                        false,
                        false,
                    );
                    if bs {
                        let prev = utf8_prev_byte(ebuf.as_str(), cp);
                        text_delete_range(ebuf, prev, cp, Some(&mut self.ui.caret_pos));
                    } else {
                        let next = utf8_next_byte(ebuf.as_str(), cp);
                        text_delete_range(ebuf, cp, next, Some(&mut self.ui.caret_pos));
                    }
                    self.ui.text_rt.undo_after_edit(
                        slot,
                        now_ms,
                        uk,
                        self.ui.caret_pos,
                        ebuf.len() as i32,
                        false,
                    );
                    if let Some(oe) = out_edited {
                        *oe = true;
                    }
                }
                let cp2 = self.ui.caret_pos as usize;
                sel_collapse(self.ui, nid, cp2);
                moved = true;
            }
        } else if k.edit_keys && !self.ui.key_utf8.is_empty() && !ctrl && !alt {
            let key_utf8 = self.ui.key_utf8;
            sanitize_text(key_utf8.as_str(), &mut self.ui.text_rt.clean_buf, 64, k.ml);
            if !self.ui.text_rt.clean_buf.is_empty() {
                if !k.ro
                    && let TextBuf::Editable(ebuf, max_bytes) = buf
                {
                    let clean_len = self.ui.text_rt.clean_buf.len();
                    let sp = clean_len == 1
                        && self.ui.text_rt.clean_buf.as_bytes()[0].is_ascii_whitespace();
                    let one = self.ui.text_rt.clean_buf.chars().count() == 1;
                    let uk = if !has_sel && one {
                        UndoKind::Ins
                    } else {
                        UndoKind::Other
                    };
                    let now_ms = self.ui.now_ms;
                    self.ui.text_rt.undo_before_edit(
                        nid,
                        slot,
                        ebuf.as_str(),
                        self.ui.caret_pos,
                        now_ms,
                        uk,
                        sp,
                        has_sel || !one,
                    );
                    if has_sel {
                        text_delete_range(ebuf, slo, shi, Some(&mut self.ui.caret_pos));
                        if let Some(oe) = out_edited.as_deref_mut() {
                            *oe = true;
                        }
                    }
                    if text_insert_utf8(
                        ebuf,
                        *max_bytes,
                        &mut self.ui.caret_pos,
                        self.ui.text_rt.clean_buf.as_str(),
                    ) && let Some(oe) = out_edited
                    {
                        *oe = true;
                    }
                    if uk == UndoKind::Ins {
                        self.ui.text_rt.undo_after_edit(
                            slot,
                            now_ms,
                            uk,
                            self.ui.caret_pos,
                            ebuf.len() as i32,
                            sp,
                        );
                    } else {
                        self.ui.text_rt.undo_reset_coalesce(slot);
                    }
                    let cp2 = self.ui.caret_pos as usize;
                    sel_collapse(self.ui, nid, cp2);
                    moved = true;
                }
            } else {
                consumed = false;
            }
        } else {
            consumed = false;
        }

        if moved
            && let Some(om) = out_moved
        {
            *om = true;
        }
        if consumed {
            self.ui.has_key = false;
            self.ui.key_consumed = true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text_sb_drive(
        &mut self,
        nid: &str,
        suf: &str,
        trk: Rect,
        horiz: bool,
        active: bool,
        total: i64,
        view: i64,
        scroll_io: &mut i64,
        layer: i32,
    ) -> (IdStr, bool, bool, bool) {
        if !active && self.ui.scroll_drag_id.is_empty() {
            return (IdStr::new(), false, false, false);
        }
        let out_id = make_suffixed_id(nid, suf);
        let chg = self.scrollbar_interact(
            out_id.as_str(),
            trk,
            horiz,
            if active { total } else { 0 },
            view,
            scroll_io,
            layer,
        );
        let drag = !self.ui.scroll_drag_id.is_empty() && self.ui.scroll_drag_id == out_id;
        let hov = active && self.hit_visible_layer(trk, layer);
        (out_id, chg, hov, drag)
    }

    #[allow(clippy::too_many_arguments)]
    fn ml_draw_widget(
        &mut self,
        nid: &str,
        s: &str,
        ph: Option<&str>,
        r: Rect,
        m: &MlLayout,
        lh: i32,
        sy: i32,
        sx: i32,
        cl: i32,
        cx: i32,
        foc: bool,
        ro: bool,
        wrap: bool,
        tail: bool,
        ime: bool,
        caret: bool,
        bg: u32,
        bdr_u: u32,
        sb_id: &str,
        hsb_id: &str,
        htot: i64,
        layer: i32,
    ) {
        if !self.with_canvas(|c| c.is_valid()) {
            return;
        }
        let sc = self.scale();
        let input_focus = self.ui.theme.input_focus;
        let text_dim = self.ui.theme.text_dim;
        let text_pri = self.ui.theme.text_pri;
        let text_sec = self.ui.theme.text_sec;
        let pill_act_bg = self.ui.theme.pill_act_bg;
        let pill_act_fg = self.ui.theme.pill_act_fg;
        let accent = self.ui.theme.accent;
        let scroll_trk = self.ui.theme.scroll_trk;

        self.with_canvas(|c| {
            draw::rect(c, r, bg);
            draw::rect_outline(c, r, if foc { input_focus } else { bdr_u }, sc);
            if foc {
                draw::focus_ring(c, r, input_focus);
            }
        });

        let pclip = self.clip(m.text_rect);
        let sel_rng = if !caret || foc {
            sel_get_range(self.ui, nid, s)
        } else {
            None
        };
        let (has_sel, slo, shi) = match sel_rng {
            Some((a, b)) => (true, a, b),
            None => (false, 0, 0),
        };
        let caret_pos = self.ui.caret_pos;
        let ime_pre = if ime { Some(self.ui.ime_preedit) } else { None };
        let ime_c0 = self.ui.ime_preedit_c0;
        let ime_c1 = self.ui.ime_preedit_c1;
        let start_line = if sy > 0 && lh > 0 { sy / lh } else { 0 };
        let (mut cur, mut off) = wcache_seek_line(&self.ui.text_rt.wcache[m.ce_idx], start_line);

        self.with_canvas(|c| {
            if s.is_empty() && !ime && !foc {
                if let Some(pstr) = ph
                    && !pstr.is_empty()
                {
                    draw::text_clipped(c, m.text_rect.x, m.text_rect.y, m.inner_w, pstr, text_dim);
                }
            } else if tail || (!s.is_empty() && m.inner_w >= FONT_W * sc) {
                let mut dt = false;
                while cur < 1_000_000 {
                    let Some((ls, vl)) = ml_next_line(s, m.inner_w, sc, wrap, tail, &mut off, &mut dt)
                    else {
                        break;
                    };
                    let y = m.text_rect.y + cur * lh - sy;
                    if y >= m.text_rect.y + m.text_rect.h {
                        break;
                    }
                    if y + lh > m.text_rect.y {
                        let l_s = ls;
                        let l_e = ls + vl;
                        let (l0, l1) = if has_sel && slo < l_e && shi > l_s {
                            (slo.max(l_s) - l_s, shi.min(l_e) - l_s)
                        } else {
                            (0, 0)
                        };
                        if ime && cur == cl {
                            let pre_str = ime_pre.as_ref().map_or("", |p| p.as_str());
                            draw_line_with_ime(
                                c,
                                m.text_rect.x - sx,
                                y,
                                m.text_rect.x + m.text_rect.w,
                                &s[ls..ls + vl],
                                (caret_pos - (l_s as i32)).clamp(0, vl as i32),
                                l0,
                                l1,
                                pre_str,
                                ime_c0,
                                ime_c1,
                                text_pri,
                                pill_act_bg,
                                pill_act_fg,
                                accent,
                            );
                        } else if vl > 0 {
                            draw_slice_with_sel(
                                c,
                                m.text_rect.x - sx,
                                y,
                                &s[ls..ls + vl],
                                l0,
                                l1,
                                false,
                                text_pri,
                                pill_act_bg,
                                pill_act_fg,
                            );
                        }
                        if caret && foc && !ime && cur == cl {
                            draw::rect(
                                c,
                                Rect::new(
                                    m.text_rect.x + cx - sx,
                                    y,
                                    if ro { sc } else { sc * 2 },
                                    FONT_H * sc,
                                ),
                                if ro { text_sec } else { accent },
                            );
                        }
                    }
                    cur += 1;
                }
            }
        });

        self.unclip(pclip);
        if m.has_sb {
            self.scrollbar_draw(sb_id, m.sbl.vtrack, false, m.total_h, m.view_h as i64, sy as i64, layer);
        }
        if m.has_hsb {
            self.scrollbar_draw(hsb_id, m.sbl.htrack, true, htot, m.inner_w as i64, sx as i64, layer);
        }
        if m.has_sb && m.has_hsb {
            let corner = Rect::new(
                r.x + r.w - m.sbl.sb_thick,
                r.y + r.h - m.sbl.sb_thick,
                m.sbl.sb_thick,
                m.sbl.sb_thick,
            );
            self.with_canvas(|c| draw::rect(c, corner, scroll_trk));
        }
    }

    pub fn label_selectable(&mut self, id: &str, text: &str, color: u32) -> bool {
        let sc = self.scale();
        let layer = self.layer();
        let in_horiz = self.ui.cur_layout().is_some_and(|l| l.dir != LayoutDir::VBox);
        let w = if in_horiz {
            font::text_width_bytes(text.as_bytes(), sc).max(sc * 4)
        } else {
            0
        };
        let r = self.alloc_rect_px(w, FONT_H * sc);
        let idx = self.add_node(id, text, WidgetKind::Label, r, true);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);
        let hov = self.hit_visible_layer(r, layer);
        let was_f = self.ui.is_focused(nid.as_str());
        let mut foc = was_f;
        let mut chg = false;
        let mut slot = None;

        let mut tbuf = TextBuf::ReadOnly(text);
        let pparams = PtrParams {
            hit_r: r,
            text_r: r,
            layer,
            v_step: 0,
            h_step: 0,
            max_sy: 0,
            max_sx: 0,
            was_f,
            ml: false,
            edit: false,
            pw: false,
            sel_all_f: false,
            blocked: false,
            has_v: false,
            has_h: false,
            h_prop: false,
            track_slot: false,
            xy: XyMapper::SingleLine { sc, pw: false },
        };
        let _ = self.text_pointer_interact(
            nid.as_str(),
            &mut tbuf,
            &pparams,
            &mut foc,
            &mut slot,
            None,
            None,
            None,
            Some(&mut chg),
        );
        let kparams = KeyParams {
            ce_idx: None,
            inner_w: 0,
            view_h: 0,
            line_h: 0,
            max_sy: 0,
            ml: false,
            edit_keys: false,
            ro: true,
            pw: false,
            scroll_only: false,
            wrap: false,
        };
        self.text_handle_key_edit(
            nid.as_str(),
            &mut tbuf,
            &kparams,
            &mut foc,
            None,
            None,
            None,
            None,
            Some(&mut chg),
            None,
        );

        let fg = if color != 0 { color } else { self.ui.theme.text_pri };
        let pill_act_bg = self.ui.theme.pill_act_bg;
        let pill_act_fg = self.ui.theme.pill_act_fg;
        let sel_rng = sel_get_range(self.ui, nid.as_str(), text);
        let pclip = self.clip(r);
        self.with_canvas(|c| {
            if let Some((slo, shi)) = sel_rng {
                draw_slice_with_sel(c, r.x, r.y, text, slo, shi, false, fg, pill_act_bg, pill_act_fg);
            } else {
                draw::text_clipped(c, r.x, r.y, r.w, text, fg);
            }
        });
        self.unclip(pclip);

        if let Some(i) = idx {
            self.ui.nodes[i].hovered = hov;
            self.ui.nodes[i].focused = foc;
        }
        chg
    }

    pub fn text_view(&mut self, id: &str, text: &str, h: i32, scroll_px: &mut i32) -> bool {
        let sc = self.scale();
        let layer = self.layer();
        let lh = FONT_H * sc + self.sc_px(2);
        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let r = self.alloc_rect_px(0, h_px);
        let idx = self.add_node(id, "", WidgetKind::TextView, r, true);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);
        let nid_str = if idx.is_some() && !id.is_empty() && id.len() <= UI_ID_MAX {
            id
        } else {
            nid.as_str()
        };

        let px = self.sc_px(8);
        let py = self.sc_px(6);
        let m = self.ml_compute_layout(
            fnv1a(nid_str.as_bytes()),
            text,
            hash_bytes64(text.as_bytes()),
            r,
            px,
            py,
            lh,
            true,
            false,
            false,
        );

        let mut sp64 = clamp_i64(*scroll_px as i64, 0, m.max_scroll);
        let (sb_id, _, sb_h, sb_d) = self.text_sb_drive(
            nid_str,
            "#sb",
            m.sbl.vtrack,
            false,
            m.has_sb,
            m.total_h,
            m.view_h as i64,
            &mut sp64,
            layer,
        );
        if m.has_sb && !sb_d {
            let _ = self.apply_wheel(r, false, (lh as f64) * 2.0, m.max_scroll, &mut sp64, layer);
        }
        *scroll_px = i64_to_int_pos(clamp_i64(sp64, 0, m.max_scroll));

        let hov = self.hit_visible_layer(r, layer);
        let was_f = self.ui.is_focused(nid_str);
        let mut foc = was_f;
        let mut chg = false;
        let mut slot = None;

        if self.ui.mouse_in || self.ui.text_dragging || (foc && self.ui.has_key) {
            let mut tbuf = TextBuf::ReadOnly(text);
            if self.ui.mouse_in || self.ui.text_dragging {
                let pparams = PtrParams {
                    hit_r: m.sbl.view,
                    text_r: m.text_rect,
                    layer,
                    v_step: lh,
                    h_step: 0,
                    max_sy: m.max_scroll as i32,
                    max_sx: 0,
                    was_f,
                    ml: true,
                    edit: false,
                    pw: false,
                    sel_all_f: false,
                    blocked: sb_h || sb_d,
                    has_v: m.has_sb,
                    has_h: false,
                    h_prop: false,
                    track_slot: false,
                    xy: XyMapper::MultiLine {
                        ce_idx: m.ce_idx,
                        iw: m.inner_w,
                        sc,
                        lh,
                        wrap: true,
                        tail: false,
                    },
                };
                let _ = self.text_pointer_interact(
                    nid_str,
                    &mut tbuf,
                    &pparams,
                    &mut foc,
                    &mut slot,
                    Some(scroll_px),
                    None,
                    None,
                    Some(&mut chg),
                );
            }
            if foc && self.ui.has_key {
                let kparams = KeyParams {
                    ce_idx: Some(m.ce_idx),
                    inner_w: m.inner_w,
                    view_h: m.view_h,
                    line_h: lh,
                    max_sy: m.max_scroll as i32,
                    ml: true,
                    edit_keys: false,
                    ro: true,
                    pw: false,
                    scroll_only: true,
                    wrap: true,
                };
                self.text_handle_key_edit(
                    nid_str,
                    &mut tbuf,
                    &kparams,
                    &mut foc,
                    None,
                    Some(scroll_px),
                    None,
                    None,
                    Some(&mut chg),
                    None,
                );
            }
        }

        if self.with_canvas(|c| c.is_valid()) {
            let panel_bg = self.ui.theme.panel_bg;
            let hairline = self.ui.theme.hairline;
            self.ml_draw_widget(
                nid_str,
                text,
                None,
                r,
                &m,
                lh,
                *scroll_px,
                0,
                0,
                0,
                foc,
                true,
                true,
                false,
                false,
                false,
                panel_bg,
                hairline,
                sb_id.as_str(),
                "",
                0,
                layer,
            );
        }
        if let Some(i) = idx {
            self.ui.nodes[i].hovered = hov;
            self.ui.nodes[i].focused = foc;
        }
        chg
    }

    pub fn text_area(
        &mut self,
        id: &str,
        buf: &mut String,
        max_bytes: usize,
        h: i32,
        scroll_px: &mut i32,
        opts: &TextAreaOpts<'_>,
    ) -> bool {
        if max_bytes == 0 {
            return false;
        }
        if buf.len() > max_bytes {
            let cut = utf8_snap_boundary(buf.as_str(), max_bytes.min(i32::MAX as usize) as i32);
            buf.truncate(cut);
        }
        let ph = opts.placeholder;
        let ro = opts.read_only;
        let af = opts.auto_focus;
        let wrap = opts.word_wrap;
        let sc = self.scale();
        let layer = self.layer();
        let px = self.sc_px(8);
        let py = self.sc_px(6);
        let lh = FONT_H * sc + self.sc_px(2);

        let h_px = if h > 0 { self.sc_px(h) } else { 0 };
        let r = self.alloc_rect_px(0, h_px);
        let idx = self.add_node(id, ph.unwrap_or(""), WidgetKind::TextArea, r, true);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);
        let nid_str = if idx.is_some() && !id.is_empty() && id.len() <= UI_ID_MAX {
            id
        } else {
            nid.as_str()
        };

        let hov = self.hit_visible_layer(r, layer);
        let (was_f, mut foc, mut slot) =
            self.text_sync_focus(nid_str, buf.as_str(), af, false, !wrap);

        let id_h = fnv1a(nid_str.as_bytes());
        let mut m = self.ml_compute_layout(
            id_h,
            buf.as_str(),
            hash_bytes64(buf.as_bytes()),
            r,
            px,
            py,
            lh,
            wrap,
            true,
            true,
        );
        let mut sp64 = clamp_i64(*scroll_px as i64, 0, m.max_scroll);
        let mut sx = if wrap {
            0
        } else {
            let raw_sx = if foc {
                self.ui.text_scroll_x
            } else {
                slot.map_or(0, |si| self.ui.text_rt.slots[si].scroll_x)
            };
            raw_sx.clamp(0, m.max_scroll_x)
        };
        let mut sx64 = sx as i64;
        let mut htot = (m.max_scroll_x as i64) + (m.inner_w as i64);

        let (mut sb_id, _, sb_h, sb_d) = self.text_sb_drive(
            nid_str,
            "#sb",
            m.sbl.vtrack,
            false,
            m.has_sb,
            m.total_h,
            m.view_h as i64,
            &mut sp64,
            layer,
        );
        let (mut hsb_id, mut sx_chg, hsb_h, hsb_d) = self.text_sb_drive(
            nid_str,
            "#hsb",
            m.sbl.htrack,
            true,
            m.has_hsb,
            htot,
            m.inner_w as i64,
            &mut sx64,
            layer,
        );
        if !sb_d && !hsb_d {
            if m.has_sb {
                let _ = self.apply_wheel(r, false, (lh as f64) * 2.0, m.max_scroll, &mut sp64, layer);
            }
            if m.has_hsb {
                let hstep = (self.sc_px(24) as f64) * 1.5;
                if self.apply_wheel(r, true, hstep, m.max_scroll_x as i64, &mut sx64, layer) {
                    sx_chg = true;
                }
            }
        }
        *scroll_px = i64_to_int_pos(clamp_i64(sp64, 0, m.max_scroll));
        sx = if wrap {
            0
        } else {
            i64_to_int_pos(clamp_i64(sx64, 0, m.max_scroll_x as i64))
        };
        if sx_chg {
            if foc {
                self.ui.text_scroll_x = sx;
            }
            if slot.is_none() {
                slot = self.ui.text_rt.slot_lookup(nid_str, true);
            }
            if let Some(si) = slot {
                self.ui.text_rt.slots[si].scroll_x = sx;
            }
        }

        let mut edited = false;
        let mut moved = false;
        if self.ui.mouse_in || self.ui.text_dragging || foc {
            let mut tbuf = TextBuf::Editable(buf, max_bytes);
            if self.ui.mouse_in || self.ui.text_dragging {
                let pparams = PtrParams {
                    hit_r: m.sbl.view,
                    text_r: m.text_rect,
                    layer,
                    v_step: lh,
                    h_step: sc * 8,
                    max_sy: m.max_scroll as i32,
                    max_sx: m.max_scroll_x,
                    was_f,
                    ml: true,
                    edit: !ro,
                    pw: false,
                    sel_all_f: false,
                    blocked: sb_h || sb_d || hsb_h || hsb_d,
                    has_v: m.has_sb,
                    has_h: !wrap,
                    h_prop: false,
                    track_slot: true,
                    xy: XyMapper::MultiLine {
                        ce_idx: m.ce_idx,
                        iw: m.inner_w,
                        sc,
                        lh,
                        wrap,
                        tail: true,
                    },
                };
                let _ = self.text_pointer_interact(
                    nid_str,
                    &mut tbuf,
                    &pparams,
                    &mut foc,
                    &mut slot,
                    Some(scroll_px),
                    Some(&mut sx),
                    Some(&mut edited),
                    None,
                );
            }
            if foc && (self.ui.has_key || !self.ui.ime_commit.is_empty()) {
                if slot.is_none() {
                    slot = self.ui.text_rt.slot_lookup(nid_str, true);
                }
                let kparams = KeyParams {
                    ce_idx: Some(m.ce_idx),
                    inner_w: m.inner_w,
                    view_h: m.view_h,
                    line_h: lh,
                    max_sy: m.max_scroll as i32,
                    ml: true,
                    edit_keys: true,
                    ro,
                    pw: false,
                    scroll_only: false,
                    wrap,
                };
                self.text_handle_key_edit(
                    nid_str,
                    &mut tbuf,
                    &kparams,
                    &mut foc,
                    slot,
                    None,
                    None,
                    Some(&mut edited),
                    None,
                    Some(&mut moved),
                );
            }
        }

        if edited {
            m = self.ml_compute_layout(
                id_h,
                buf.as_str(),
                hash_bytes64(buf.as_bytes()),
                r,
                px,
                py,
                lh,
                wrap,
                true,
                true,
            );
            htot = (m.max_scroll_x as i64) + (m.inner_w as i64);
            if m.has_sb && sb_id.is_empty() {
                sb_id = make_suffixed_id(nid_str, "#sb");
            }
            if m.has_hsb && hsb_id.is_empty() {
                hsb_id = make_suffixed_id(nid_str, "#hsb");
            }
        }

        let ime = foc && !ro && !self.ui.ime_preedit.is_empty();
        let ime_w = if ime {
            font::text_width(self.ui.ime_preedit.as_str(), sc)
        } else {
            0
        };
        let mut cl = 0i32;
        let mut cx = 0i32;
        let mg = sc * 4;
        if foc {
            self.ui.caret_pos = utf8_snap_boundary(buf.as_str(), self.ui.caret_pos) as i32;
            let (l, x, _, _) = ml_pos_info(
                &self.ui.text_rt.wcache[m.ce_idx],
                buf.as_str(),
                m.inner_w,
                sc,
                wrap,
                self.ui.caret_pos,
            );
            cl = l;
            cx = x;
            if moved || edited {
                let top = (cl as i64) * (lh as i64);
                let bot = top + (lh as i64);
                let mut sy64 = *scroll_px as i64;
                if top < sy64 {
                    sy64 = top;
                } else if bot > sy64 + (m.view_h as i64) {
                    sy64 = bot - (m.view_h as i64);
                }
                *scroll_px = i64_to_int_pos(clamp_i64(sy64, 0, m.max_scroll));
                if !wrap && m.inner_w > mg {
                    if cx + ime_w - sx > m.inner_w - mg {
                        sx = cx + ime_w - (m.inner_w - mg);
                    } else if cx < sx {
                        sx = cx;
                    }
                }
            }
            *scroll_px = (*scroll_px).clamp(0, m.max_scroll as i32);
            sx = if wrap { 0 } else { sx.clamp(0, m.max_scroll_x) };
            self.ui.text_scroll_x = sx;
            if slot.is_none() {
                slot = self.ui.text_rt.slot_lookup(nid_str, true);
            }
            self.slot_save(slot, nid_str, buf.as_str(), sx);
            if !ro {
                self.set_ime_rect(Rect::new(
                    m.text_rect.x + cx - sx,
                    m.text_rect.y + cl * lh - *scroll_px,
                    sc * 2,
                    FONT_H * sc,
                ));
            }
        }

        if self.with_canvas(|c| c.is_valid()) {
            let input_bg = self.ui.theme.input_bg;
            let input_bdr = self.ui.theme.input_bdr;
            self.ml_draw_widget(
                nid_str,
                buf.as_str(),
                ph,
                r,
                &m,
                lh,
                *scroll_px,
                sx,
                cl,
                cx,
                foc,
                ro,
                wrap,
                true,
                ime,
                true,
                input_bg,
                input_bdr,
                sb_id.as_str(),
                hsb_id.as_str(),
                htot,
                layer,
            );
        }
        if let Some(i) = idx {
            self.ui.nodes[i].hovered = hov;
            self.ui.nodes[i].focused = foc;
            self.ui.nodes[i].disabled = ro;
            self.ui.nodes[i].value.set(buf.as_str());
        }
        edited
    }

    #[inline]
    pub fn text_input(
        &mut self,
        id: &str,
        buf: &mut String,
        max_bytes: usize,
        placeholder: Option<&str>,
        w: i32,
    ) -> InputOutcome {
        let opts = TextInputOpts {
            placeholder,
            ..TextInputOpts::default()
        };
        self.text_input_opts(id, buf, max_bytes, w, &opts)
    }

    pub fn text_input_opts(
        &mut self,
        id: &str,
        buf: &mut String,
        max_bytes: usize,
        w: i32,
        opts: &TextInputOpts<'_>,
    ) -> InputOutcome {
        if max_bytes == 0 {
            return InputOutcome::default();
        }
        if buf.len() > max_bytes {
            let cut = utf8_snap_boundary(buf.as_str(), max_bytes.min(i32::MAX as usize) as i32);
            buf.truncate(cut);
        }

        let ph = opts.placeholder;
        let pre = opts.prefix;
        let lsuf = opts.locked_suffix;
        let sel_af = opts.select_all_on_focus;
        let pw = opts.password;
        let ro = opts.read_only;
        let af = opts.auto_focus;

        let sc = self.scale();
        let layer = self.layer();
        let px = self.sc_px(8);
        let py = self.sc_px(4);
        let req_w = if w > 0 { self.sc_px(w) } else { 0 };
        let r = self.alloc_rect_px(req_w, FONT_H * sc + py * 2);
        let idx = self.add_node(id, ph.unwrap_or(""), WidgetKind::TextInput, r, true);
        let nid = idx.map_or(IdStr::new(), |i| self.ui.nodes[i].id);
        let hov = self.hit_visible_layer(r, layer);

        let (was_f, mut foc, mut slot) =
            self.text_sync_focus(nid.as_str(), buf.as_str(), af, sel_af, true);

        let pre_w = match pre {
            Some(s) if !s.is_empty() => {
                (font::text_width(s, sc) + self.sc_px(6)).clamp(0, (r.w / 3).max(0))
            }
            _ => 0,
        };
        let suf_w = match lsuf {
            Some(s) if !s.is_empty() => {
                (font::text_width(s, sc) + self.sc_px(12)).clamp(0, (r.w / 2).max(0))
            }
            _ => 0,
        };
        let iw = r.w - px * 2 - pre_w - (if suf_w > 0 { suf_w + sc } else { 0 });
        let inner = Rect::new(r.x + px + pre_w, r.y + py, iw.max(0), r.h - py * 2);

        let mg = sc * 4;
        let fw0 = text_total_w(buf.as_str(), sc, pw);
        let mut ptr_sx = if was_f {
            self.ui.text_scroll_x
        } else {
            slot.map_or(0, |si| self.ui.text_rt.slots[si].scroll_x)
        };
        let mut edited = false;
        let mut submitted = false;
        let is_drag;
        {
            let mut tbuf = TextBuf::Editable(buf, max_bytes);
            let pparams = PtrParams {
                hit_r: r,
                text_r: inner,
                layer,
                v_step: 0,
                h_step: sc * 4,
                max_sy: 0,
                max_sx: if inner.w > mg && fw0 > inner.w - mg {
                    fw0 - (inner.w - mg)
                } else {
                    0
                },
                was_f,
                ml: false,
                edit: !ro,
                pw,
                sel_all_f: sel_af,
                blocked: false,
                has_v: false,
                has_h: true,
                h_prop: true,
                track_slot: true,
                xy: XyMapper::SingleLine { sc, pw },
            };
            is_drag = self.text_pointer_interact(
                nid.as_str(),
                &mut tbuf,
                &pparams,
                &mut foc,
                &mut slot,
                None,
                Some(&mut ptr_sx),
                Some(&mut edited),
                None,
            );
            if foc {
                if slot.is_none() {
                    slot = self.ui.text_rt.slot_lookup(nid.as_str(), true);
                }
                let kparams = KeyParams {
                    ce_idx: None,
                    inner_w: inner.w,
                    view_h: inner.h,
                    line_h: FONT_H * sc,
                    max_sy: 0,
                    ml: false,
                    edit_keys: true,
                    ro,
                    pw,
                    scroll_only: false,
                    wrap: false,
                };
                self.text_handle_key_edit(
                    nid.as_str(),
                    &mut tbuf,
                    &kparams,
                    &mut foc,
                    slot,
                    None,
                    Some(&mut submitted),
                    Some(&mut edited),
                    None,
                    None,
                );
            }
        }

        let ime = foc && !ro && !pw && !self.ui.ime_preedit.is_empty();
        let ime_w = if ime {
            font::text_width(self.ui.ime_preedit.as_str(), sc)
        } else {
            0
        };
        let mut sx = 0i32;
        let mut cpx = 0i32;
        if foc {
            self.ui.caret_pos = utf8_snap_boundary(buf.as_str(), self.ui.caret_pos) as i32;
            cpx = text_x_for_byte(buf.as_str(), self.ui.caret_pos, sc, pw);
            let fw = text_total_w(buf.as_str(), sc, pw) + ime_w;
            let ms = if inner.w > mg && fw > inner.w - mg {
                fw - (inner.w - mg)
            } else {
                0
            };
            sx = self.ui.text_scroll_x.clamp(0, ms);
            if !is_drag && inner.w > mg {
                if cpx + ime_w - sx > inner.w - mg {
                    sx = cpx + ime_w - (inner.w - mg);
                } else if cpx < sx {
                    sx = cpx;
                }
            }
            sx = sx.clamp(0, ms);
            self.ui.text_scroll_x = sx;
            if slot.is_none() {
                slot = self.ui.text_rt.slot_lookup(nid.as_str(), true);
            }
            self.slot_save(slot, nid.as_str(), buf.as_str(), sx);
            if !ro && !pw {
                self.set_ime_rect(Rect::new(inner.x + cpx - sx, inner.y, sc * 2, FONT_H * sc));
            }
        } else if let Some(si) = slot {
            let fw = text_total_w(buf.as_str(), sc, pw);
            let ms = if inner.w > mg && fw > inner.w - mg {
                fw - (inner.w - mg)
            } else {
                0
            };
            sx = self.ui.text_rt.slots[si].scroll_x.clamp(0, ms);
        }

        let input_bg = self.ui.theme.input_bg;
        let input_focus = self.ui.theme.input_focus;
        let input_bdr = self.ui.theme.input_bdr;
        let text_sec = self.ui.theme.text_sec;
        let text_dim = self.ui.theme.text_dim;
        let text_pri = self.ui.theme.text_pri;
        let pill_bg = self.ui.theme.pill_bg;
        let hairline = self.ui.theme.hairline;
        let pill_act_bg = self.ui.theme.pill_act_bg;
        let pill_act_fg = self.ui.theme.pill_act_fg;
        let accent = self.ui.theme.accent;
        let sc12 = self.sc_px(12);
        let sc6 = self.sc_px(6);
        let caret_pos = self.ui.caret_pos;
        let ime_pre = self.ui.ime_preedit;
        let ime_c0 = self.ui.ime_preedit_c0;
        let ime_c1 = self.ui.ime_preedit_c1;
        let sel_rng = if foc {
            sel_get_range(self.ui, nid.as_str(), buf.as_str())
        } else {
            None
        };

        self.with_canvas(|c| {
            draw::rect(c, r, input_bg);
            draw::rect_outline(c, r, if foc { input_focus } else { input_bdr }, sc);
            if foc {
                draw::focus_ring(c, r, input_focus);
            }
            if let Some(pstr) = pre
                && !pstr.is_empty()
                && pre_w > 0
            {
                draw::text_clipped(c, r.x + px, inner.y, pre_w, pstr, text_sec);
            }
            if let Some(sstr) = lsuf
                && !sstr.is_empty()
                && suf_w > 0
            {
                let pill = Rect::new(r.x + r.w - suf_w - sc, r.y + sc, suf_w, r.h - sc * 2);
                draw::rect(c, pill, pill_bg);
                draw::vline(c, pill.x, pill.y, pill.h, hairline, sc);
                if pill.w > sc12 {
                    draw::text_clipped(c, pill.x + sc6, inner.y, pill.w - sc12, sstr, text_dim);
                }
            }
        });

        let pclip = self.clip(inner);
        let (slo, shi) = sel_rng.unwrap_or((0, 0));
        self.with_canvas(|c| {
            if buf.is_empty() && !ime && !foc {
                if let Some(pstr) = ph
                    && !pstr.is_empty()
                {
                    draw::text_clipped(c, inner.x, inner.y, inner.w, pstr, text_dim);
                }
            } else if ime {
                draw_line_with_ime(
                    c,
                    inner.x - sx,
                    inner.y,
                    inner.x + inner.w,
                    buf.as_str(),
                    caret_pos,
                    slo,
                    shi,
                    ime_pre.as_str(),
                    ime_c0,
                    ime_c1,
                    text_pri,
                    pill_act_bg,
                    pill_act_fg,
                    accent,
                );
            } else {
                draw_slice_with_sel(
                    c,
                    inner.x - sx,
                    inner.y,
                    buf.as_str(),
                    slo,
                    shi,
                    pw,
                    text_pri,
                    pill_act_bg,
                    pill_act_fg,
                );
                if foc {
                    draw::rect(
                        c,
                        Rect::new(inner.x + cpx - sx, inner.y, if ro { sc } else { sc * 2 }, FONT_H * sc),
                        if ro { text_sec } else { accent },
                    );
                }
            }
        });
        self.unclip(pclip);

        if let Some(i) = idx {
            self.ui.nodes[i].hovered = hov;
            self.ui.nodes[i].focused = foc;
            self.ui.nodes[i].disabled = ro;
            if pw {
                self.ui.nodes[i].value.clear();
            } else {
                self.ui.nodes[i].value.set(buf.as_str());
            }
        }
        InputOutcome {
            changed: edited,
            submitted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Canvas, MemoryClipboard};
    use crate::ui::Ui;

    #[test]
    fn utf8_navigation_and_sanitization_invariants() {
        let s = "héllo 🌍 world";
        assert_eq!(utf8_next_byte(s, 0), 1);
        assert_eq!(utf8_next_byte(s, 1), 3);
        assert_eq!(utf8_prev_byte(s, 3), 1);
        assert_eq!(utf8_snap_boundary(s, 2), 1);
        assert_eq!(utf8_next_word(s, 0), 7);
        assert_eq!(utf8_prev_word(s, s.len()), 12);

        let mut clean = String::new();
        sanitize_text("a\r\nb\tc\x01\r\n", &mut clean, 64, false);
        assert_eq!(clean, "a  b c");
        sanitize_text("a\r\nb\tc\x01\r\n", &mut clean, 64, true);
        assert_eq!(clean, "a\nb c\n");
    }

    #[test]
    fn undo_redo_circular_arena_and_truncation() {
        let mut rt = TextRuntime::default();
        let mut buf = String::from("hello");
        let mut caret = 5i32;

        rt.undo_push("t1", "init", 4, false);
        rt.undo_push("t1", "hell", 4, false);
        assert!(rt.undo_apply("t1", None, &mut buf, 64, &mut caret, false));
        assert_eq!(buf, "hell");
        assert_eq!(caret, 4);
        assert!(rt.undo_apply("t1", None, &mut buf, 64, &mut caret, false));
        assert_eq!(buf, "init");
        assert!(rt.undo_apply("t1", None, &mut buf, 64, &mut caret, true));
        assert_eq!(buf, "hell");

        let big = "é".repeat(1000);
        for i in 0..40 {
            rt.undo_push("t2", &big, i, false);
        }
        let mut small = String::new();
        let mut c2 = 0;
        assert!(rt.undo_apply("t2", None, &mut small, 5, &mut c2, false));
        assert_eq!(small, "éé");
        assert!(small.len() <= 5);
    }

    #[test]
    fn wrap_cache_o1_hit_and_checkpoint_seek() {
        let mut rt = TextRuntime::default();
        let mut text = String::new();
        for i in 0..200 {
            text.push_str("line ");
            text.push_str(&i.to_string());
            text.push('\n');
        }
        let h = hash_bytes64(text.as_bytes());
        let idx1 = rt.wcache_get(42, &text, h, 200, 1, false, true);
        assert_eq!(rt.wcache[idx1].total_lines, 201);
        let tick1 = rt.wcache[idx1].last_used;
        let idx2 = rt.wcache_get(42, &text, h, 200, 1, false, true);
        assert_eq!(idx1, idx2);
        assert!(rt.wcache[idx2].last_used > tick1);

        let (l, off) = wcache_seek_line(&rt.wcache[idx1], 150);
        assert!(l <= 150);
        assert!(off <= text.len());
    }

    #[test]
    fn text_input_key_edit_and_clipboard_roundtrip() {
        let mut ui = Ui::new();
        ui.set_clipboard(Some(Box::new(MemoryClipboard::new())));
        let mut px = vec![0u32; 200 * 60];
        let mut buf = String::from("ab");
        let mut sub = false;

        let mut f = ui.begin(Canvas::new(&mut px, 200, 60, 200, 1), 10);
        f.ui.focus_id.set("ti");
        f.ui.caret_pos = 2;
        let slot = f.ui.text_rt.slot_lookup("ti", true);
        let kparams = KeyParams {
            ce_idx: None,
            inner_w: 180,
            view_h: 20,
            line_h: 16,
            max_sy: 0,
            ml: false,
            edit_keys: true,
            ro: false,
            pw: false,
            scroll_only: false,
            wrap: false,
        };
        let mut foc = true;
        let mut edited = false;

        f.ui.has_key = true;
        f.ui.key_utf8.set("é\n");
        {
            let mut tbuf = TextBuf::Editable(&mut buf, 16);
            f.text_handle_key_edit(
                "ti",
                &mut tbuf,
                &kparams,
                &mut foc,
                slot,
                None,
                Some(&mut sub),
                Some(&mut edited),
                None,
                None,
            );
        }
        assert!(edited);
        assert_eq!(buf, "abé");
        assert!(!buf.contains('\n'));

        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = b'a' as u32;
        f.ui.key_mods = MOD_CTRL;
        f.ui.key_utf8.clear();
        {
            let mut tbuf = TextBuf::Editable(&mut buf, 16);
            f.text_handle_key_edit("ti", &mut tbuf, &kparams, &mut foc, slot, None, None, None, None, None);
        }
        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = b'c' as u32;
        f.ui.key_mods = MOD_CTRL;
        {
            let mut tbuf = TextBuf::Editable(&mut buf, 16);
            f.text_handle_key_edit("ti", &mut tbuf, &kparams, &mut foc, slot, None, None, None, None, None);
        }

        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = b'v' as u32;
        f.ui.key_mods = MOD_CTRL;
        f.ui.sel_anchor = 4;
        f.ui.sel_head = 4;
        f.ui.caret_pos = 4;
        {
            let mut tbuf = TextBuf::Editable(&mut buf, 16);
            f.text_handle_key_edit("ti", &mut tbuf, &kparams, &mut foc, slot, None, None, None, None, None);
        }
        assert_eq!(buf, "abéabé");

        f.ui.has_key = true;
        f.ui.key_consumed = false;
        f.ui.key_sym = b'z' as u32;
        f.ui.key_mods = MOD_CTRL;
        {
            let mut tbuf = TextBuf::Editable(&mut buf, 16);
            f.text_handle_key_edit("ti", &mut tbuf, &kparams, &mut foc, slot, None, None, None, None, None);
        }
        assert_eq!(buf, "abé");
    }

    #[test]
    fn word_and_line_bounds_utf8_safe() {
        let s = "hello, world!\nsecond line";
        assert_eq!(word_bounds_at(s, 2), (0, 5));
        assert_eq!(word_bounds_at(s, 5), (5, 6));
        assert_eq!(logical_line_bounds(s, 3), (0, 13));
        assert_eq!(logical_line_bounds(s, 16), (14, s.len()));
    }
}
