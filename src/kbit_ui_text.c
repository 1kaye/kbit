#include "kbit_ui_internal.h"

#include <ctype.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>

/* UTF-8 navigation, persistent per-widget text slots, zero-malloc undo/redo ring,
 * 8-slot LRU wrap/metrics checkpoint cache, IME preedit + cursor rect,
 * single-line text input, selectable labels, wrapped text view, and multiline
 * text area. Zero heap allocations per frame. */

/* ---- Internal UTF-8 & IME helpers (declared in kbit_ui_internal.h) ---- */

int kbit_ui_utf8_prev_byte(const char *s, int pos) {
    if (!s || pos <= 0) return 0;
    pos--;
    while (pos > 0 && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos--;
    return pos;
}

int kbit_ui_utf8_next_byte(const char *s, int len, int pos) {
    if (!s || pos >= len) return len > 0 ? len : 0;
    if (pos < 0) pos = 0;
    pos++;
    while (pos < len && ((unsigned char)s[pos] & 0xC0u) == 0x80u) pos++;
    return pos;
}

int kbit_ui_utf8_prev_word(const char *s, int pos) {
    if (!s || pos <= 0) return 0;
    while (pos > 0 && isspace((unsigned char)s[pos - 1])) pos--;
    while (pos > 0 && !isspace((unsigned char)s[pos - 1])) pos = kbit_ui_utf8_prev_byte(s, pos);
    return pos;
}

int kbit_ui_utf8_next_word(const char *s, int len, int pos) {
    if (!s || len <= 0) return 0;
    if (pos < 0) pos = 0;
    while (pos < len && !isspace((unsigned char)s[pos])) pos = kbit_ui_utf8_next_byte(s, len, pos);
    while (pos < len && isspace((unsigned char)s[pos])) pos++;
    return pos;
}

void kbit_ui_set_ime_rect(kbit_ui_t *ui, kbit_rect_t r) {
    if (ui) { ui->ime_want_active = true; ui->ime_rect = r; }
}

/* ---- Local utilities ---- */

static inline int ui_layer(const kbit_ui_t *ui) { return ui->modal_depth + ui->overlay_depth; }
static inline int clamp_int(int v, int lo, int hi) { return v < lo ? lo : (v > hi ? hi : v); }
static inline int64_t clamp_i64(int64_t v, int64_t lo, int64_t hi) { return v < lo ? lo : (v > hi ? hi : v); }
static inline int i64_to_int_pos(int64_t v) { return v < 0 ? 0 : (v > INT_MAX ? INT_MAX : (int)v); }
static inline bool left_drag_held(const kbit_ui_t *ui) {
    return kbit_ui_mouse_down(ui, KBIT_BTN_LEFT) && !kbit_ui_mouse_released(ui, KBIT_BTN_LEFT);
}

static int utf8_snap_boundary(const char *s, int len, int pos) {
    if (!s || len <= 0) return 0;
    pos = clamp_int(pos, 0, len);
    while (pos > 0 && pos < len && (((unsigned char)s[pos] & 0xC0u) == 0x80u)) pos--;
    return pos;
}

static int utf8_char_count_upto(const char *s, int bp) {
    if (!s || bp <= 0) return 0;
    int n = 0; const char *p = s, *e = s + bp;
    while (p < e && kbit_utf8_next(&p) != 0) n++;
    return n;
}

static int utf8_byte_for_char(const char *s, int len, int tc) {
    if (!s || len <= 0 || tc <= 0) return 0;
    int n = 0; const char *p = s, *e = s + len;
    while (p < e && n < tc && kbit_utf8_next(&p) != 0) n++;
    return (int)(p - s);
}

static int text_x_for_byte(const char *b, int len, int bp, int sc, bool pw) {
    bp = utf8_snap_boundary(b, len, bp);
    return pw ? utf8_char_count_upto(b, bp) * KBIT_FONT_W * sc : kbit_font_x_for_byte_n(b, (size_t)len, bp, sc);
}

static int text_byte_for_x(const char *b, int len, int tx, int sc, bool pw) {
    if (!b || len <= 0 || tx <= 0) return 0;
    if (pw) {
        int adv = KBIT_FONT_W * sc;
        return adv > 0 ? utf8_byte_for_char(b, len, clamp_int((tx + adv / 2) / adv, 0, utf8_char_count_upto(b, len))) : 0;
    }
    return utf8_snap_boundary(b, len, kbit_font_byte_for_x_n(b, (size_t)len, tx, sc));
}

static int text_total_w(const char *b, int len, int sc, bool pw) {
    if (!b || len <= 0) return 0;
    return pw ? utf8_char_count_upto(b, len) * KBIT_FONT_W * sc : kbit_font_width_n(b, (size_t)len, sc);
}

static int word_cls(unsigned char c) { return isspace(c) ? 0 : ((isalnum(c) || c == '_' || c >= 0x80u) ? 1 : 2); }

static void word_bounds_at(const char *s, int len, int pos, int *out_lo, int *out_hi) {
    if (!s || len <= 0) { *out_lo = *out_hi = 0; return; }
    int p = utf8_snap_boundary(s, len, pos);
    if (p == len) p = kbit_ui_utf8_prev_byte(s, len);
    int cls = word_cls((unsigned char)s[p]), lo = p, hi = p;
    while (lo > 0) {
        int prev = kbit_ui_utf8_prev_byte(s, lo);
        if (word_cls((unsigned char)s[prev]) != cls) break;
        lo = prev;
    }
    while (hi < len && word_cls((unsigned char)s[hi]) == cls) hi = kbit_ui_utf8_next_byte(s, len, hi);
    *out_lo = lo; *out_hi = hi;
}

static void logical_line_bounds(const char *s, int len, int pos, int *out_lo, int *out_hi) {
    if (!s || len <= 0) { *out_lo = *out_hi = 0; return; }
    int p = utf8_snap_boundary(s, len, pos), lo = p, hi = p;
    while (lo > 0 && s[lo - 1] != '\n') lo--;
    while (hi < len && s[hi] != '\n') hi++;
    *out_lo = lo; *out_hi = hi;
}

static bool sel_owns(const kbit_ui_t *ui, const char *nid) {
    return ui->sel_id[0] && nid && nid[0] && strcmp(ui->sel_id, nid) == 0;
}

static bool sel_get_range(const kbit_ui_t *ui, const char *nid, const char *s, int len, int *lo, int *hi) {
    if (!sel_owns(ui, nid)) { *lo = *hi = 0; return false; }
    int a = utf8_snap_boundary(s, len, ui->sel_anchor), h = utf8_snap_boundary(s, len, ui->sel_head);
    *lo = a <= h ? a : h; *hi = a <= h ? h : a;
    return *lo < *hi;
}

static void sel_set(kbit_ui_t *ui, const char *nid, int a, int h) {
    kbit_ui_copy_str(ui->sel_id, sizeof(ui->sel_id), nid);
    ui->sel_anchor = a; ui->sel_head = h;
}

static void sel_collapse(kbit_ui_t *ui, const char *nid, int pos) {
    sel_set(ui, nid, pos, pos); ui->text_select_all = false;
}

static void sel_clear_if_owner(kbit_ui_t *ui, const char *nid) {
    if (!nid || sel_owns(ui, nid)) {
        ui->sel_id[0] = '\0'; ui->sel_anchor = ui->sel_head = 0;
        ui->text_dragging = ui->text_select_all = false;
    }
}

static uint64_t hash_bytes64(const char *s, size_t len) {
    uint64_t h0 = 0x9E3779B97F4A7C15ULL ^ len, h1 = 0xBF58476D1CE4E5B9ULL;
    uint64_t h2 = 0x94D049BB133111EBULL, h3 = 0xD6E8FEB86659FD93ULL;
    const unsigned char *p = (const unsigned char *)s;
    size_t i = 0;
    for (; i + 32 <= len; i += 32) {
        uint64_t w0, w1, w2, w3;
        memcpy(&w0, p + i, 8); memcpy(&w1, p + i + 8, 8);
        memcpy(&w2, p + i + 16, 8); memcpy(&w3, p + i + 24, 8);
        h0 = (h0 ^ w0) * 0x9E3779B185EBCA87ULL; h1 = (h1 ^ w1) * 0xC2B2AE3D27D4EB4FULL;
        h2 = (h2 ^ w2) * 0x165667B19E3779F9ULL; h3 = (h3 ^ w3) * 0x85EBCA77C2B2AE63ULL;
    }
    uint64_t h = h0 ^ (h1 << 1) ^ (h2 >> 1) ^ (h3 << 3);
    for (; i + 8 <= len; i += 8) { uint64_t w; memcpy(&w, p + i, 8); h = (h ^ w) * 0x9E3779B185EBCA87ULL; }
    for (; i < len; i++) h = (h ^ p[i]) * 0x100000001B3ULL;
    h ^= h >> 33; h *= 0xFF51AFD7ED558CCDULL; h ^= h >> 33;
    return h;
}

/* ---- Persistent per-widget slots & focus-track (keyed by ui + ui_gen) ---- */

#define TEXT_SLOT_COUNT    16
#define FOCUS_TRACK_COUNT   8

typedef enum { UNDO_NONE = 0, UNDO_INS, UNDO_BS, UNDO_DEL, UNDO_OTHER } undo_kind_t;

typedef struct {
    const void *ui; uint32_t ui_gen; char id[KBIT_UI_ID_MAX];
    int scroll_x, caret_pos, sel_anchor, sel_head, last_edit_caret, last_edit_len;
    uint64_t last_used; int64_t last_edit_ms; uint8_t last_edit_kind; bool used, last_edit_space;
} text_slot_t;

typedef struct {
    const void *ui; uint32_t ui_gen; char id[KBIT_UI_ID_MAX]; uint64_t last_used; bool used;
} focus_track_t;

static text_slot_t   g_slots[TEXT_SLOT_COUNT];
static uint64_t      g_slot_tick = 0;
static focus_track_t g_ftrack[FOCUS_TRACK_COUNT];
static uint64_t      g_ftrack_tick = 0;

static text_slot_t *slot_lookup(const kbit_ui_t *ui, const char *nid, bool create) {
    if (!ui || !nid || !nid[0]) return NULL;
    int pick = 0;
    for (int i = 0; i < TEXT_SLOT_COUNT; i++) {
        text_slot_t *s = &g_slots[i];
        if (s->used && s->ui == ui && s->ui_gen == ui->ui_gen && strcmp(s->id, nid) == 0) {
            s->last_used = ++g_slot_tick; return s;
        }
        if (!s->used) pick = i;
        else if (g_slots[pick].used && s->last_used < g_slots[pick].last_used) pick = i;
    }
    if (!create) return NULL;
    text_slot_t *s = &g_slots[pick];
    memset(s, 0, sizeof(*s));
    s->ui = ui; s->ui_gen = ui->ui_gen; s->last_used = ++g_slot_tick; s->used = true;
    kbit_ui_copy_str(s->id, sizeof(s->id), nid);
    return s;
}

static focus_track_t *ftrack_slot(const kbit_ui_t *ui, bool create) {
    if (!ui) return NULL;
    int pick = 0;
    for (int i = 0; i < FOCUS_TRACK_COUNT; i++) {
        if (g_ftrack[i].used && g_ftrack[i].ui == ui && g_ftrack[i].ui_gen == ui->ui_gen) return &g_ftrack[i];
        if (!g_ftrack[i].used) pick = i;
        else if (g_ftrack[pick].used && g_ftrack[i].last_used < g_ftrack[pick].last_used) pick = i;
    }
    if (!create) return NULL;
    g_ftrack[pick] = (focus_track_t){ .ui = ui, .ui_gen = ui->ui_gen, .used = true };
    return &g_ftrack[pick];
}

static void ftrack_set(const kbit_ui_t *ui, const char *nid) {
    focus_track_t *ft = ftrack_slot(ui, true);
    if (ft) { kbit_ui_copy_str(ft->id, sizeof(ft->id), nid ? nid : ""); ft->last_used = ++g_ftrack_tick; }
}

static void slot_save(text_slot_t *s, const kbit_ui_t *ui, const char *nid, const char *txt, int len, int sx) {
    if (!s || !ui) return;
    s->scroll_x = sx; s->caret_pos = utf8_snap_boundary(txt, len, ui->caret_pos);
    s->sel_anchor = sel_owns(ui, nid) ? utf8_snap_boundary(txt, len, ui->sel_anchor) : s->caret_pos;
    s->sel_head = sel_owns(ui, nid) ? utf8_snap_boundary(txt, len, ui->sel_head) : s->caret_pos;
}

static void undo_reset_coalesce(text_slot_t *s) { if (s) { s->last_edit_kind = UNDO_NONE; s->last_edit_space = false; } }

static void text_sync_focus(kbit_ui_t *ui, const char *nid, const char *s, int len,
                            bool auto_focus, bool sel_all_focus, bool allow_sx,
                            bool *was_f_out, bool *f_out, text_slot_t **slot_out) {
    bool was_f = kbit_ui_is_focused(ui, nid), foc = was_f;
    text_slot_t *slot = slot_lookup(ui, nid, false);

    if (was_f && nid[0] && !ui->text_focus_select_all) {
        focus_track_t *ft = ftrack_slot(ui, false);
        if (strcmp(ft ? ft->id : "", nid) != 0) {
            if (slot) {
                ui->text_scroll_x = allow_sx ? slot->scroll_x : 0;
                int a = utf8_snap_boundary(s, len, slot->sel_anchor), h = utf8_snap_boundary(s, len, slot->sel_head);
                ui->caret_pos = utf8_snap_boundary(s, len, slot->caret_pos);
                sel_set(ui, nid, a, h);
                ui->text_select_all = len > 0 && ((a == 0 && h == len) || (a == len && h == 0));
                undo_reset_coalesce(slot);
            } else {
                ui->text_scroll_x = 0; ui->caret_pos = utf8_snap_boundary(s, len, ui->caret_pos);
                sel_collapse(ui, nid, ui->caret_pos);
                slot = slot_lookup(ui, nid, true);
            }
            ftrack_set(ui, nid);
        }
    }
    if (auto_focus && !was_f && !ui->focus_id[0] && nid[0]) {
        kbit_ui_set_focus_id(ui, nid); foc = true;
        slot = slot_lookup(ui, nid, true);
        ui->text_scroll_x = (allow_sx && slot) ? slot->scroll_x : 0;
        ui->caret_pos = len;
        if (sel_all_focus && len > 0) { sel_set(ui, nid, 0, len); ui->text_select_all = true; }
        else sel_collapse(ui, nid, len);
        ftrack_set(ui, nid);
    }
    if (foc && ui->text_focus_select_all) {
        ui->text_focus_select_all = false; ui->caret_pos = len;
        sel_set(ui, nid, 0, len); ui->text_select_all = len > 0;
        slot = slot_lookup(ui, nid, true); ftrack_set(ui, nid);
    }
    if (foc && ui->text_select_all && !sel_owns(ui, nid) && len > 0) sel_set(ui, nid, 0, len);
    if (foc) ui->caret_pos = utf8_snap_boundary(s, len, ui->caret_pos);
    *was_f_out = was_f; *f_out = foc; *slot_out = slot;
}

/* ---- Zero-malloc Undo/Redo Ring (32 nodes, 32KB circular arena) ---- */

#define UNDO_MAX_NODES 32
#define UNDO_ARENA_SIZE 32768
#define UNDO_MAX_SNAP 4096
#define UNDO_COALESCE_MS 1500

typedef struct {
    const void *ui; uint32_t ui_gen, seq; char id[KBIT_UI_ID_MAX];
    int arena_off, len, caret; bool is_redo, valid;
} undo_node_t;

static undo_node_t g_undo[UNDO_MAX_NODES];
static char        g_undo_arena[UNDO_ARENA_SIZE];
static char        g_undo_tmp[UNDO_MAX_SNAP + 1];
static int         g_undo_head = 0;
static uint32_t    g_undo_seq = 0;

static void undo_push(const kbit_ui_t *ui, const char *nid, const char *text, int len, int caret, bool redo) {
    if (!ui || !nid || !nid[0] || !text || len < 0 || len > UNDO_MAX_SNAP) return;
    int off = 0, need = len > 0 ? len + 1 : 0;
    if (need > 0) {
        if (need > UNDO_ARENA_SIZE) return;
        if (g_undo_head + need > UNDO_ARENA_SIZE) g_undo_head = 0;
        off = g_undo_head;
        int end = off + need;
        for (int i = 0; i < UNDO_MAX_NODES; i++) {
            if (g_undo[i].valid && g_undo[i].len > 0 && g_undo[i].arena_off < end &&
                g_undo[i].arena_off + g_undo[i].len + 1 > off) g_undo[i].valid = false;
        }
        memcpy(g_undo_arena + off, text, (size_t)len);
        g_undo_arena[off + len] = '\0';
        g_undo_head = end;
    }
    int pick = 0; uint32_t oldest = UINT32_MAX;
    for (int i = 0; i < UNDO_MAX_NODES; i++) {
        if (!g_undo[i].valid) { pick = i; break; }
        if (g_undo[i].seq <= oldest) { oldest = g_undo[i].seq; pick = i; }
    }
    g_undo[pick] = (undo_node_t){ .ui = ui, .ui_gen = ui->ui_gen, .arena_off = off, .len = len,
                                  .caret = caret, .seq = ++g_undo_seq, .is_redo = redo, .valid = true };
    kbit_ui_copy_str(g_undo[pick].id, sizeof(g_undo[pick].id), nid);
}

static void undo_before_edit(const kbit_ui_t *ui, const char *nid, text_slot_t *s, const char *buf,
                             int len, int caret, undo_kind_t kind, bool sp, bool force_new) {
    for (int i = 0; i < UNDO_MAX_NODES; i++) {
        if (g_undo[i].valid && g_undo[i].is_redo && g_undo[i].ui == ui &&
            g_undo[i].ui_gen == ui->ui_gen && strcmp(g_undo[i].id, nid) == 0) g_undo[i].valid = false;
    }
    bool coal = !force_new && s && (kind == UNDO_INS || kind == UNDO_BS || kind == UNDO_DEL) &&
                s->last_edit_kind == (uint8_t)kind && s->last_edit_caret == caret &&
                s->last_edit_len == len && ui->now_ms >= s->last_edit_ms &&
                ui->now_ms - s->last_edit_ms <= UNDO_COALESCE_MS &&
                (kind != UNDO_INS || !(s->last_edit_space && !sp));
    if (!coal) undo_push(ui, nid, buf, len, caret, false);
}

static void undo_after_edit(text_slot_t *s, int64_t ms, undo_kind_t k, int c, int l, bool sp) {
    if (s) { s->last_edit_ms = ms; s->last_edit_caret = c; s->last_edit_len = l; s->last_edit_kind = (uint8_t)k; s->last_edit_space = sp; }
}

static bool undo_apply(kbit_ui_t *ui, const char *nid, text_slot_t *s, char *buf, size_t cap,
                       int *len_io, int *caret_io, bool redo) {
    int pick = -1; uint32_t best = 0;
    for (int i = 0; i < UNDO_MAX_NODES; i++) {
        if (g_undo[i].valid && g_undo[i].is_redo == redo && g_undo[i].ui == ui &&
            g_undo[i].ui_gen == ui->ui_gen && strcmp(g_undo[i].id, nid) == 0 &&
            (pick < 0 || g_undo[i].seq >= best)) { best = g_undo[i].seq; pick = i; }
    }
    if (pick < 0) return false;
    int nlen = clamp_int(g_undo[pick].len, 0, UNDO_MAX_SNAP), tc = g_undo[pick].caret;
    if (nlen > 0) memcpy(g_undo_tmp, g_undo_arena + g_undo[pick].arena_off, (size_t)nlen);
    g_undo_tmp[nlen] = '\0'; g_undo[pick].valid = false;
    undo_push(ui, nid, buf, *len_io, *caret_io, !redo);
    size_t take = (size_t)nlen;
    if (take >= cap) {
        take = cap - 1;
        while (take > 0 && (((unsigned char)g_undo_tmp[take] & 0xC0u) == 0x80u)) take--;
    }
    if (take > 0) memcpy(buf, g_undo_tmp, take);
    buf[take] = '\0'; *len_io = (int)take; *caret_io = utf8_snap_boundary(buf, *len_io, tc);
    undo_reset_coalesce(s);
    return true;
}

/* ---- 8-slot Static BSS LRU Wrap / Metrics Checkpoint Cache ---- */

#define WRAP_CACHE_SLOTS 8
#define WRAP_CHECKPOINTS 64

typedef struct {
    const void *ui, *fb; uint32_t ui_gen, id_hash; size_t len; uint64_t chash, last_used;
    int inner_w, scale, total_lines, max_line_w, cp_stride, cp_count;
    size_t cp_off[WRAP_CHECKPOINTS];
    bool word_wrap, has_tail, used;
} wrap_cache_t;

static wrap_cache_t g_wcache[WRAP_CACHE_SLOTS];
static uint64_t     g_wcache_tick = 0;

void kbit_ui_text_reset(const kbit_ui_t *ui) {
    if (!ui) return;
    for (int i = 0; i < TEXT_SLOT_COUNT; i++) if (g_slots[i].ui == ui) g_slots[i].used = false;
    for (int i = 0; i < FOCUS_TRACK_COUNT; i++) if (g_ftrack[i].ui == ui) g_ftrack[i].used = false;
    for (int i = 0; i < UNDO_MAX_NODES; i++) if (g_undo[i].ui == ui) g_undo[i].valid = false;
    for (int i = 0; i < WRAP_CACHE_SLOTS; i++) if (g_wcache[i].ui == ui) g_wcache[i].used = false;
}

static bool ml_next_line(const char *s, size_t len, int max_w, int sc, bool wrap, bool tail,
                         size_t *off_io, size_t *ls_out, size_t *vl_out, bool *done_tail) {
    if (*off_io < len) {
        size_t st = *off_io;
        if (wrap && max_w >= KBIT_FONT_W * sc) {
            size_t ll = 0;
            if (!kbit_font_wrap_next(s, len, max_w, sc, off_io, &ll) || *off_io <= st) return false;
            while (ll > 0 && (s[st + ll - 1] == '\n' || s[st + ll - 1] == '\r')) ll--;
            *ls_out = st; *vl_out = ll; return true;
        }
        if (wrap && !tail) { *ls_out = st; *vl_out = 0; *off_io = len; return true; }
        const char *nl = memchr(s + st, '\n', len - st);
        size_t p = nl ? (size_t)(nl - s) : len;
        size_t vis = (p > st && s[p - 1] == '\r') ? p - 1 : p;
        *ls_out = st; *vl_out = vis - st; *off_io = nl ? p + 1 : len;
        return true;
    }
    if (tail && done_tail && !*done_tail && (len == 0 || s[len - 1] == '\n')) {
        *done_tail = true; *ls_out = len; *vl_out = 0; return true;
    }
    return false;
}

static const wrap_cache_t *wcache_get(const kbit_ui_t *ui, uint32_t id_h, const char *s, size_t len,
                                      uint64_t chash, int iw, int sc, bool wrap, bool tail) {
    const void *fb = kbit_font_get_backend();
    int pick = 0;
    for (int i = 0; i < WRAP_CACHE_SLOTS; i++) {
        wrap_cache_t *e = &g_wcache[i];
        if (e->used && e->ui == ui && e->ui_gen == ui->ui_gen && e->id_hash == id_h && e->len == len &&
            e->chash == chash && e->inner_w == iw && e->scale == sc && e->fb == fb &&
            e->word_wrap == wrap && e->has_tail == tail) { e->last_used = ++g_wcache_tick; return e; }
        if (!e->used) pick = i;
        else if (g_wcache[pick].used && e->last_used < g_wcache[pick].last_used) pick = i;
    }
    wrap_cache_t *e = &g_wcache[pick];
    *e = (wrap_cache_t){ .ui = ui, .fb = fb, .ui_gen = ui->ui_gen, .id_hash = id_h, .len = len,
                         .chash = chash, .inner_w = iw, .scale = sc, .cp_stride = 1,
                         .word_wrap = wrap, .has_tail = tail, .used = true };
    int lines = 0, max_px = 0; size_t off = 0; bool done_tail = false;
    while (lines < 1000000) {
        size_t ls = 0, vl = 0;
        if (!ml_next_line(s, len, iw, sc, wrap, tail, &off, &ls, &vl, &done_tail)) break;
        if (lines == e->cp_count * e->cp_stride) {
            if (e->cp_count == WRAP_CHECKPOINTS) {
                for (int k = 0; k < WRAP_CHECKPOINTS / 2; k++) e->cp_off[k] = e->cp_off[k * 2];
                e->cp_count = WRAP_CHECKPOINTS / 2; e->cp_stride *= 2;
            }
            if (lines == e->cp_count * e->cp_stride) e->cp_off[e->cp_count++] = ls;
        }
        if (!wrap && vl > 0) { int w = kbit_font_width_n(s + ls, vl, sc); if (w > max_px) max_px = w; }
        lines++;
    }
    e->total_lines = (tail && lines == 0) ? 1 : lines;
    e->max_line_w = max_px; e->last_used = ++g_wcache_tick;
    return e;
}

static void wcache_seek_line(const wrap_cache_t *ce, int target, int *out_l, size_t *out_off) {
    if (!ce || ce->cp_count <= 0 || target <= 0) { *out_l = 0; *out_off = 0; return; }
    int slot = target / ce->cp_stride;
    if (slot >= ce->cp_count) slot = ce->cp_count - 1;
    *out_l = slot * ce->cp_stride; *out_off = ce->cp_off[slot];
}

static void wcache_seek_byte(const wrap_cache_t *ce, size_t bp, int *out_l, size_t *out_off) {
    if (!ce || ce->cp_count <= 0 || bp == 0) { *out_l = 0; *out_off = 0; return; }
    int lo = 0, hi = ce->cp_count - 1;
    while (lo < hi) { int mid = lo + (hi - lo + 1) / 2; if (ce->cp_off[mid] <= bp) lo = mid; else hi = mid - 1; }
    *out_l = lo * ce->cp_stride; *out_off = ce->cp_off[lo];
}

/* ---- Multiline layout, hit-testing & cursor math ---- */

static int ml_byte_at_line_x(const wrap_cache_t *ce, const char *s, size_t len, int mw,
                             int sc, bool wrap, bool tail, int target_line, int rx) {
    if (!s || len == 0 || target_line < 0 || (wrap && !tail && mw < KBIT_FONT_W * sc)) return 0;
    int cur = 0; size_t off = 0, last_ls = 0, last_vl = 0;
    wcache_seek_line(ce, target_line, &cur, &off);
    last_ls = off; bool dt = false;
    while (cur < 1000000) {
        size_t ls = 0, vl = 0;
        if (!ml_next_line(s, len, mw, sc, wrap, tail, &off, &ls, &vl, &dt)) break;
        last_ls = ls; last_vl = vl;
        if (cur == target_line) {
            int b = (vl > 0 && rx > 0) ? utf8_snap_boundary(s + ls, (int)vl, kbit_font_byte_for_x_n(s + ls, vl, rx, sc)) : 0;
            return (int)ls + b;
        }
        cur++;
    }
    return (int)(last_ls + last_vl);
}

static void ml_pos_info(const wrap_cache_t *ce, const char *s, size_t len, int mw, int sc, bool wrap,
                        int byte_pos, int *out_l, int *out_x, int *out_ls, int *out_le) {
    int bp = utf8_snap_boundary(s, (int)len, byte_pos), cur = 0;
    size_t off = 0, lls = 0, lvl = 0; bool dt = false;
    wcache_seek_byte(ce, (size_t)bp, &cur, &off); lls = off;
    while (cur < 1000000) {
        size_t ls = 0, vl = 0;
        if (!ml_next_line(s, len, mw, sc, wrap, true, &off, &ls, &vl, &dt)) break;
        lls = ls; lvl = vl;
        if ((ls == len && vl == 0) || ((size_t)bp >= ls && (size_t)bp < off) ||
            (off == len && (size_t)bp == len && (len == 0 || s[len - 1] != '\n'))) break;
        cur++;
    }
    int rel = clamp_int(bp - (int)lls, 0, (int)lvl);
    if (out_l) *out_l = (off == len && !dt && cur > 0 && lls < len && (size_t)bp > lls + lvl) ? cur - 1 : cur;
    if (out_x) *out_x = (rel > 0 && lvl > 0) ? kbit_font_x_for_byte_n(s + lls, lvl, rel, sc) : 0;
    if (out_ls) *out_ls = (int)lls;
    if (out_le) *out_le = (int)(lls + lvl);
}

static int ml_move_vertical(const wrap_cache_t *ce, const char *s, size_t len, int mw, int sc, bool wrap, int pos, int dl) {
    int cl = 0, cx = 0;
    ml_pos_info(ce, s, len, mw, sc, wrap, pos, &cl, &cx, NULL, NULL);
    return ml_byte_at_line_x(ce, s, len, mw, sc, wrap, true, cl + dl, cx);
}

typedef struct {
    const wrap_cache_t *ce; kbit_ui_sb_layout_t sbl; kbit_rect_t text_rect;
    int inner_w, view_h, max_line_w, max_scroll_x; int64_t total_h, max_scroll; bool has_sb, has_hsb;
} ml_layout_t;

static ml_layout_t ml_compute_layout(const kbit_ui_t *ui, uint32_t id_h, const char *s, size_t len,
                                     uint64_t chash, kbit_rect_t r, int px, int py, int lh,
                                     bool wrap, bool tail, bool allow_h) {
    ml_layout_t m = { 0 };
    int sc = ui->canvas.scale, sbs = kbit_ui_sc_px(ui, 8);
    int fvh = r.h > py * 2 ? r.h - py * 2 : 0, fiw = r.w > px * 2 ? r.w - px * 2 : 0;
    const wrap_cache_t *ce = wcache_get(ui, id_h, s, len, chash, fiw, sc, wrap, tail);
    int64_t th = (int64_t)ce->total_lines * lh;
    bool sb = th > fvh && fvh > 0; int sbr = sb ? sbs : 0;
    bool hsb = allow_h && !wrap && ce->max_line_w > fiw - sbr && fiw > sbr; int hsbr = hsb ? sbs : 0;
    if (hsb && !sb && th > fvh - hsbr && fvh > hsbr) { sb = true; sbr = sbs; }
    int iw = fiw > sbr ? fiw - sbr : 0, vh = fvh > hsbr ? fvh - hsbr : 0;
    if (wrap && sb) {
        ce = wcache_get(ui, id_h, s, len, chash, iw, sc, true, tail);
        th = (int64_t)ce->total_lines * lh; sb = th > vh && vh > 0 && sbr > 0;
    }
    int mg = sc * 4;
    m.ce = ce; m.has_sb = sb; m.has_hsb = hsb; m.sbl = kbit_ui_sb_rects(r, sc, sb, hsb);
    m.inner_w = iw; m.view_h = vh; m.total_h = th; m.max_line_w = ce->max_line_w;
    m.max_scroll = (sb && th > vh) ? clamp_i64(th - vh, 0, INT_MAX) : 0;
    m.max_scroll_x = (allow_h && !wrap && iw > mg && ce->max_line_w > iw - mg) ? ce->max_line_w - (iw - mg) : 0;
    m.text_rect = (kbit_rect_t){ r.x + px, r.y + py, iw, vh };
    return m;
}

/* ---- Clipboard, sanitization, edits & UTF-8-safe chunked drawing ---- */

static bool copy_slice_to_cb(kbit_clip_write_cb cb, void *u, const char *src, int lo, int hi) {
    if (!cb || !src || hi <= lo) return false;
    char tmp[4096]; size_t n = (size_t)(hi - lo);
    if (n >= sizeof(tmp)) {
        n = sizeof(tmp) - 1;
        while (n > 0 && (((unsigned char)src[lo + (int)n] & 0xC0u) == 0x80u)) n--;
    }
    memcpy(tmp, src + lo, n); tmp[n] = '\0';
    return cb(u, tmp);
}

static void push_primary(kbit_ui_t *ui, const char *s, int lo, int hi) {
    if (ui->primary_write_cb && hi > lo) (void)copy_slice_to_cb(ui->primary_write_cb, ui->primary_user, s, lo, hi);
}

static bool text_insert_utf8(char *buf, size_t cap, int *len, int *caret, const char *src, size_t slen) {
    if (!src || slen == 0 || (size_t)(*len) + 1 >= cap) return false;
    *caret = utf8_snap_boundary(buf, *len, *caret);
    size_t avail = cap - 1 - (size_t)(*len), take = slen <= avail ? slen : avail;
    while (take > 0 && take < slen && (((unsigned char)src[take] & 0xC0u) == 0x80u)) take--;
    if (take == 0) return false;
    memmove(buf + *caret + take, buf + *caret, (size_t)(*len - *caret + 1));
    memcpy(buf + *caret, src, take);
    *caret += (int)take; *len += (int)take;
    return true;
}

static void text_delete_range(char *buf, int *len, int lo, int hi, int *caret) {
    int a = utf8_snap_boundary(buf, *len, lo), b = utf8_snap_boundary(buf, *len, hi);
    if (b <= a) return;
    memmove(buf + a, buf + b, (size_t)(*len - b + 1));
    *len -= (b - a);
    if (caret) *caret = a;
}

static size_t sanitize_text(const char *src, size_t slen, char *dst, size_t cap, bool ml) {
    if (!src || !dst || cap == 0) return 0;
    if (!ml) while (slen > 0 && (src[slen - 1] == '\n' || src[slen - 1] == '\r')) slen--;
    size_t o = 0;
    for (size_t i = 0; i < slen && o + 1 < cap; i++) {
        unsigned char c = (unsigned char)src[i];
        if (c == '\r') { if (ml && i + 1 < slen && src[i + 1] == '\n') i++; dst[o++] = ml ? '\n' : ' '; }
        else if (c == '\n') dst[o++] = ml ? '\n' : ' ';
        else if (c == '\t') dst[o++] = ' ';
        else if (c >= 0x20u && c != 0x7Fu) dst[o++] = (char)c;
    }
    if (o > 0) {
        size_t back = o;
        while (back > 0 && (((unsigned char)dst[back - 1] & 0xC0u) == 0x80u)) back--;
        if (back > 0) {
            unsigned char lead = (unsigned char)dst[back - 1];
            size_t need = (lead & 0xE0u) == 0xC0u ? 2 : ((lead & 0xF0u) == 0xE0u ? 3 : ((lead & 0xF8u) == 0xF0u ? 4 : 1));
            if (o - (back - 1) < need) o = back - 1;
        }
    }
    dst[o] = '\0';
    return o;
}

static void draw_chunk_sel(kbit_canvas_t *c, int cx, int y, const char *ch, int pos, int take,
                           int slo, int shi, uint32_t fg, uint32_t sbg, uint32_t sfg) {
    if (shi > slo && slo < pos + take && shi > pos) {
        kbit_draw_text_selected(c, cx, y, ch, (slo > pos ? slo : pos) - pos,
                                (shi < pos + take ? shi : pos + take) - pos, fg, sbg, sfg);
    } else kbit_draw_text(c, cx, y, ch, fg);
}

static void draw_slice_with_sel(kbit_canvas_t *c, int x, int y, const char *s, int len, int slo,
                                int shi, bool pw, uint32_t fg, uint32_t sbg, uint32_t sfg) {
    if (!c || !c->px || !s || len <= 0) return;
    int sc = c->scale, cl = c->clip.x, cr = c->clip.x + c->clip.w;
    if (pw) {
        int tot = utf8_char_count_upto(s, len), adv = KBIT_FONT_W * sc;
        int m0 = utf8_char_count_upto(s, clamp_int(slo, 0, len)), m1 = utf8_char_count_upto(s, clamp_int(shi, 0, len));
        char mask[256];
        for (int pos = 0, cx = x; pos < tot && cx < cr; ) {
            int take = tot - pos < (int)sizeof(mask) ? tot - pos : (int)sizeof(mask) - 1;
            int cw = take * adv;
            if (cx + cw > cl) { memset(mask, '*', (size_t)take); mask[take] = '\0'; draw_chunk_sel(c, cx, y, mask, pos, take, m0, m1, fg, sbg, sfg); }
            cx += cw; pos += take;
        }
        return;
    }
    char chunk[512];
    for (int pos = 0, cx = x; pos < len && cx < cr; ) {
        int take = len - pos;
        if (take >= (int)sizeof(chunk)) {
            take = (int)sizeof(chunk) - 1;
            while (take > 0 && (((unsigned char)s[pos + take] & 0xC0u) == 0x80u)) take--;
            if (take == 0) take = 1;
        }
        int cw = (cx < cl || pos + take < len) ? kbit_font_width_n(s + pos, (size_t)take, sc) : 0;
        if (cx >= cl || cx + cw > cl) {
            memcpy(chunk, s + pos, (size_t)take); chunk[take] = '\0';
            draw_chunk_sel(c, cx, y, chunk, pos, take, slo, shi, fg, sbg, sfg);
        }
        cx += cw; pos += take;
    }
}

static void draw_line_with_ime(kbit_canvas_t *c, int x, int y, int max_rx, const char *src, int len,
                               int cp_in, int slo, int shi, const char *pre, int c0, int c1,
                               uint32_t fg, uint32_t sbg, uint32_t sfg, uint32_t ccol) {
    if (!c || !c->px) return;
    int sc = c->scale, cp = utf8_snap_boundary(src, len, cp_in), cx = x;
    if (cp > 0) {
        bool ps = shi > slo && slo < cp;
        draw_slice_with_sel(c, cx, y, src, cp, ps ? slo : 0, ps ? (shi < cp ? shi : cp) : 0, false, fg, sbg, sfg);
        cx += kbit_font_width_n(src, (size_t)cp, sc);
    }
    if (pre && pre[0]) {
        if (max_rx > cx) kbit_draw_text_styled_clipped(c, cx, y, max_rx - cx, pre, fg, KBIT_TEXT_UNDERLINE);
        int plen = (int)strlen(pre);
        if (c0 >= 0 || c1 >= 0) {
            int ic = clamp_int(c1 >= 0 ? c1 : c0, 0, plen);
            kbit_draw_rect(c, (kbit_rect_t){ cx + kbit_font_x_for_byte_n(pre, (size_t)plen, ic, sc), y, sc * 2, KBIT_FONT_H * sc }, ccol);
        }
        cx += kbit_font_width_n(pre, (size_t)plen, sc);
    }
    if (cp < len) {
        int slen = len - cp; bool ss = shi > slo && shi > cp;
        draw_slice_with_sel(c, cx, y, src + cp, slen, ss ? (slo > cp ? slo - cp : 0) : 0,
                            ss ? (shi - cp > slen ? slen : shi - cp) : 0, false, fg, sbg, sfg);
    }
}

/* ---- Unified Pointer & Keyboard Interaction across all 4 text widgets ---- */

typedef int (*text_xy_fn)(const void *ud, int rx, int ry);

typedef struct {
    const char *nid, *text; char *buf; size_t cap;
    int *len_io, *sy_io, *sx_io; text_slot_t **slot_io;
    kbit_rect_t hit_r, text_r; int layer, v_step, h_step, max_sy, max_sx;
    bool was_f, ml, edit, pw, sel_all_f, blocked, has_v, has_h, h_prop;
    bool *f_io, *out_edited, *out_sel;
    text_xy_fn xy_fn; const void *xy_ud;
} text_ptr_ctx_t;

static void ptr_focus(kbit_ui_t *ui, text_ptr_ctx_t *p, int sx) {
    if (!p->was_f) {
        kbit_ui_set_focus_id(ui, p->nid); *p->f_io = true;
        if (p->sx_io) ui->text_scroll_x = sx;
        if (p->slot_io) ftrack_set(ui, p->nid);
    }
    if (p->slot_io) *p->slot_io = slot_lookup(ui, p->nid, true);
}

static bool text_pointer_interact(kbit_ui_t *ui, text_ptr_ctx_t *p) {
    int len = *p->len_io, sx = p->sx_io ? *p->sx_io : 0, sy = p->sy_io ? *p->sy_io : 0;
    if (!p->blocked && kbit_ui_hit_visible_layer(ui, p->hit_r, p->layer)) {
        ui->cursor = KBIT_CURSOR_TEXT;
        if (ui->mouse_pressed) {
            ptr_focus(ui, p, sx);
            if (p->slot_io) undo_reset_coalesce(*p->slot_io);
            int b = utf8_snap_boundary(p->text, len, p->xy_fn(p->xy_ud, ui->mouse_x - p->text_r.x + sx, ui->mouse_y - p->text_r.y + sy));
            if (ui->click_count >= 2 || (!p->was_f && p->sel_all_f && len > 0)) {
                int lo = 0, hi = len;
                if (ui->click_count >= 3 && p->ml) logical_line_bounds(p->text, len, b, &lo, &hi);
                else if (ui->click_count == 2) word_bounds_at(p->text, len, b, &lo, &hi);
                sel_set(ui, p->nid, lo, hi); ui->caret_pos = hi;
                ui->text_select_all = lo == 0 && hi == len && len > 0; ui->text_dragging = false;
                if (!p->pw) push_primary(ui, p->text, lo, hi);
            } else if ((ui->key_mods & KBIT_MOD_SHIFT) && (p->was_f || sel_owns(ui, p->nid))) {
                int anc = sel_owns(ui, p->nid) ? utf8_snap_boundary(p->text, len, ui->sel_anchor) : utf8_snap_boundary(p->text, len, ui->caret_pos);
                sel_set(ui, p->nid, anc, b); ui->caret_pos = b;
                ui->text_select_all = len > 0 && ((anc == 0 && b == len) || (anc == len && b == 0));
                ui->text_dragging = true;
            } else { sel_collapse(ui, p->nid, b); ui->caret_pos = b; ui->text_dragging = true; }
            if (p->out_sel) *p->out_sel = true;
            ui->wants_redraw = true;
        } else if (p->edit && ui->primary_read_cb && kbit_ui_mouse_pressed(ui, KBIT_BTN_MIDDLE)) {
            ptr_focus(ui, p, sx);
            text_slot_t *sl = p->slot_io ? *p->slot_io : NULL;
            int b = utf8_snap_boundary(p->text, len, p->xy_fn(p->xy_ud, ui->mouse_x - p->text_r.x + sx, ui->mouse_y - p->text_r.y + sy));
            char pbuf[4096], clean[4096]; size_t plen = 0;
            if (ui->primary_read_cb(ui->primary_user, pbuf, sizeof(pbuf), &plen) && plen > 0) {
                size_t clen = sanitize_text(pbuf, plen, clean, sizeof(clean), p->ml);
                if (clen > 0) {
                    undo_before_edit(ui, p->nid, sl, p->buf, len, b, UNDO_OTHER, false, true);
                    int slo = 0, shi = 0;
                    if (sel_get_range(ui, p->nid, p->buf, len, &slo, &shi) && b >= slo && b <= shi) {
                        text_delete_range(p->buf, &len, slo, shi, &ui->caret_pos);
                        if (p->out_edited) *p->out_edited = true;
                    } else ui->caret_pos = b;
                    if (text_insert_utf8(p->buf, p->cap, &len, &ui->caret_pos, clean, clen) && p->out_edited) *p->out_edited = true;
                    *p->len_io = len; undo_reset_coalesce(sl); sel_collapse(ui, p->nid, ui->caret_pos); ui->wants_redraw = true;
                }
            }
        }
    }
    if (ui->text_dragging && !left_drag_held(ui)) {
        bool mine = *p->f_io && sel_owns(ui, p->nid);
        ui->text_dragging = false;
        int slo = 0, shi = 0;
        if (mine && !p->pw && sel_get_range(ui, p->nid, p->text, len, &slo, &shi)) push_primary(ui, p->text, slo, shi);
        return false;
    }
    bool drag = *p->f_io && !p->blocked && ui->text_dragging && sel_owns(ui, p->nid);
    if (drag) {
        if (p->has_v && p->sy_io) {
            if (ui->mouse_y < p->text_r.y) *p->sy_io = clamp_int(*p->sy_io - p->v_step, 0, p->max_sy);
            else if (ui->mouse_y > p->text_r.y + p->text_r.h) *p->sy_io = clamp_int(*p->sy_io + p->v_step, 0, p->max_sy);
            sy = *p->sy_io;
        }
        if (p->has_h && p->sx_io) {
            int dx = 0;
            if (ui->mouse_x < p->text_r.x) dx = -(p->h_prop ? clamp_int((p->text_r.x - ui->mouse_x) / 2, p->h_step, INT_MAX) : p->h_step);
            else if (ui->mouse_x > p->text_r.x + p->text_r.w) dx = p->h_prop ? clamp_int((ui->mouse_x - (p->text_r.x + p->text_r.w)) / 2, p->h_step, INT_MAX) : p->h_step;
            if (dx) { *p->sx_io = clamp_int(*p->sx_io + dx, 0, p->max_sx); ui->text_scroll_x = sx = *p->sx_io; }
        }
        int b = utf8_snap_boundary(p->text, len, p->xy_fn(p->xy_ud, ui->mouse_x - p->text_r.x + sx, ui->mouse_y - p->text_r.y + sy));
        if (b != ui->sel_head && p->out_sel) *p->out_sel = true;
        ui->sel_head = ui->caret_pos = b;
        int slo = 0, shi = 0;
        (void)sel_get_range(ui, p->nid, p->text, len, &slo, &shi);
        ui->text_select_all = slo == 0 && shi == len && len > 0;
        ui->cursor = KBIT_CURSOR_TEXT; ui->wants_redraw = true;
    }
    return drag;
}

typedef struct {
    const char *nid, *text; char *buf; size_t cap;
    int *len_io, *sy_io; text_slot_t *slot; const wrap_cache_t *ce;
    int inner_w, view_h, line_h, max_sy;
    bool ml, edit_keys, ro, pw, scroll_only, wrap;
    bool *f_io, *out_sub, *out_edited, *out_sel, *out_moved;
} text_key_ctx_t;

static void text_handle_key_edit(kbit_ui_t *ui, text_key_ctx_t *k) {
    if (!*k->f_io || !ui->has_key) return;
    int len = *k->len_io, sc = ui->canvas.scale;
    ui->caret_pos = utf8_snap_boundary(k->text, len, ui->caret_pos);

    uint32_t sym = ui->key_sym;
    bool ctrl = (ui->key_mods & KBIT_MOD_CTRL) != 0, alt = (ui->key_mods & KBIT_MOD_ALT) != 0;
    bool shift = (ui->key_mods & KBIT_MOD_SHIFT) != 0;
    int slo = 0, shi = 0;
    bool has_sel = sel_get_range(ui, k->nid, k->text, len, &slo, &shi), consumed = true, moved = false;

    if (k->edit_keys && kbit_ui_is_enter_key(sym)) {
        if (!k->ml) { if (k->out_sub) *k->out_sub = true; }
        else if (!k->ro) {
            undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, UNDO_OTHER, false, true);
            if (has_sel) { text_delete_range(k->buf, &len, slo, shi, &ui->caret_pos); if (k->out_edited) *k->out_edited = true; }
            if (text_insert_utf8(k->buf, k->cap, &len, &ui->caret_pos, "\n", 1) && k->out_edited) *k->out_edited = true;
            undo_reset_coalesce(k->slot); sel_collapse(ui, k->nid, ui->caret_pos); moved = true;
        }
    } else if (sym == KBIT_KEY_ESCAPE) {
        if (k->ml && k->edit_keys && has_sel) sel_collapse(ui, k->nid, ui->caret_pos);
        else {
            ui->focus_id[0] = '\0'; sel_clear_if_owner(ui, k->nid);
            if (k->edit_keys) ftrack_set(ui, "");
            *k->f_io = false;
            if (k->out_sel) *k->out_sel = true;
        }
    } else if (ctrl && (sym == 'a' || sym == 'A')) {
        sel_set(ui, k->nid, 0, len); ui->caret_pos = len; ui->text_select_all = len > 0;
        if (!k->pw && len > 0) push_primary(ui, k->text, 0, len);
        undo_reset_coalesce(k->slot);
        if (k->out_sel) *k->out_sel = true;
    } else if (ctrl && (sym == 'c' || sym == 'C')) {
        if (!k->pw && ui->clip_write_cb && len > 0) {
            if (has_sel) { (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, k->text, slo, shi); push_primary(ui, k->text, slo, shi); }
            else (void)ui->clip_write_cb(ui->clip_user, k->text);
            if (k->out_sel) *k->out_sel = true;
        }
    } else if (k->edit_keys && ctrl && (sym == 'z' || sym == 'Z' || sym == 'y' || sym == 'Y')) {
        if (!k->ro && undo_apply(ui, k->nid, k->slot, k->buf, k->cap, &len, &ui->caret_pos, (sym == 'y' || sym == 'Y') || shift)) {
            sel_collapse(ui, k->nid, ui->caret_pos); if (k->out_edited) *k->out_edited = true; moved = true;
        }
    } else if (k->edit_keys && ctrl && (sym == 'x' || sym == 'X')) {
        if (!k->ro && !k->pw && has_sel) {
            undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, UNDO_OTHER, false, true);
            if (ui->clip_write_cb) (void)copy_slice_to_cb(ui->clip_write_cb, ui->clip_user, k->buf, slo, shi);
            text_delete_range(k->buf, &len, slo, shi, &ui->caret_pos);
            sel_collapse(ui, k->nid, ui->caret_pos); undo_reset_coalesce(k->slot);
            if (k->out_edited) *k->out_edited = true;
            moved = true;
        }
    } else if (k->edit_keys && ctrl && (sym == 'v' || sym == 'V')) {
        if (!k->ro && ui->clip_read_cb) {
            char clip[4096], clean[4096]; size_t clen = 0;
            if (ui->clip_read_cb(ui->clip_user, clip, sizeof(clip), &clen) && clen > 0) {
                size_t o = sanitize_text(clip, clen, clean, sizeof(clean), k->ml);
                if (has_sel || o > 0) undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, UNDO_OTHER, false, true);
                if (has_sel) { text_delete_range(k->buf, &len, slo, shi, &ui->caret_pos); if (k->out_edited) *k->out_edited = true; }
                if (text_insert_utf8(k->buf, k->cap, &len, &ui->caret_pos, clean, o) && k->out_edited) *k->out_edited = true;
                undo_reset_coalesce(k->slot); sel_collapse(ui, k->nid, ui->caret_pos); moved = true;
            }
        }
    } else if (k->edit_keys && ctrl && (sym == 'u' || sym == 'U' || sym == 'w' || sym == 'W')) {
        if (!k->ro) {
            int dlo = -1, dhi = -1;
            if (has_sel) { dlo = slo; dhi = shi; }
            else if (ui->caret_pos > 0) {
                dhi = ui->caret_pos;
                if (sym == 'w' || sym == 'W') dlo = kbit_ui_utf8_prev_word(k->buf, ui->caret_pos);
                else if (k->ml) { int lhi = 0; logical_line_bounds(k->buf, len, ui->caret_pos, &dlo, &lhi); }
                else dlo = 0;
            }
            if (dhi > dlo && dlo >= 0) {
                undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, UNDO_OTHER, false, true);
                text_delete_range(k->buf, &len, dlo, dhi, &ui->caret_pos);
                if (k->out_edited) *k->out_edited = true;
            }
            undo_reset_coalesce(k->slot); sel_collapse(ui, k->nid, ui->caret_pos); moved = true;
        }
    } else if (k->scroll_only && k->sy_io && k->max_sy > 0 &&
               (sym == KBIT_KEY_UP || sym == KBIT_KEY_DOWN || sym == KBIT_KEY_PAGE_UP ||
                sym == KBIT_KEY_PAGE_DOWN || sym == KBIT_KEY_HOME || sym == KBIT_KEY_END)) {
        int64_t pg = k->view_h > k->line_h ? k->view_h - k->line_h : k->line_h, sp = *k->sy_io;
        if (sym == KBIT_KEY_UP) sp -= k->line_h; else if (sym == KBIT_KEY_DOWN) sp += k->line_h;
        else if (sym == KBIT_KEY_PAGE_UP) sp -= pg; else if (sym == KBIT_KEY_PAGE_DOWN) sp += pg;
        else sp = sym == KBIT_KEY_HOME ? 0 : k->max_sy;
        *k->sy_io = i64_to_int_pos(clamp_i64(sp, 0, k->max_sy));
    } else if (!k->scroll_only &&
               ((k->edit_keys && (sym == KBIT_KEY_LEFT || sym == KBIT_KEY_RIGHT || sym == KBIT_KEY_HOME || sym == KBIT_KEY_END ||
                                  (k->ml && (sym == KBIT_KEY_UP || sym == KBIT_KEY_DOWN || sym == KBIT_KEY_PAGE_UP || sym == KBIT_KEY_PAGE_DOWN)))) ||
                (!k->edit_keys && shift && (sym == KBIT_KEY_LEFT || sym == KBIT_KEY_RIGHT || sym == KBIT_KEY_HOME || sym == KBIT_KEY_END)))) {
        int oc = ui->caret_pos, np = oc;
        int pg = (k->line_h > 0 && k->view_h > k->line_h) ? k->view_h / k->line_h : 1;
        if (sym == KBIT_KEY_LEFT) np = (!shift && !ctrl && has_sel) ? slo : (ctrl ? kbit_ui_utf8_prev_word(k->text, oc) : kbit_ui_utf8_prev_byte(k->text, oc));
        else if (sym == KBIT_KEY_RIGHT) np = (!shift && !ctrl && has_sel) ? shi : (ctrl ? kbit_ui_utf8_next_word(k->text, len, oc) : kbit_ui_utf8_next_byte(k->text, len, oc));
        else if (sym == KBIT_KEY_UP) np = ml_move_vertical(k->ce, k->text, (size_t)len, k->inner_w, sc, k->wrap, oc, -1);
        else if (sym == KBIT_KEY_DOWN) np = ml_move_vertical(k->ce, k->text, (size_t)len, k->inner_w, sc, k->wrap, oc, 1);
        else if (sym == KBIT_KEY_PAGE_UP) np = ml_move_vertical(k->ce, k->text, (size_t)len, k->inner_w, sc, k->wrap, oc, -pg);
        else if (sym == KBIT_KEY_PAGE_DOWN) np = ml_move_vertical(k->ce, k->text, (size_t)len, k->inner_w, sc, k->wrap, oc, pg);
        else if (sym == KBIT_KEY_HOME) { if (!k->ml || ctrl) np = 0; else ml_pos_info(k->ce, k->text, (size_t)len, k->inner_w, sc, k->wrap, oc, NULL, NULL, &np, NULL); }
        else { if (!k->ml || ctrl) np = len; else ml_pos_info(k->ce, k->text, (size_t)len, k->inner_w, sc, k->wrap, oc, NULL, NULL, NULL, &np); }
        np = utf8_snap_boundary(k->text, len, np);
        if (shift) {
            int anc = sel_owns(ui, k->nid) ? utf8_snap_boundary(k->text, len, ui->sel_anchor) : oc;
            sel_set(ui, k->nid, anc, np);
            int nlo = 0, nhi = 0;
            if (!k->pw && sel_get_range(ui, k->nid, k->text, len, &nlo, &nhi)) push_primary(ui, k->text, nlo, nhi);
            ui->text_select_all = nlo == 0 && nhi == len && len > 0;
        } else sel_collapse(ui, k->nid, np);
        ui->caret_pos = np; undo_reset_coalesce(k->slot);
        if (k->out_sel) *k->out_sel = true;
        moved = true;
    } else if (k->edit_keys && (sym == KBIT_KEY_BACKSPACE || sym == KBIT_KEY_DELETE)) {
        if (!k->ro) {
            bool bs = (sym == KBIT_KEY_BACKSPACE);
            if (has_sel) {
                undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, UNDO_OTHER, false, true);
                text_delete_range(k->buf, &len, slo, shi, &ui->caret_pos); undo_reset_coalesce(k->slot);
                if (k->out_edited) *k->out_edited = true;
            } else if ((bs && ui->caret_pos > 0) || (!bs && ui->caret_pos < len)) {
                undo_kind_t uk = bs ? UNDO_BS : UNDO_DEL;
                undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, uk, false, false);
                if (bs) text_delete_range(k->buf, &len, kbit_ui_utf8_prev_byte(k->buf, ui->caret_pos), ui->caret_pos, &ui->caret_pos);
                else text_delete_range(k->buf, &len, ui->caret_pos, kbit_ui_utf8_next_byte(k->buf, len, ui->caret_pos), &ui->caret_pos);
                undo_after_edit(k->slot, ui->now_ms, uk, ui->caret_pos, len, false);
                if (k->out_edited) *k->out_edited = true;
            }
            sel_collapse(ui, k->nid, ui->caret_pos); moved = true;
        }
    } else if (k->edit_keys && ui->key_utf8[0] && !ctrl && !alt) {
        char clean[64];
        size_t clen = sanitize_text(ui->key_utf8, strlen(ui->key_utf8), clean, sizeof(clean), k->ml);
        if (clen > 0) {
            if (!k->ro) {
                bool sp = clen == 1 && isspace((unsigned char)clean[0]), one = utf8_char_count_upto(clean, (int)clen) == 1;
                undo_kind_t uk = (!has_sel && one) ? UNDO_INS : UNDO_OTHER;
                undo_before_edit(ui, k->nid, k->slot, k->buf, len, ui->caret_pos, uk, sp, has_sel || !one);
                if (has_sel) { text_delete_range(k->buf, &len, slo, shi, &ui->caret_pos); if (k->out_edited) *k->out_edited = true; }
                if (text_insert_utf8(k->buf, k->cap, &len, &ui->caret_pos, clean, clen) && k->out_edited) *k->out_edited = true;
                if (uk == UNDO_INS) undo_after_edit(k->slot, ui->now_ms, uk, ui->caret_pos, len, sp);
                else undo_reset_coalesce(k->slot);
                sel_collapse(ui, k->nid, ui->caret_pos); moved = true;
            }
        } else consumed = false;
    } else consumed = false;

    *k->len_io = len;
    if (moved && k->out_moved) *k->out_moved = true;
    if (consumed) { ui->has_key = false; ui->key_consumed = true; }
}

/* ---- Adapter callbacks & shared multiline drawing / scrollbar helpers ---- */

typedef struct { const char *s; int len, sc; bool pw; } sl_xy_t;
static int sl_xy_to_byte(const void *ud, int rx, int ry) {
    (void)ry; const sl_xy_t *a = ud; return text_byte_for_x(a->s, a->len, rx, a->sc, a->pw);
}

typedef struct { const wrap_cache_t *ce; const char *s; size_t len; int iw, sc, lh; bool wrap, tail; } ml_xy_t;
static int ml_xy_to_byte(const void *ud, int rx, int ry) {
    const ml_xy_t *a = ud;
    return ry < 0 ? 0 : ml_byte_at_line_x(a->ce, a->s, a->len, a->iw, a->sc, a->wrap, a->tail, ry / (a->lh > 0 ? a->lh : 1), rx);
}

static bool text_sb_drive(kbit_ui_t *ui, const char *nid, const char *suf, kbit_rect_t trk, bool horiz,
                          bool active, int64_t total, int64_t view, int64_t *scroll_io, int layer,
                          char out_id[KBIT_UI_ID_MAX], bool *hov, bool *drag) {
    out_id[0] = '\0'; *hov = *drag = false;
    if (!active && !ui->scroll_drag_id[0]) return false;
    snprintf(out_id, KBIT_UI_ID_MAX, "%.58s%s", nid ? nid : "", suf);
    bool chg = kbit_ui_scrollbar_interact(ui, out_id, trk, horiz, active ? total : 0, view, scroll_io, layer);
    *drag = ui->scroll_drag_id[0] && strcmp(ui->scroll_drag_id, out_id) == 0;
    *hov = active && kbit_ui_hit_visible_layer(ui, trk, layer);
    return chg;
}

static void ml_draw_widget(kbit_ui_t *ui, const char *nid, const char *s, int len, const char *ph,
                           kbit_rect_t r, const ml_layout_t *m, int lh, int sy, int sx, int cl, int cx,
                           bool foc, bool ro, bool wrap, bool tail, bool ime, bool caret,
                           uint32_t bg, uint32_t bdr_u, const char *sb_id, const char *hsb_id, int64_t htot, int layer) {
    if (!ui->canvas.px) return;
    int sc = ui->canvas.scale;
    kbit_draw_rect(&ui->canvas, r, bg);
    kbit_draw_rect_outline(&ui->canvas, r, foc ? ui->theme.input_focus : bdr_u, sc);
    if (foc) kbit_draw_focus_ring(&ui->canvas, r, ui->theme.input_focus);

    kbit_rect_t pclip = kbit_canvas_clip(&ui->canvas, m->text_rect);
    if (len == 0 && !ime && ph && *ph && !foc) {
        kbit_draw_text_clipped(&ui->canvas, m->text_rect.x, m->text_rect.y, m->inner_w, ph, ui->theme.text_dim);
    } else if (tail || (len > 0 && m->inner_w >= KBIT_FONT_W * sc)) {
        int slo = 0, shi = 0;
        bool has_sel = (!caret || foc) && sel_get_range(ui, nid, s, len, &slo, &shi);
        int cur = 0; size_t off = 0; bool dt = false;
        wcache_seek_line(m->ce, (sy > 0 && lh > 0) ? sy / lh : 0, &cur, &off);
        while (cur < 1000000) {
            size_t ls = 0, vl = 0;
            if (!ml_next_line(s, (size_t)len, m->inner_w, sc, wrap, tail, &off, &ls, &vl, &dt)) break;
            int y = m->text_rect.y + cur * lh - sy;
            if (y >= m->text_rect.y + m->text_rect.h) break;
            if (y + lh > m->text_rect.y) {
                int l_s = (int)ls, l_e = l_s + (int)vl;
                int l0 = (has_sel && slo < l_e && shi > l_s) ? ((slo > l_s ? slo : l_s) - l_s) : 0;
                int l1 = (has_sel && slo < l_e && shi > l_s) ? ((shi < l_e ? shi : l_e) - l_s) : 0;
                if (ime && cur == cl) {
                    draw_line_with_ime(&ui->canvas, m->text_rect.x - sx, y, m->text_rect.x + m->text_rect.w,
                                       s + ls, (int)vl, clamp_int(ui->caret_pos - l_s, 0, (int)vl), l0, l1,
                                       ui->ime_preedit, ui->ime_preedit_c0, ui->ime_preedit_c1,
                                       ui->theme.text_pri, ui->theme.pill_act_bg, ui->theme.pill_act_fg, ui->theme.accent);
                } else if (vl > 0) {
                    draw_slice_with_sel(&ui->canvas, m->text_rect.x - sx, y, s + ls, (int)vl, l0, l1, false,
                                        ui->theme.text_pri, ui->theme.pill_act_bg, ui->theme.pill_act_fg);
                }
                if (caret && foc && !ime && cur == cl) {
                    kbit_draw_rect(&ui->canvas, (kbit_rect_t){ m->text_rect.x + cx - sx, y, ro ? sc : sc * 2, KBIT_FONT_H * sc },
                                   ro ? ui->theme.text_sec : ui->theme.accent);
                }
            }
            cur++;
        }
    }
    kbit_canvas_unclip(&ui->canvas, pclip);
    if (m->has_sb) kbit_ui_scrollbar_draw(ui, sb_id, m->sbl.vtrack, false, m->total_h, m->view_h, sy, layer);
    if (m->has_hsb) kbit_ui_scrollbar_draw(ui, hsb_id, m->sbl.htrack, true, htot, m->inner_w, sx, layer);
    if (m->has_sb && m->has_hsb) {
        kbit_draw_rect(&ui->canvas, (kbit_rect_t){ r.x + r.w - m->sbl.sb_thick, r.y + r.h - m->sbl.sb_thick,
                                                   m->sbl.sb_thick, m->sbl.sb_thick }, ui->theme.scroll_trk);
    }
}

/* ---- kbit_text_input_ex & kbit_text_input ---- */

bool kbit_text_input_ex(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                        int width_log, const kbit_text_input_opts_t *opts) {
    bool *out_sub = opts ? opts->out_submitted : NULL;
    if (out_sub) *out_sub = false;
    if (!ui || !buf || cap < 2) return false;

    const char *ph = opts ? opts->placeholder : NULL, *pre = opts ? opts->prefix : NULL;
    const char *lsuf = opts ? opts->locked_suffix : NULL;
    bool sel_af = opts && opts->select_all_on_focus, pw = opts && opts->password;
    bool ro = opts && opts->read_only, af = opts && opts->auto_focus;

    int sc = ui->canvas.scale, layer = ui_layer(ui), px = kbit_ui_sc_px(ui, 8), py = kbit_ui_sc_px(ui, 4);
    kbit_rect_t r = kbit_alloc_rect(ui, width_log > 0 ? kbit_ui_sc_px(ui, width_log) : 0, KBIT_FONT_H * sc + py * 2);
    int idx = kbit_ui_add_node(ui, id, ph ? ph : "", KBIT_W_TEXT_INPUT, r, true);
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";
    bool hov = kbit_ui_hit_visible_layer(ui, r, layer), was_f = false, foc = false, edited = false;

    int len = (int)strnlen(buf, cap - 1); buf[len] = '\0';
    text_slot_t *slot = NULL;
    text_sync_focus(ui, nid, buf, len, af, sel_af, true, &was_f, &foc, &slot);

    int pre_w = (pre && *pre) ? clamp_int(kbit_font_text_width(pre, sc) + kbit_ui_sc_px(ui, 6), 0, r.w / 3) : 0;
    int suf_w = (lsuf && *lsuf) ? clamp_int(kbit_font_text_width(lsuf, sc) + kbit_ui_sc_px(ui, 12), 0, r.w / 2) : 0;
    int iw = r.w - px * 2 - pre_w - (suf_w > 0 ? suf_w + sc : 0);
    kbit_rect_t inner = { r.x + px + pre_w, r.y + py, iw > 0 ? iw : 0, r.h - py * 2 };

    int mg = sc * 4, fw0 = text_total_w(buf, len, sc, pw);
    int ptr_sx = was_f ? ui->text_scroll_x : (slot ? slot->scroll_x : 0);
    sl_xy_t xy_a = { buf, len, sc, pw };
    text_ptr_ctx_t pctx = {
        .nid = nid, .buf = buf, .text = buf, .cap = cap, .len_io = &len, .slot_io = &slot,
        .hit_r = r, .text_r = inner, .layer = layer, .was_f = was_f, .f_io = &foc,
        .edit = !ro, .pw = pw, .sel_all_f = sel_af, .has_h = true, .h_step = sc * 4, .h_prop = true,
        .max_sx = (inner.w > mg && fw0 > inner.w - mg) ? fw0 - (inner.w - mg) : 0,
        .sx_io = &ptr_sx, .xy_fn = sl_xy_to_byte, .xy_ud = &xy_a, .out_edited = &edited
    };
    bool is_drag = text_pointer_interact(ui, &pctx);

    if (foc) {
        if (!slot) slot = slot_lookup(ui, nid, true);
        text_key_ctx_t kctx = {
            .nid = nid, .buf = buf, .text = buf, .cap = cap, .len_io = &len, .slot = slot,
            .f_io = &foc, .edit_keys = true, .ro = ro, .pw = pw, .out_sub = out_sub, .out_edited = &edited
        };
        text_handle_key_edit(ui, &kctx);
    }

    bool ime = foc && !ro && !pw && ui->ime_preedit[0] != '\0';
    int ime_w = ime ? kbit_font_text_width(ui->ime_preedit, sc) : 0, sx = 0, cpx = 0;
    if (foc) {
        ui->caret_pos = utf8_snap_boundary(buf, len, ui->caret_pos);
        cpx = text_x_for_byte(buf, len, ui->caret_pos, sc, pw);
        int fw = text_total_w(buf, len, sc, pw) + ime_w;
        int ms = (inner.w > mg && fw > inner.w - mg) ? fw - (inner.w - mg) : 0;
        sx = clamp_int(ui->text_scroll_x, 0, ms);
        if (!is_drag && inner.w > mg) {
            if (cpx + ime_w - sx > inner.w - mg) sx = cpx + ime_w - (inner.w - mg);
            else if (cpx < sx) sx = cpx;
        }
        ui->text_scroll_x = sx = clamp_int(sx, 0, ms);
        if (!slot) slot = slot_lookup(ui, nid, true);
        slot_save(slot, ui, nid, buf, len, sx);
        if (!ro && !pw) kbit_ui_set_ime_rect(ui, (kbit_rect_t){ inner.x + cpx - sx, inner.y, sc * 2, KBIT_FONT_H * sc });
    } else if (slot) {
        int fw = text_total_w(buf, len, sc, pw);
        sx = clamp_int(slot->scroll_x, 0, (inner.w > mg && fw > inner.w - mg) ? fw - (inner.w - mg) : 0);
    }

    if (ui->canvas.px) {
        kbit_draw_rect(&ui->canvas, r, ui->theme.input_bg);
        kbit_draw_rect_outline(&ui->canvas, r, foc ? ui->theme.input_focus : ui->theme.input_bdr, sc);
        if (foc) kbit_draw_focus_ring(&ui->canvas, r, ui->theme.input_focus);
        if (pre && *pre && pre_w > 0) kbit_draw_text_clipped(&ui->canvas, r.x + px, inner.y, pre_w, pre, ui->theme.text_sec);
        if (lsuf && *lsuf && suf_w > 0) {
            kbit_rect_t pill = { r.x + r.w - suf_w - sc, r.y + sc, suf_w, r.h - sc * 2 };
            kbit_draw_rect(&ui->canvas, pill, ui->theme.pill_bg);
            kbit_draw_vline(&ui->canvas, pill.x, pill.y, pill.h, ui->theme.hairline, sc);
            if (pill.w > kbit_ui_sc_px(ui, 12)) {
                kbit_draw_text_clipped(&ui->canvas, pill.x + kbit_ui_sc_px(ui, 6), inner.y,
                                       pill.w - kbit_ui_sc_px(ui, 12), lsuf, ui->theme.text_dim);
            }
        }
        kbit_rect_t pclip = kbit_canvas_clip(&ui->canvas, inner);
        int slo = 0, shi = 0; bool hs = foc && sel_get_range(ui, nid, buf, len, &slo, &shi);
        if (len == 0 && !ime && ph && *ph && !foc) {
            kbit_draw_text_clipped(&ui->canvas, inner.x, inner.y, inner.w, ph, ui->theme.text_dim);
        } else if (ime) {
            draw_line_with_ime(&ui->canvas, inner.x - sx, inner.y, inner.x + inner.w, buf, len, ui->caret_pos,
                               hs ? slo : 0, hs ? shi : 0, ui->ime_preedit, ui->ime_preedit_c0, ui->ime_preedit_c1,
                               ui->theme.text_pri, ui->theme.pill_act_bg, ui->theme.pill_act_fg, ui->theme.accent);
        } else {
            draw_slice_with_sel(&ui->canvas, inner.x - sx, inner.y, buf, len, hs ? slo : 0, hs ? shi : 0, pw,
                                ui->theme.text_pri, ui->theme.pill_act_bg, ui->theme.pill_act_fg);
            if (foc) kbit_draw_rect(&ui->canvas, (kbit_rect_t){ inner.x + cpx - sx, inner.y, ro ? sc : sc * 2, KBIT_FONT_H * sc },
                                    ro ? ui->theme.text_sec : ui->theme.accent);
        }
        kbit_canvas_unclip(&ui->canvas, pclip);
    }

    if (idx >= 0) {
        ui->nodes[idx].hovered = hov; ui->nodes[idx].focused = foc; ui->nodes[idx].disabled = ro;
        if (pw) ui->nodes[idx].value[0] = '\0'; else kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), buf);
    }
    return edited;
}

bool kbit_text_input(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                     const char *placeholder, int width_log, bool *out_submitted) {
    kbit_text_input_opts_t opts = { .placeholder = placeholder, .out_submitted = out_submitted };
    return kbit_text_input_ex(ui, id, buf, cap, width_log, &opts);
}

/* ---- kbit_label_selectable ---- */

bool kbit_label_selectable(kbit_ui_t *ui, const char *id, const char *text, uint32_t color) {
    if (!ui) return false;
    const char *s = text ? text : "";
    int len = (int)strlen(s), sc = ui->canvas.scale, layer = ui_layer(ui);
    kbit_layout_t *lay = kbit_ui_cur_layout(ui);
    int w = (lay && lay->dir == 1) ? clamp_int(kbit_font_width_n(s, (size_t)len, sc), sc * 4, INT_MAX) : 0;
    kbit_rect_t r = kbit_alloc_rect(ui, w, KBIT_FONT_H * sc);
    int idx = kbit_ui_add_node(ui, id, s, KBIT_W_LABEL, r, true);
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";
    bool hov = kbit_ui_hit_visible_layer(ui, r, layer), was_f = kbit_ui_is_focused(ui, nid), foc = was_f, chg = false;

    sl_xy_t xy_a = { s, len, sc, false };
    text_ptr_ctx_t pctx = { .nid = nid, .text = s, .len_io = &len, .hit_r = r, .text_r = r, .layer = layer,
                            .was_f = was_f, .f_io = &foc, .xy_fn = sl_xy_to_byte, .xy_ud = &xy_a, .out_sel = &chg };
    (void)text_pointer_interact(ui, &pctx);
    text_key_ctx_t kctx = { .nid = nid, .text = s, .len_io = &len, .f_io = &foc, .ro = true, .out_sel = &chg };
    text_handle_key_edit(ui, &kctx);

    if (ui->canvas.px) {
        int slo = 0, shi = 0; uint32_t fg = color ? color : ui->theme.text_pri;
        kbit_rect_t pclip = kbit_canvas_clip(&ui->canvas, r);
        if (sel_get_range(ui, nid, s, len, &slo, &shi)) draw_slice_with_sel(&ui->canvas, r.x, r.y, s, len, slo, shi, false, fg, ui->theme.pill_act_bg, ui->theme.pill_act_fg);
        else kbit_draw_text_clipped(&ui->canvas, r.x, r.y, r.w, s, fg);
        kbit_canvas_unclip(&ui->canvas, pclip);
    }
    if (idx >= 0) { ui->nodes[idx].hovered = hov; ui->nodes[idx].focused = foc; }
    return chg;
}

/* ---- kbit_text_view (wrapped, scrollable, selectable, cache-accelerated) ---- */

bool kbit_text_view(kbit_ui_t *ui, const char *id, const char *text, int h_px, int *scroll_px) {
    if (!ui) return false;
    const char *s = text ? text : "";
    size_t slen = strlen(s); int len = slen > (size_t)INT_MAX ? INT_MAX : (int)slen;
    int sc = ui->canvas.scale, layer = ui_layer(ui), lh = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 2);
    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);
    int idx = kbit_ui_add_node(ui, id, "", KBIT_W_TEXT_VIEW, r, true);
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";

    ml_layout_t m = ml_compute_layout(ui, kbit_ui_fnv1a(nid), s, (size_t)len, hash_bytes64(s, (size_t)len),
                                      r, kbit_ui_sc_px(ui, 8), kbit_ui_sc_px(ui, 6), lh, true, false, false);
    int lscr = 0, *sp = scroll_px ? scroll_px : &lscr;
    int64_t sp64 = clamp_i64(*sp, 0, m.max_scroll);
    char sb_id[KBIT_UI_ID_MAX]; bool sb_h = false, sb_d = false;
    (void)text_sb_drive(ui, nid, "#sb", m.sbl.vtrack, false, m.has_sb, m.total_h, m.view_h, &sp64, layer, sb_id, &sb_h, &sb_d);
    if (m.has_sb && !sb_d) (void)kbit_ui_apply_wheel(ui, r, false, (double)lh * 2.0, m.max_scroll, &sp64, layer);
    *sp = i64_to_int_pos(clamp_i64(sp64, 0, m.max_scroll));

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer), was_f = kbit_ui_is_focused(ui, nid), foc = was_f, chg = false;
    ml_xy_t xy_a = { m.ce, s, (size_t)len, m.inner_w, sc, lh, true, false };
    text_ptr_ctx_t pctx = { .nid = nid, .text = s, .len_io = &len, .hit_r = m.sbl.view, .text_r = m.text_rect,
                            .layer = layer, .was_f = was_f, .f_io = &foc, .ml = true, .blocked = sb_h || sb_d,
                            .has_v = m.has_sb, .v_step = lh, .max_sy = (int)m.max_scroll, .sy_io = sp,
                            .xy_fn = ml_xy_to_byte, .xy_ud = &xy_a, .out_sel = &chg };
    (void)text_pointer_interact(ui, &pctx);
    text_key_ctx_t kctx = { .nid = nid, .text = s, .len_io = &len, .f_io = &foc, .ml = true, .ro = true,
                            .scroll_only = true, .view_h = m.view_h, .line_h = lh, .max_sy = (int)m.max_scroll,
                            .sy_io = sp, .out_sel = &chg };
    text_handle_key_edit(ui, &kctx);

    ml_draw_widget(ui, nid, s, len, NULL, r, &m, lh, *sp, 0, 0, 0, foc, true, true, false, false, false,
                   ui->theme.panel_bg, ui->theme.hairline, sb_id, "", 0, layer);
    if (idx >= 0) { ui->nodes[idx].hovered = hov; ui->nodes[idx].focused = foc; }
    return chg;
}

/* ---- kbit_text_area (multiline editor, cache-accelerated, zero-malloc) ---- */

bool kbit_text_area(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                    int h_px, int *scroll_px, const kbit_text_area_opts_t *opts) {
    if (!ui || !buf || cap < 2) return false;
    const char *ph = opts ? opts->placeholder : NULL;
    bool ro = opts && opts->read_only, af = opts && opts->auto_focus, wrap = opts ? opts->word_wrap : true;
    int sc = ui->canvas.scale, layer = ui_layer(ui), px = kbit_ui_sc_px(ui, 8), py = kbit_ui_sc_px(ui, 6);
    int lh = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 2);

    kbit_rect_t r = kbit_alloc_rect(ui, 0, h_px);
    int idx = kbit_ui_add_node(ui, id, ph ? ph : "", KBIT_W_TEXT_AREA, r, true);
    const char *nid = idx >= 0 ? ui->nodes[idx].id : "";
    int len = (int)strnlen(buf, cap - 1); buf[len] = '\0';

    bool hov = kbit_ui_hit_visible_layer(ui, r, layer), was_f = false, foc = false, edited = false;
    text_slot_t *slot = NULL;
    text_sync_focus(ui, nid, buf, len, af, false, !wrap, &was_f, &foc, &slot);

    uint32_t id_h = kbit_ui_fnv1a(nid);
    ml_layout_t m = ml_compute_layout(ui, id_h, buf, (size_t)len, hash_bytes64(buf, (size_t)len),
                                      r, px, py, lh, wrap, true, true);
    int lscr = 0, *sp = scroll_px ? scroll_px : &lscr;
    int64_t sp64 = clamp_i64(*sp, 0, m.max_scroll);
    int sx = wrap ? 0 : clamp_int(foc ? ui->text_scroll_x : (slot ? slot->scroll_x : 0), 0, m.max_scroll_x);
    int64_t sx64 = sx, htot = (int64_t)m.max_scroll_x + m.inner_w;

    char sb_id[KBIT_UI_ID_MAX], hsb_id[KBIT_UI_ID_MAX];
    bool sb_h = false, sb_d = false, hsb_h = false, hsb_d = false;
    (void)text_sb_drive(ui, nid, "#sb", m.sbl.vtrack, false, m.has_sb, m.total_h, m.view_h, &sp64, layer, sb_id, &sb_h, &sb_d);
    bool sx_chg = text_sb_drive(ui, nid, "#hsb", m.sbl.htrack, true, m.has_hsb, htot, m.inner_w, &sx64, layer, hsb_id, &hsb_h, &hsb_d);
    if (!sb_d && !hsb_d) {
        if (m.has_sb) (void)kbit_ui_apply_wheel(ui, r, false, (double)lh * 2.0, m.max_scroll, &sp64, layer);
        if (m.has_hsb && kbit_ui_apply_wheel(ui, r, true, (double)kbit_ui_sc_px(ui, 24) * 1.5, m.max_scroll_x, &sx64, layer)) sx_chg = true;
    }
    *sp = i64_to_int_pos(clamp_i64(sp64, 0, m.max_scroll));
    sx = wrap ? 0 : i64_to_int_pos(clamp_i64(sx64, 0, m.max_scroll_x));
    if (sx_chg) { if (foc) ui->text_scroll_x = sx; if (!slot) slot = slot_lookup(ui, nid, true); if (slot) slot->scroll_x = sx; }

    ml_xy_t xy_a = { m.ce, buf, (size_t)len, m.inner_w, sc, lh, wrap, true };
    text_ptr_ctx_t pctx = {
        .nid = nid, .buf = buf, .text = buf, .cap = cap, .len_io = &len, .slot_io = &slot,
        .hit_r = m.sbl.view, .text_r = m.text_rect, .layer = layer, .was_f = was_f, .f_io = &foc,
        .ml = true, .edit = !ro, .blocked = sb_h || sb_d || hsb_h || hsb_d,
        .has_v = m.has_sb, .has_h = !wrap, .v_step = lh, .h_step = sc * 8,
        .max_sy = (int)m.max_scroll, .max_sx = m.max_scroll_x, .sy_io = sp, .sx_io = &sx,
        .xy_fn = ml_xy_to_byte, .xy_ud = &xy_a, .out_edited = &edited
    };
    (void)text_pointer_interact(ui, &pctx);

    bool moved = false;
    if (foc) {
        if (!slot) slot = slot_lookup(ui, nid, true);
        text_key_ctx_t kctx = {
            .nid = nid, .buf = buf, .text = buf, .cap = cap, .len_io = &len, .slot = slot,
            .f_io = &foc, .ml = true, .edit_keys = true, .ro = ro, .wrap = wrap, .ce = m.ce,
            .inner_w = m.inner_w, .view_h = m.view_h, .line_h = lh, .out_edited = &edited, .out_moved = &moved
        };
        text_handle_key_edit(ui, &kctx);
    }
    if (edited) {
        m = ml_compute_layout(ui, id_h, buf, (size_t)len, hash_bytes64(buf, (size_t)len), r, px, py, lh, wrap, true, true);
        htot = (int64_t)m.max_scroll_x + m.inner_w;
        if (m.has_sb && !sb_id[0]) snprintf(sb_id, sizeof(sb_id), "%.58s#sb", nid);
        if (m.has_hsb && !hsb_id[0]) snprintf(hsb_id, sizeof(hsb_id), "%.58s#hsb", nid);
    }

    bool ime = foc && !ro && ui->ime_preedit[0] != '\0';
    int ime_w = ime ? kbit_font_text_width(ui->ime_preedit, sc) : 0, cl = 0, cx = 0, mg = sc * 4;
    if (foc) {
        ui->caret_pos = utf8_snap_boundary(buf, len, ui->caret_pos);
        ml_pos_info(m.ce, buf, (size_t)len, m.inner_w, sc, wrap, ui->caret_pos, &cl, &cx, NULL, NULL);
        if (moved || edited) {
            int64_t top = (int64_t)cl * lh, bot = top + lh, sy64 = *sp;
            if (top < sy64) sy64 = top; else if (bot > sy64 + m.view_h) sy64 = bot - m.view_h;
            *sp = i64_to_int_pos(clamp_i64(sy64, 0, m.max_scroll));
            if (!wrap && m.inner_w > mg) {
                if (cx + ime_w - sx > m.inner_w - mg) sx = cx + ime_w - (m.inner_w - mg);
                else if (cx < sx) sx = cx;
            }
        }
        *sp = clamp_int(*sp, 0, (int)m.max_scroll);
        ui->text_scroll_x = sx = wrap ? 0 : clamp_int(sx, 0, m.max_scroll_x);
        if (!slot) slot = slot_lookup(ui, nid, true);
        slot_save(slot, ui, nid, buf, len, sx);
        if (!ro) kbit_ui_set_ime_rect(ui, (kbit_rect_t){ m.text_rect.x + cx - sx, m.text_rect.y + cl * lh - *sp, sc * 2, KBIT_FONT_H * sc });
    }

    ml_draw_widget(ui, nid, buf, len, ph, r, &m, lh, *sp, sx, cl, cx, foc, ro, wrap, true, ime, true,
                   ui->theme.input_bg, ui->theme.input_bdr, sb_id, hsb_id, htot, layer);
    if (idx >= 0) {
        ui->nodes[idx].hovered = hov; ui->nodes[idx].focused = foc; ui->nodes[idx].disabled = ro;
        kbit_ui_copy_str(ui->nodes[idx].value, sizeof(ui->nodes[idx].value), buf);
    }
    return edited;
}
