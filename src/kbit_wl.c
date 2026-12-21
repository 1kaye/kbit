#include "kbit_wl.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/input-event-codes.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

#include <wayland-client.h>
#include <wayland-cursor.h>
#include <xkbcommon/xkbcommon.h>

#include "cursor-shape-v1-client-protocol.h"
#include "fractional-scale-v1-client-protocol.h"
#include "primary-selection-unstable-v1-client-protocol.h"
#include "tablet-unstable-v2-client-protocol.h"
#include "text-input-unstable-v3-client-protocol.h"
#include "viewporter-client-protocol.h"
#include "xdg-decoration-unstable-v1-client-protocol.h"
#include "xdg-foreign-unstable-v2-client-protocol.h"
#include "xdg-shell-client-protocol.h"

#define KBIT_WL_MIN_DIM         1
#define KBIT_WL_MAX_DIM         16384
#define KBIT_WL_FIXED_MAX_INT   8388607
#define KBIT_WL_SHM_SLOTS       2
#define KBIT_WL_SUB_LAYERS      3   /* 0 = content, 1 = overlay 0, 2 = overlay 1 */
#define KBIT_WL_DROP_MAX_BYTES  (256u * 1024u)
#define KBIT_WL_DROP_TIMEOUT_MS 500
#define KBIT_WL_CLIP_TIMEOUT_MS 300
#define KBIT_WL_SEND_TIMEOUT_MS 200

#define KBIT_D(p, fn) do { if (p) fn(p); } while (0)

typedef struct kbit_shm_buf {
    struct wl_buffer *buf;
    uint32_t *pixels;
    size_t bytes;
    int w, h;
    uint32_t fmt;
    bool busy, destroy_on_release;
} kbit_shm_buf_t;

typedef struct { int vp_w, vp_h, buf_scale, op_w, op_h; } kbit_surf_cache_t;

typedef struct {
    struct wl_surface *surf;
    struct wl_subsurface *sub;
    struct wp_viewport *vp;
    kbit_shm_buf_t slots[KBIT_WL_SHM_SLOTS];
    int active_slot, op_w, op_h, dst_w, dst_h, pos_x, pos_y, transform;
    wl_fixed_t sx, sy, sw, sh;
    bool attached, state_valid;
} kbit_sub_layer_t;

typedef struct kbit_offer_node {
    void *offer;
    bool has_uri_list, has_utf8, has_plain;
    struct kbit_offer_node *next;
} kbit_offer_node_t;

typedef struct {
    kbit_offer_node_t *offers, *cur_offer;
    void *source;
    char *text;
    size_t len;
} kbit_sel_state_t;

struct kbit_popup {
    kbit_wl_t *wl;
    struct wl_surface *surface;
    struct xdg_surface *xdg_surf;
    struct xdg_popup *popup;
    struct wp_viewport *vp;
    kbit_shm_buf_t slots[KBIT_WL_SHM_SLOTS];
    kbit_surf_cache_t scache;
    int active_slot, logical_w, logical_h, phys_w, phys_h;
    int anchor_x, anchor_y, anchor_w, anchor_h, pending_w, pending_h;
    bool configured, dismissed, attached, pending_present, pending_resize;
    struct kbit_popup *next;
};

struct kbit_wl {
    struct wl_display *display;
    struct wl_registry *registry;
    struct wl_compositor *compositor;
    struct wl_subcompositor *subcomp;
    struct wl_shm *shm;
    struct xdg_wm_base *wm_base;
    struct wl_seat *seat;
    struct wp_viewporter *viewporter;
    struct wp_fractional_scale_manager_v1 *frac_mgr;
    struct zxdg_decoration_manager_v1 *deco_mgr;
    struct wp_cursor_shape_manager_v1 *cursor_shape_mgr;
    struct wl_data_device_manager *data_dev_mgr;
    struct zwp_primary_selection_device_manager_v1 *primary_mgr;
    struct zwp_text_input_manager_v3 *ti_mgr;
    struct zxdg_exporter_v2 *exporter;

    struct wl_surface *surface, *cursor_surf, *ti_surface;
    struct xdg_surface *xdg_surf;
    struct xdg_toplevel *toplevel;
    struct zxdg_toplevel_decoration_v1 *deco;
    struct wp_viewport *parent_vp;
    struct wp_fractional_scale_v1 *frac_scale;
    struct zxdg_exported_v2 *exported;
    struct wl_callback *frame_cb;
    struct wl_region *empty_reg;
    struct wl_buffer *img_buf;
    struct wl_keyboard *keyboard;
    struct wl_pointer *pointer;
    struct wp_cursor_shape_device_v1 *cursor_shape_dev;
    struct wl_data_device *data_dev;
    struct zwp_primary_selection_device_v1 *primary_dev;
    struct zwp_text_input_v3 *text_input;
    struct wl_cursor_theme *cursor_theme;
    struct xkb_context *xkb_ctx;
    struct xkb_keymap *xkb_keymap;
    struct xkb_state *xkb_state;

    char export_handle[128];
    kbit_sub_layer_t layers[KBIT_WL_SUB_LAYERS];
    kbit_shm_buf_t parent_slots[KBIT_WL_SHM_SLOTS];
    kbit_surf_cache_t parent_cache;
    kbit_sel_state_t clip, prim;
    kbit_offer_node_t *dnd_offer;
    kbit_popup_t *popups;
    uint64_t bound_img_gen;
    uint32_t last_bg_rgb, data_dev_mgr_ver, mods, repeat_keycode;
    uint32_t ptr_down_mask, ptr_enter_serial, last_btn_serial, last_input_serial, dnd_serial, ti_commit_serial;
    int64_t repeat_next_ms;
    double ptr_lx, ptr_ly, scroll_accum, scroll_accum_x;
    kbit_cursor_t want_cursor, active_cursor;
    char *ti_pending_preedit, *ti_pending_commit;
    int32_t ti_pending_c0, ti_pending_c1;
    int anim_cur, last_bg_lw, last_bg_lh, parent_active_slot, parent_last_slot;
    int cursor_theme_scale, repeat_rate, repeat_delay, ptr_px, ptr_py;
    int ti_want_x, ti_want_y, ti_want_w, ti_want_h, ti_sent_x, ti_sent_y, ti_sent_w, ti_sent_h;
    int init_w, init_h, min_w, min_h, max_w, max_h;
    int logical_w, logical_h, pending_w, pending_h, phys_w, phys_h;
    int scale_120, int_scale, ui_scale, last_rep_pw, last_rep_ph, last_rep_s120, last_rep_ui;
    bool sub_mode, sub_ready, bg_valid, last_bg_checks, want_data_dev, enable_dnd;
    bool repeating, ptr_inside, dragging, destroying;
    bool ti_want_enabled, ti_sent_enabled, ti_sent_has_rect, ti_preedit_active, ti_has_preedit, ti_has_commit;
    bool configured, configure_pending, frame_pending, needs_flush, read_prepared;
    bool uses_csd, fullscreen, pending_fs, maximized, pending_max;

    kbit_wl_callbacks_t cbs;
    void *ud;
};

static int64_t now_mono_ms(void) {
    struct timespec ts;
    return clock_gettime(CLOCK_MONOTONIC, &ts) == 0
        ? (int64_t)ts.tv_sec * 1000LL + (int64_t)(ts.tv_nsec / 1000000L) : 0;
}

static inline int clamp_dim(int v, int fb) {
    if (v <= 0) v = fb;
    return v < KBIT_WL_MIN_DIM ? KBIT_WL_MIN_DIM : (v > KBIT_WL_MAX_DIM ? KBIT_WL_MAX_DIM : v);
}

static inline wl_fixed_t clamp_fx(double v, wl_fixed_t lo, wl_fixed_t hi) {
    if (!isfinite(v)) return (!isnan(v) && v > 0.0) ? hi : lo;
    if (v <= wl_fixed_to_double(lo)) return lo;
    if (v >= wl_fixed_to_double(hi)) return hi;
    wl_fixed_t f = wl_fixed_from_double(v);
    return f < lo ? lo : (f > hi ? hi : f);
}

static void scache_reset(kbit_surf_cache_t *c) {
    c->vp_w = c->vp_h = c->buf_scale = c->op_w = c->op_h = -1;
}

static size_t utf8_trunc_len(const char *s, size_t n, size_t total) {
    if (n >= total || n == 0) return n;
    size_t i = n;
    while (i > 0 && ((unsigned char)s[i - 1] & 0xC0u) == 0x80u) i--;
    if (i == 0) return n;
    unsigned char lead = (unsigned char)s[i - 1];
    if ((lead & 0x80u) == 0) return n;
    size_t need = ((lead & 0xE0u) == 0xC0u) ? 2u : ((lead & 0xF0u) == 0xE0u) ? 3u
                : ((lead & 0xF8u) == 0xF0u) ? 4u : 1u;
    return (n - (i - 1) < need) ? (i - 1) : n;
}

/* --- SHM helpers (memfd_create + mmap + instant munmap reclaim) --- */

static void shm_destroy(kbit_shm_buf_t *s) {
    if (!s) return;
    KBIT_D(s->buf, wl_buffer_destroy);
    if (s->pixels && s->bytes > 0) munmap(s->pixels, s->bytes);
    memset(s, 0, sizeof(*s));
}

static void shm_free_pair(kbit_shm_buf_t sl[KBIT_WL_SHM_SLOTS], bool force) {
    for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
        if (!sl[i].buf) continue;
        if (!force && sl[i].busy) sl[i].destroy_on_release = true;
        else shm_destroy(&sl[i]);
    }
}

static void shm_reclaim_mismatched(kbit_shm_buf_t sl[KBIT_WL_SHM_SLOTS], int w, int h) {
    for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
        if (!sl[i].buf || (sl[i].w == w && sl[i].h == h)) continue;
        if (sl[i].busy) sl[i].destroy_on_release = true;
        else shm_destroy(&sl[i]);
    }
}

static void buf_release(void *data, struct wl_buffer *b) {
    (void)b;
    kbit_shm_buf_t *s = data;
    s->busy = false;
    if (s->destroy_on_release) shm_destroy(s);
}
static const struct wl_buffer_listener buf_listener = { .release = buf_release };

static struct wl_buffer *shm_wrap_fd(kbit_wl_t *wl, int fd, size_t bytes,
                                     int w, int h, uint32_t fmt) {
    if (!wl || !wl->shm || fd < 0 || w <= 0 || h <= 0) return NULL;
    uint64_t stride = (uint64_t)w * 4ULL, need = stride * (uint64_t)h;
    if (stride > (uint64_t)INT32_MAX || need == 0 || bytes < need || bytes > (size_t)INT32_MAX) return NULL;
    struct wl_shm_pool *pool = wl_shm_create_pool(wl->shm, fd, (int32_t)bytes);
    if (!pool) return NULL;
    struct wl_buffer *buf = wl_shm_pool_create_buffer(pool, 0, w, h, (int32_t)stride, fmt);
    wl_shm_pool_destroy(pool);
    return buf;
}

static bool shm_alloc_slot(kbit_wl_t *wl, kbit_shm_buf_t *s, int w, int h, uint32_t fmt) {
    shm_destroy(s);
    if (!wl || !wl->shm || w < KBIT_WL_MIN_DIM || h < KBIT_WL_MIN_DIM ||
        w > KBIT_WL_MAX_DIM || h > KBIT_WL_MAX_DIM) return false;
    uint64_t bytes = (uint64_t)w * 4ULL * (uint64_t)h;
    if (bytes == 0 || bytes > (uint64_t)INT32_MAX) return false;
    int fd = memfd_create("kbit-shm", MFD_CLOEXEC);
    if (fd < 0) return false;
    if (ftruncate(fd, (off_t)bytes) != 0) { close(fd); return false; }
    void *mem = mmap(NULL, (size_t)bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (mem == MAP_FAILED) { close(fd); return false; }
    struct wl_buffer *buf = shm_wrap_fd(wl, fd, (size_t)bytes, w, h, fmt);
    close(fd);
    if (!buf) { munmap(mem, (size_t)bytes); return false; }
    wl_buffer_add_listener(buf, &buf_listener, s);
    *s = (kbit_shm_buf_t){ buf, (uint32_t *)mem, (size_t)bytes, w, h, fmt, false, false };
    return true;
}

static kbit_shm_buf_t *shm_pick(kbit_wl_t *wl, kbit_shm_buf_t sl[KBIT_WL_SHM_SLOTS],
                                int w, int h, uint32_t fmt, bool allow_replace, int prefer) {
    if (!wl || w < KBIT_WL_MIN_DIM || h < KBIT_WL_MIN_DIM ||
        w > KBIT_WL_MAX_DIM || h > KBIT_WL_MAX_DIM) return NULL;
    int c = -1;
    if (prefer >= 0 && prefer < KBIT_WL_SHM_SLOTS && !sl[prefer].busy &&
        sl[prefer].buf && sl[prefer].w == w && sl[prefer].h == h && sl[prefer].fmt == fmt) c = prefer;
    for (int i = 0; c < 0 && i < KBIT_WL_SHM_SLOTS; i++) {
        if (!sl[i].busy && sl[i].buf && sl[i].w == w && sl[i].h == h && sl[i].fmt == fmt) c = i;
    }
    for (int i = 0; c < 0 && i < KBIT_WL_SHM_SLOTS; i++) if (!sl[i].busy) c = i;
    if (c < 0 && allow_replace) {
        for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
            if (sl[i].w != w || sl[i].h != h || sl[i].fmt != fmt) { c = i; break; }
        }
    }
    if (c < 0) return NULL;
    kbit_shm_buf_t *s = &sl[c];
    if ((!s->buf || s->w != w || s->h != h || s->fmt != fmt) && !shm_alloc_slot(wl, s, w, h, fmt)) return NULL;
    return s;
}

/* --- Geometry & Scaling --- */

static void compute_phys_dims(const kbit_wl_t *wl, bool has_vp, int lw, int lh, int *pw, int *ph) {
    if (has_vp && wl->frac_scale) {
        int s120 = wl->scale_120 < 60 ? 120 : (wl->scale_120 > 1920 ? 1920 : wl->scale_120);
        *pw = clamp_dim((int)(((int64_t)lw * s120 + 60) / 120), 1);
        *ph = clamp_dim((int)(((int64_t)lh * s120 + 60) / 120), 1);
    } else {
        int sc = wl->int_scale < 1 ? 1 : (wl->int_scale > 16 ? 16 : wl->int_scale);
        *pw = clamp_dim(lw * sc, 1);
        *ph = clamp_dim(lh * sc, 1);
    }
}

static void update_ptr_phys(kbit_wl_t *wl) {
    if (wl->logical_w > 0 && wl->logical_h > 0) {
        wl->ptr_px = (int)(wl->ptr_lx * ((double)wl->phys_w / (double)wl->logical_w) + 0.5);
        wl->ptr_py = (int)(wl->ptr_ly * ((double)wl->phys_h / (double)wl->logical_h) + 0.5);
    } else {
        wl->ptr_px = (int)wl->ptr_lx; wl->ptr_py = (int)wl->ptr_ly;
    }
}

static void recompute_dims(kbit_wl_t *wl) {
    wl->logical_w = clamp_dim(wl->logical_w, wl->init_w);
    wl->logical_h = clamp_dim(wl->logical_h, wl->init_h);
    if (wl->parent_vp && wl->frac_scale) {
        wl->scale_120 = wl->scale_120 < 60 ? 120 : (wl->scale_120 > 1920 ? 1920 : wl->scale_120);
        int us = (wl->scale_120 + 60) / 120;
        wl->ui_scale = us < 1 ? 1 : (us > 16 ? 16 : us);
    } else {
        wl->int_scale = wl->int_scale < 1 ? 1 : (wl->int_scale > 16 ? 16 : wl->int_scale);
        wl->scale_120 = wl->int_scale * 120;
        wl->ui_scale = wl->int_scale;
    }
    compute_phys_dims(wl, wl->parent_vp != NULL, wl->logical_w, wl->logical_h, &wl->phys_w, &wl->phys_h);
    update_ptr_phys(wl);
}

static void notify_resize_if_changed(kbit_wl_t *wl, bool force) {
    if (!wl->configured) return;
    if (!force && wl->phys_w == wl->last_rep_pw && wl->phys_h == wl->last_rep_ph &&
        wl->scale_120 == wl->last_rep_s120 && wl->ui_scale == wl->last_rep_ui) return;
    wl->last_rep_pw = wl->phys_w; wl->last_rep_ph = wl->phys_h;
    wl->last_rep_s120 = wl->scale_120; wl->last_rep_ui = wl->ui_scale;
    if (wl->cbs.on_resize) wl->cbs.on_resize(wl->ud, wl->phys_w, wl->phys_h, wl->scale_120, wl->ui_scale);
}

/* --- Cursor (cursor-shape-v1 with lazy wayland-cursor fallback) --- */

static enum wp_cursor_shape_device_v1_shape cursor_to_shape(kbit_cursor_t c) {
    static const enum wp_cursor_shape_device_v1_shape tbl[] = {
        [KBIT_CURSOR_DEFAULT]     = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_DEFAULT,
        [KBIT_CURSOR_POINTER]     = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_POINTER,
        [KBIT_CURSOR_TEXT]        = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_TEXT,
        [KBIT_CURSOR_GRABBING]    = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_GRABBING,
        [KBIT_CURSOR_EW_RESIZE]   = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_EW_RESIZE,
        [KBIT_CURSOR_NS_RESIZE]   = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NS_RESIZE,
        [KBIT_CURSOR_NWSE_RESIZE] = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NWSE_RESIZE,
        [KBIT_CURSOR_NESW_RESIZE] = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NESW_RESIZE,
        [KBIT_CURSOR_GRAB]        = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_GRAB,
        [KBIT_CURSOR_COL_RESIZE]  = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_COL_RESIZE,
        [KBIT_CURSOR_ROW_RESIZE]  = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_ROW_RESIZE,
        [KBIT_CURSOR_CROSSHAIR]   = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_CROSSHAIR,
        [KBIT_CURSOR_NOT_ALLOWED] = WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NOT_ALLOWED,
    };
    return (unsigned)c < (sizeof(tbl) / sizeof(tbl[0])) ? tbl[c] : tbl[0];
}

static struct wl_cursor *lookup_fallback_cursor(struct wl_cursor_theme *th, kbit_cursor_t c) {
    static const char *const names[][3] = {
        [KBIT_CURSOR_DEFAULT]     = { "left_ptr", "default", NULL },
        [KBIT_CURSOR_POINTER]     = { "pointer", "hand2", "left_ptr" },
        [KBIT_CURSOR_TEXT]        = { "text", "xterm", "left_ptr" },
        [KBIT_CURSOR_GRABBING]    = { "grabbing", "closedhand", "left_ptr" },
        [KBIT_CURSOR_EW_RESIZE]   = { "ew-resize", "sb_h_double_arrow", "left_ptr" },
        [KBIT_CURSOR_NS_RESIZE]   = { "ns-resize", "sb_v_double_arrow", "left_ptr" },
        [KBIT_CURSOR_NWSE_RESIZE] = { "nwse-resize", "bd_double_arrow", "left_ptr" },
        [KBIT_CURSOR_NESW_RESIZE] = { "nesw-resize", "fd_double_arrow", "left_ptr" },
        [KBIT_CURSOR_GRAB]        = { "grab", "hand1", "left_ptr" },
        [KBIT_CURSOR_COL_RESIZE]  = { "col-resize", "ew-resize", "sb_h_double_arrow" },
        [KBIT_CURSOR_ROW_RESIZE]  = { "row-resize", "ns-resize", "sb_v_double_arrow" },
        [KBIT_CURSOR_CROSSHAIR]   = { "crosshair", "cross", "left_ptr" },
        [KBIT_CURSOR_NOT_ALLOWED] = { "not-allowed", "crossed_circle", "left_ptr" },
    };
    unsigned idx = (unsigned)c < (sizeof(names) / sizeof(names[0])) ? (unsigned)c : 0u;
    for (int i = 0; i < 3 && names[idx][i]; i++) {
        struct wl_cursor *cur = wl_cursor_theme_get_cursor(th, names[idx][i]);
        if (cur && cur->image_count > 0) return cur;
    }
    return wl_cursor_theme_get_cursor(th, "left_ptr");
}

static void apply_cursor(kbit_wl_t *wl, kbit_cursor_t want, bool force) {
    if (!wl->pointer || !wl->ptr_inside || wl->ptr_enter_serial == 0 || (!force && wl->active_cursor == want)) return;
    if (wl->cursor_shape_mgr) {
        if (!wl->cursor_shape_dev) {
            wl->cursor_shape_dev = wp_cursor_shape_manager_v1_get_pointer(wl->cursor_shape_mgr, wl->pointer);
        }
        if (wl->cursor_shape_dev) {
            wp_cursor_shape_device_v1_set_shape(wl->cursor_shape_dev, wl->ptr_enter_serial, cursor_to_shape(want));
            wl->active_cursor = want;
            return;
        }
    }
    int sc = wl->ui_scale > 0 ? wl->ui_scale : 1;
    if ((!wl->cursor_theme || wl->cursor_theme_scale != sc) && wl->shm) {
        KBIT_D(wl->cursor_theme, wl_cursor_theme_destroy);
        wl->cursor_theme = wl_cursor_theme_load(NULL, 24 * sc, wl->shm);
        wl->cursor_theme_scale = sc;
    }
    if (!wl->cursor_surf && wl->compositor) wl->cursor_surf = wl_compositor_create_surface(wl->compositor);
    if (!wl->cursor_theme || !wl->cursor_surf) return;
    struct wl_cursor *cur = lookup_fallback_cursor(wl->cursor_theme, want);
    if (!cur || cur->image_count == 0) return;
    struct wl_cursor_image *ci = cur->images[0];
    struct wl_buffer *cbuf = wl_cursor_image_get_buffer(ci);
    if (!cbuf) return;
    wl_surface_set_buffer_scale(wl->cursor_surf, sc);
    wl_pointer_set_cursor(wl->pointer, wl->ptr_enter_serial, wl->cursor_surf,
                          (int32_t)(ci->hotspot_x / (uint32_t)sc), (int32_t)(ci->hotspot_y / (uint32_t)sc));
    wl_surface_attach(wl->cursor_surf, cbuf, 0, 0);
    wl_surface_damage_buffer(wl->cursor_surf, 0, 0, (int32_t)ci->width, (int32_t)ci->height);
    wl_surface_commit(wl->cursor_surf);
    wl->active_cursor = want;
}

/* --- Surface, Fractional Scale, Decoration, XDG Shell --- */

static void surf_noop_out(void *d, struct wl_surface *s, struct wl_output *o) { (void)d; (void)s; (void)o; }
static void surf_noop_u32(void *d, struct wl_surface *s, uint32_t v) { (void)d; (void)s; (void)v; }

static void on_scale_changed(kbit_wl_t *wl) {
    recompute_dims(wl);
    if (!wl->sub_mode) shm_reclaim_mismatched(wl->parent_slots, wl->phys_w, wl->phys_h);
    if (wl->configured) { wl->configure_pending = true; notify_resize_if_changed(wl, false); }
}

static void surf_preferred_scale(void *d, struct wl_surface *s, int32_t f) {
    (void)s;
    kbit_wl_t *wl = d;
    if (f >= 1 && f <= 16 && f != wl->int_scale) { wl->int_scale = f; if (!wl->frac_scale) on_scale_changed(wl); }
}
static const struct wl_surface_listener surf_listener = {
    .enter = surf_noop_out, .leave = surf_noop_out,
    .preferred_buffer_scale = surf_preferred_scale, .preferred_buffer_transform = surf_noop_u32,
};

static void frac_preferred_scale(void *d, struct wp_fractional_scale_v1 *fs, uint32_t sc) {
    (void)fs;
    kbit_wl_t *wl = d;
    int s120 = sc < 60 ? 120 : (sc > 1920 ? 1920 : (int)sc);
    if (s120 != wl->scale_120) { wl->scale_120 = s120; on_scale_changed(wl); }
}
static const struct wp_fractional_scale_v1_listener frac_listener = { .preferred_scale = frac_preferred_scale };

static void deco_configure(void *d, struct zxdg_toplevel_decoration_v1 *deco, uint32_t mode) {
    (void)deco;
    kbit_wl_t *wl = d;
    bool csd = (mode == ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE);
    if (csd != wl->uses_csd) {
        wl->uses_csd = csd;
        if (wl->configured) { wl->configure_pending = true; notify_resize_if_changed(wl, true); }
    }
}
static const struct zxdg_toplevel_decoration_v1_listener deco_listener = { .configure = deco_configure };

static void wm_ping(void *d, struct xdg_wm_base *wm, uint32_t s) { (void)d; xdg_wm_base_pong(wm, s); }
static const struct xdg_wm_base_listener wm_listener = { .ping = wm_ping };

static void xdg_surf_configure(void *data, struct xdg_surface *sf, uint32_t serial) {
    kbit_wl_t *wl = data;
    xdg_surface_ack_configure(sf, serial);
    int nw = clamp_dim(wl->pending_w > 0 ? wl->pending_w : wl->logical_w, wl->init_w);
    int nh = clamp_dim(wl->pending_h > 0 ? wl->pending_h : wl->logical_h, wl->init_h);
    bool first = !wl->configured, chg = (nw != wl->logical_w || nh != wl->logical_h);
    wl->logical_w = nw; wl->logical_h = nh;
    wl->fullscreen = wl->pending_fs; wl->maximized = wl->pending_max;
    recompute_dims(wl);
    if (!wl->sub_mode) shm_reclaim_mismatched(wl->parent_slots, wl->phys_w, wl->phys_h);
    wl->configured = wl->configure_pending = true;
    notify_resize_if_changed(wl, first || chg);
}
static const struct xdg_surface_listener xdg_surf_listener = { .configure = xdg_surf_configure };

static void tl_configure(void *d, struct xdg_toplevel *tl, int32_t w, int32_t h, struct wl_array *st) {
    (void)tl;
    kbit_wl_t *wl = d;
    wl->pending_w = w; wl->pending_h = h; wl->pending_fs = wl->pending_max = false;
    uint32_t *s;
    wl_array_for_each(s, st) {
        if (*s == XDG_TOPLEVEL_STATE_FULLSCREEN) wl->pending_fs = true;
        else if (*s == XDG_TOPLEVEL_STATE_MAXIMIZED) wl->pending_max = true;
    }
}
static void tl_close(void *d, struct xdg_toplevel *tl) {
    (void)tl;
    kbit_wl_t *wl = d;
    if (wl->cbs.on_close) wl->cbs.on_close(wl->ud);
}
static const struct xdg_toplevel_listener tl_listener = { .configure = tl_configure, .close = tl_close };

/* --- Keyboard (xkbcommon + UTF-8 + UTF-32 + repeat) --- */

static void dispatch_keycode(kbit_wl_t *wl, uint32_t kc) {
    if (!wl->xkb_state || !wl->cbs.on_key) return;
    xkb_keysym_t sym = xkb_state_key_get_one_sym(wl->xkb_state, kc);
    uint32_t u32 = xkb_state_key_get_utf32(wl->xkb_state, kc);
    char utf8[32] = {0};
    int n = xkb_state_key_get_utf8(wl->xkb_state, kc, utf8, sizeof(utf8));
    if (n < 0 || (size_t)n >= sizeof(utf8)) utf8[0] = '\0';
    wl->cbs.on_key(wl->ud, (uint32_t)sym, u32, wl->mods, utf8);
}

static void kbd_keymap(void *d, struct wl_keyboard *k, uint32_t fmt, int32_t fd, uint32_t sz) {
    (void)k;
    kbit_wl_t *wl = d;
    if (fmt != WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1 || sz == 0) { close(fd); return; }
    char *ms = mmap(NULL, sz, PROT_READ, MAP_PRIVATE, fd, 0);
    close(fd);
    if (ms == MAP_FAILED) return;
    if (!wl->xkb_ctx) wl->xkb_ctx = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    struct xkb_keymap *km = wl->xkb_ctx
        ? xkb_keymap_new_from_string(wl->xkb_ctx, ms, XKB_KEYMAP_FORMAT_TEXT_V1, XKB_KEYMAP_COMPILE_NO_FLAGS) : NULL;
    munmap(ms, sz);
    if (!km) return;
    struct xkb_state *st = xkb_state_new(km);
    if (!st) { xkb_keymap_unref(km); return; }
    KBIT_D(wl->xkb_state, xkb_state_unref);
    KBIT_D(wl->xkb_keymap, xkb_keymap_unref);
    wl->xkb_keymap = km; wl->xkb_state = st;
}

static void kbd_enter(void *d, struct wl_keyboard *k, uint32_t s, struct wl_surface *sf, struct wl_array *a) {
    (void)d; (void)k; (void)s; (void)sf; (void)a;
}
static void kbd_leave(void *d, struct wl_keyboard *k, uint32_t s, struct wl_surface *sf) {
    (void)k; (void)s; (void)sf;
    kbit_wl_t *wl = d;
    wl->repeating = false; wl->mods = 0;
}
static void kbd_key(void *d, struct wl_keyboard *k, uint32_t serial, uint32_t t, uint32_t key, uint32_t st) {
    (void)k; (void)t;
    kbit_wl_t *wl = d;
    uint32_t kc = key + 8;
    if (st == WL_KEYBOARD_KEY_STATE_RELEASED) { if (wl->repeating && wl->repeat_keycode == kc) wl->repeating = false; return; }
    if (st != WL_KEYBOARD_KEY_STATE_PRESSED) return;
    wl->last_input_serial = serial;
    dispatch_keycode(wl, kc);
    if (wl->xkb_keymap && xkb_keymap_key_repeats(wl->xkb_keymap, kc) && wl->repeat_rate > 0) {
        wl->repeating = true; wl->repeat_keycode = kc;
        wl->repeat_next_ms = now_mono_ms() + (wl->repeat_delay > 0 ? wl->repeat_delay : 300);
    } else wl->repeating = false;
}
static void kbd_modifiers(void *d, struct wl_keyboard *k, uint32_t s, uint32_t dep, uint32_t lat, uint32_t loc, uint32_t grp) {
    (void)k; (void)s;
    kbit_wl_t *wl = d;
    if (!wl->xkb_state) return;
    xkb_state_update_mask(wl->xkb_state, dep, lat, loc, 0, 0, grp);
    static const struct { const char *n; uint32_t b; } ms[4] = {
        { XKB_MOD_NAME_SHIFT, KBIT_MOD_SHIFT }, { XKB_MOD_NAME_CTRL, KBIT_MOD_CTRL },
        { XKB_MOD_NAME_ALT, KBIT_MOD_ALT },     { XKB_MOD_NAME_LOGO, KBIT_MOD_LOGO },
    };
    uint32_t m = 0;
    for (int i = 0; i < 4; i++) {
        if (xkb_state_mod_name_is_active(wl->xkb_state, ms[i].n, XKB_STATE_MODS_EFFECTIVE) > 0) m |= ms[i].b;
    }
    wl->mods = m;
}
static void kbd_repeat_info(void *d, struct wl_keyboard *k, int32_t r, int32_t del) {
    (void)k;
    kbit_wl_t *wl = d;
    wl->repeat_rate = r; wl->repeat_delay = del > 0 ? del : 300;
}
static const struct wl_keyboard_listener kbd_listener = {
    .keymap = kbd_keymap, .enter = kbd_enter, .leave = kbd_leave,
    .key = kbd_key, .modifiers = kbd_modifiers, .repeat_info = kbd_repeat_info,
};

/* --- Pointer --- */

static void flush_scroll(kbit_wl_t *wl) {
    if (wl->scroll_accum_x == 0.0 && wl->scroll_accum == 0.0) return;
    double dx = wl->scroll_accum_x, dy = wl->scroll_accum;
    wl->scroll_accum_x = wl->scroll_accum = 0.0;
    double sx = wl->logical_w > 0 ? (double)wl->phys_w / (double)wl->logical_w : 1.0;
    double sy = wl->logical_h > 0 ? (double)wl->phys_h / (double)wl->logical_h : 1.0;
    if (wl->cbs.on_scroll_xy) wl->cbs.on_scroll_xy(wl->ud, dx, dy, wl->ptr_lx * sx, wl->ptr_ly * sy);
    else if (dy != 0.0 && wl->cbs.on_scroll) wl->cbs.on_scroll(wl->ud, dy, wl->ptr_lx * sx, wl->ptr_ly * sy);
}

static void ptr_enter(void *d, struct wl_pointer *p, uint32_t serial, struct wl_surface *sf, wl_fixed_t sx, wl_fixed_t sy) {
    (void)p; (void)sf;
    kbit_wl_t *wl = d;
    wl->ptr_inside = true; wl->ptr_enter_serial = serial;
    wl->ptr_lx = wl_fixed_to_double(sx); wl->ptr_ly = wl_fixed_to_double(sy);
    update_ptr_phys(wl);
    apply_cursor(wl, (wl->dragging && wl->cbs.on_pointer_drag) ? KBIT_CURSOR_GRABBING : wl->want_cursor, true);
    if (wl->cbs.on_pointer_move) wl->cbs.on_pointer_move(wl->ud, wl->ptr_px, wl->ptr_py);
}
static void ptr_leave(void *d, struct wl_pointer *p, uint32_t s, struct wl_surface *sf) {
    (void)p; (void)s; (void)sf;
    kbit_wl_t *wl = d;
    wl->ptr_inside = wl->dragging = false;
    wl->ptr_down_mask = wl->ptr_enter_serial = 0;
    wl->scroll_accum = wl->scroll_accum_x = 0.0;
    if (wl->cbs.on_pointer_leave) wl->cbs.on_pointer_leave(wl->ud);
}
static void ptr_motion(void *d, struct wl_pointer *p, uint32_t t, wl_fixed_t sx, wl_fixed_t sy) {
    (void)p; (void)t;
    kbit_wl_t *wl = d;
    double nx = wl_fixed_to_double(sx), ny = wl_fixed_to_double(sy);
    if (wl->dragging && wl->cbs.on_pointer_drag) {
        double scx = wl->logical_w > 0 ? (double)wl->phys_w / (double)wl->logical_w : 1.0;
        double scy = wl->logical_h > 0 ? (double)wl->phys_h / (double)wl->logical_h : 1.0;
        wl->cbs.on_pointer_drag(wl->ud, (nx - wl->ptr_lx) * scx, (ny - wl->ptr_ly) * scy);
    }
    wl->ptr_lx = nx; wl->ptr_ly = ny;
    update_ptr_phys(wl);
    if (wl->cbs.on_pointer_move) wl->cbs.on_pointer_move(wl->ud, wl->ptr_px, wl->ptr_py);
}
static void ptr_button(void *d, struct wl_pointer *p, uint32_t serial, uint32_t t, uint32_t btn, uint32_t st) {
    (void)p;
    kbit_wl_t *wl = d;
    bool pressed = (st == WL_POINTER_BUTTON_STATE_PRESSED);
    if (pressed) wl->last_btn_serial = wl->last_input_serial = serial;
    if (btn >= BTN_LEFT && btn < BTN_LEFT + 32u) {
        uint32_t bit = 1u << (btn - BTN_LEFT);
        if (pressed) wl->ptr_down_mask |= bit; else wl->ptr_down_mask &= ~bit;
    }
    if (wl->cbs.on_pointer_drag) {
        if (btn == BTN_LEFT) { wl->dragging = pressed; apply_cursor(wl, pressed ? KBIT_CURSOR_GRABBING : wl->want_cursor, false); }
    } else wl->dragging = (wl->ptr_down_mask != 0u);
    if (wl->cbs.on_pointer_button) wl->cbs.on_pointer_button(wl->ud, wl->ptr_px, wl->ptr_py, btn, pressed);
    if (wl->cbs.on_pointer_button_time) wl->cbs.on_pointer_button_time(wl->ud, wl->ptr_px, wl->ptr_py, btn, pressed, t);
}
static void ptr_axis(void *d, struct wl_pointer *p, uint32_t t, uint32_t axis, wl_fixed_t v) {
    (void)t;
    kbit_wl_t *wl = d;
    if (axis == WL_POINTER_AXIS_VERTICAL_SCROLL) wl->scroll_accum += wl_fixed_to_double(v) / 15.0;
    else if (axis == WL_POINTER_AXIS_HORIZONTAL_SCROLL) wl->scroll_accum_x += wl_fixed_to_double(v) / 15.0;
    else return;
    if (wl_pointer_get_version(p) < 5) flush_scroll(wl);
}
static void ptr_frame(void *d, struct wl_pointer *p) { (void)p; flush_scroll(d); }
static void ptr_noop1(void *d, struct wl_pointer *p, uint32_t a) { (void)d; (void)p; (void)a; }
static void ptr_noop2(void *d, struct wl_pointer *p, uint32_t a, uint32_t b) { (void)d; (void)p; (void)a; (void)b; }
static void ptr_noopd(void *d, struct wl_pointer *p, uint32_t a, int32_t b) { (void)d; (void)p; (void)a; (void)b; }

static const struct wl_pointer_listener ptr_listener = {
    .enter = ptr_enter, .leave = ptr_leave, .motion = ptr_motion, .button = ptr_button,
    .axis = ptr_axis, .frame = ptr_frame, .axis_source = ptr_noop1, .axis_stop = ptr_noop2, .axis_discrete = ptr_noopd,
};

/* --- Seat --- */

static void destroy_keyboard(kbit_wl_t *wl) {
    if (!wl->keyboard) return;
    if (wl_keyboard_get_version(wl->keyboard) >= 3) wl_keyboard_release(wl->keyboard);
    else wl_keyboard_destroy(wl->keyboard);
    wl->keyboard = NULL; wl->repeating = false; wl->mods = 0;
}

static void destroy_pointer(kbit_wl_t *wl, bool notify_leave) {
    if (!wl->pointer) return;
    KBIT_D(wl->cursor_shape_dev, wp_cursor_shape_device_v1_destroy);
    wl->cursor_shape_dev = NULL;
    if (wl_pointer_get_version(wl->pointer) >= 3) wl_pointer_release(wl->pointer);
    else wl_pointer_destroy(wl->pointer);
    wl->pointer = NULL;
    wl->ptr_inside = wl->dragging = false;
    wl->ptr_down_mask = wl->ptr_enter_serial = wl->last_btn_serial = 0;
    wl->scroll_accum = wl->scroll_accum_x = 0.0;
    if (notify_leave && wl->cbs.on_pointer_leave) wl->cbs.on_pointer_leave(wl->ud);
}

static void seat_capabilities(void *d, struct wl_seat *seat, uint32_t caps) {
    kbit_wl_t *wl = d;
    if ((caps & WL_SEAT_CAPABILITY_KEYBOARD) && !wl->keyboard) {
        wl->keyboard = wl_seat_get_keyboard(seat);
        if (wl->keyboard) wl_keyboard_add_listener(wl->keyboard, &kbd_listener, wl);
    } else if (!(caps & WL_SEAT_CAPABILITY_KEYBOARD) && wl->keyboard) destroy_keyboard(wl);
    if ((caps & WL_SEAT_CAPABILITY_POINTER) && !wl->pointer) {
        wl->pointer = wl_seat_get_pointer(seat);
        if (wl->pointer) wl_pointer_add_listener(wl->pointer, &ptr_listener, wl);
    } else if (!(caps & WL_SEAT_CAPABILITY_POINTER) && wl->pointer) destroy_pointer(wl, true);
}
static void seat_name(void *d, struct wl_seat *s, const char *n) { (void)d; (void)s; (void)n; }
static const struct wl_seat_listener seat_listener = { .capabilities = seat_capabilities, .name = seat_name };

/* --- Unified Selection & Offer Helpers (Clipboard, DnD & Primary Selection) --- */

static kbit_offer_node_t *offer_find(kbit_offer_node_t *head, void *off) {
    for (kbit_offer_node_t *n = head; n; n = n->next) if (n->offer == off) return n;
    return NULL;
}

static void offer_record_mime(kbit_offer_node_t *n, const char *mime) {
    if (!n || !mime) return;
    if (strcmp(mime, "text/uri-list") == 0) n->has_uri_list = true;
    else if (strcmp(mime, "text/plain;charset=utf-8") == 0) n->has_utf8 = true;
    else if (strcmp(mime, "text/plain") == 0) n->has_plain = true;
}

static const char *pick_offer_mime(const kbit_offer_node_t *n, bool prefer_uri) {
    if (!n) return NULL;
    if (prefer_uri && n->has_uri_list) return "text/uri-list";
    if (n->has_utf8) return "text/plain;charset=utf-8";
    if (n->has_plain) return "text/plain";
    return (!prefer_uri && n->has_uri_list) ? "text/uri-list" : NULL;
}

static void offer_destroy_common(kbit_wl_t *wl, bool primary, kbit_offer_node_t *target) {
    if (!target) return;
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    for (kbit_offer_node_t **pp = &st->offers; *pp; pp = &(*pp)->next) {
        if (*pp == target) { *pp = target->next; break; }
    }
    if (st->cur_offer == target) st->cur_offer = NULL;
    if (!primary && wl->dnd_offer == target) wl->dnd_offer = NULL;
    if (target->offer) {
        if (primary) zwp_primary_selection_offer_v1_destroy(target->offer);
        else wl_data_offer_destroy(target->offer);
    }
    free(target);
}

static void sel_clear_source(kbit_wl_t *wl, bool primary) {
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    if (st->source) {
        if (primary) zwp_primary_selection_source_v1_destroy(st->source);
        else wl_data_source_destroy(st->source);
        st->source = NULL;
    }
    free(st->text); st->text = NULL; st->len = 0;
}

static bool is_text_mime(const char *m) {
    return m && (!strcmp(m, "text/plain;charset=utf-8") || !strcmp(m, "text/plain") ||
                 !strcmp(m, "UTF8_STRING") || !strcmp(m, "STRING"));
}

static void flush_bounded(kbit_wl_t *wl, int timeout_ms) {
    if (!wl || !wl->display) return;
    int fd = wl_display_get_fd(wl->display);
    int64_t end = now_mono_ms() + timeout_ms;
    while (wl_display_flush(wl->display) < 0) {
        if (errno != EAGAIN) return;
        int64_t rem = end - now_mono_ms();
        if (rem <= 0) { wl->needs_flush = true; return; }
        struct pollfd p = { fd, POLLOUT, 0 };
        if (poll(&p, 1, (int)rem) < 0 && errno != EINTR) return;
    }
    wl->needs_flush = false;
}

static bool read_pipe_bounded(int rfd, char *buf, size_t cap, size_t *out_len, int timeout_ms) {
    size_t max_read = cap - 1;
    if (max_read > KBIT_WL_DROP_MAX_BYTES) max_read = KBIT_WL_DROP_MAX_BYTES;
    size_t total = 0;
    bool hit_limit = false;
    int64_t end = now_mono_ms() + timeout_ms;
    for (;;) {
        int64_t rem = end - now_mono_ms();
        struct pollfd p = { rfd, POLLIN, 0 };
        int pr = poll(&p, 1, rem > 0 ? (int)rem : 0);
        if (pr < 0) { if (errno == EINTR) continue; break; }
        if (pr == 0) break;
        if (p.revents & (POLLIN | POLLHUP)) {
            ssize_t r = read(rfd, buf + total, max_read - total);
            if (r > 0) { total += (size_t)r; if (total >= max_read) { hit_limit = true; break; } }
            else if (r == 0 || (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR)) break;
        }
        if (p.revents & POLLERR) break;
    }
    close(rfd);
    if (hit_limit) total = utf8_trunc_len(buf, total, total + 1);
    buf[total] = '\0';
    if (out_len) *out_len = total;
    return total > 0;
}

static void write_all_nosigpipe(int fd, const char *text, size_t len) {
    struct sigaction ign = { .sa_handler = SIG_IGN }, old_sa;
    sigemptyset(&ign.sa_mask);
    bool swapped = (sigaction(SIGPIPE, &ign, &old_sa) == 0);
    int fl = fcntl(fd, F_GETFL, 0);
    if (fl >= 0) (void)fcntl(fd, F_SETFL, fl | O_NONBLOCK);
    size_t off = 0;
    int64_t end = now_mono_ms() + KBIT_WL_SEND_TIMEOUT_MS;
    while (off < len) {
        ssize_t n = write(fd, text + off, len - off);
        if (n > 0) { off += (size_t)n; continue; }
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            int64_t rem = end - now_mono_ms();
            if (rem <= 0) break;
            struct pollfd p = { fd, POLLOUT, 0 };
            int pr = poll(&p, 1, (int)rem);
            if ((pr < 0 && errno == EINTR) || (pr > 0 && !(p.revents & (POLLERR | POLLHUP | POLLNVAL)))) continue;
        }
        break;
    }
    if (swapped) (void)sigaction(SIGPIPE, &old_sa, NULL);
}

static bool read_offer_common(kbit_wl_t *wl, bool primary, void *offer, const char *mime,
                              char *buf, size_t cap, size_t *out_len, int timeout_ms) {
    if (!wl || !offer || !mime || !buf || cap < 2) return false;
    int pfd[2];
    if (pipe2(pfd, O_NONBLOCK | O_CLOEXEC) != 0) return false;
    if (primary) zwp_primary_selection_offer_v1_receive(offer, mime, pfd[1]);
    else wl_data_offer_receive(offer, mime, pfd[1]);
    close(pfd[1]);
    flush_bounded(wl, 100);
    return read_pipe_bounded(pfd[0], buf, cap, out_len, timeout_ms);
}

/* --- Data Device & Primary Selection Listeners (Shared Core) --- */

static void dd_offer_mime(void *d, struct wl_data_offer *o, const char *m) { (void)o; offer_record_mime(d, m); }
static void dd_offer_noop(void *d, struct wl_data_offer *o, uint32_t v) { (void)d; (void)o; (void)v; }
static const struct wl_data_offer_listener dd_offer_listener = { dd_offer_mime, dd_offer_noop, dd_offer_noop };

static void pd_offer_mime(void *d, struct zwp_primary_selection_offer_v1 *o, const char *m) { (void)o; offer_record_mime(d, m); }
static const struct zwp_primary_selection_offer_v1_listener pd_offer_listener = { pd_offer_mime };

static void sel_on_offer(kbit_wl_t *wl, bool primary, void *id) {
    if (!id) return;
    kbit_offer_node_t *n = calloc(1, sizeof(*n));
    if (!n) {
        if (primary) zwp_primary_selection_offer_v1_destroy(id);
        else wl_data_offer_destroy(id);
        return;
    }
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    n->offer = id; n->next = st->offers; st->offers = n;
    if (primary) zwp_primary_selection_offer_v1_add_listener(id, &pd_offer_listener, n);
    else wl_data_offer_add_listener(id, &dd_offer_listener, n);
}

static void sel_on_selection(kbit_wl_t *wl, bool primary, void *id) {
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    if (st->cur_offer && st->cur_offer->offer != id) offer_destroy_common(wl, primary, st->cur_offer);
    st->cur_offer = id ? offer_find(st->offers, id) : NULL;
}

static void sel_on_send(kbit_wl_t *wl, bool primary, const char *mime, int32_t fd) {
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    if (wl && st->text && st->len > 0 && is_text_mime(mime)) write_all_nosigpipe(fd, st->text, st->len);
    close(fd);
}

static void sel_on_cancelled(kbit_wl_t *wl, bool primary, void *src) {
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    if (wl && st->source == src) sel_clear_source(wl, primary);
    else if (src) {
        if (primary) zwp_primary_selection_source_v1_destroy(src);
        else wl_data_source_destroy(src);
    }
}

static void dd_offer(void *d, struct wl_data_device *dev, struct wl_data_offer *id) { (void)dev; sel_on_offer(d, false, id); }
static void dd_selection(void *d, struct wl_data_device *dev, struct wl_data_offer *id) { (void)dev; sel_on_selection(d, false, id); }
static void dd_leave(void *d, struct wl_data_device *dev) { (void)dev; kbit_wl_t *wl = d; offer_destroy_common(wl, false, wl->dnd_offer); }
static void dd_enter(void *d, struct wl_data_device *dev, uint32_t serial, struct wl_surface *sf,
                     wl_fixed_t x, wl_fixed_t y, struct wl_data_offer *id) {
    (void)dev; (void)sf; (void)x; (void)y;
    kbit_wl_t *wl = d;
    if (wl->dnd_offer && wl->dnd_offer->offer != id) offer_destroy_common(wl, false, wl->dnd_offer);
    wl->dnd_serial = serial;
    wl->dnd_offer = id ? offer_find(wl->clip.offers, id) : NULL;
    if (wl->dnd_offer) {
        const char *mime = wl->enable_dnd ? pick_offer_mime(wl->dnd_offer, true) : NULL;
        wl_data_offer_accept(wl->dnd_offer->offer, serial, mime);
        if (wl->data_dev_mgr_ver >= 3) {
            uint32_t act = mime ? WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY : 0;
            wl_data_offer_set_actions(wl->dnd_offer->offer, act, act);
        }
    }
}
static void dd_motion(void *d, struct wl_data_device *dev, uint32_t t, wl_fixed_t x, wl_fixed_t y) {
    (void)dev; (void)t; (void)x; (void)y;
    kbit_wl_t *wl = d;
    if (wl->dnd_offer) wl_data_offer_accept(wl->dnd_offer->offer, wl->dnd_serial,
                                            wl->enable_dnd ? pick_offer_mime(wl->dnd_offer, true) : NULL);
}
static void dd_drop(void *d, struct wl_data_device *dev) {
    (void)dev;
    kbit_wl_t *wl = d;
    kbit_offer_node_t *n = wl->dnd_offer;
    if (!n) return;
    const char *mime = wl->enable_dnd ? pick_offer_mime(n, true) : NULL;
    if (mime) {
        char *buf = malloc(KBIT_WL_DROP_MAX_BYTES + 1);
        if (buf) {
            size_t len = 0;
            bool ok = read_offer_common(wl, false, n->offer, mime, buf, KBIT_WL_DROP_MAX_BYTES + 1, &len, KBIT_WL_DROP_TIMEOUT_MS);
            if (wl->data_dev_mgr_ver >= 3) wl_data_offer_finish(n->offer);
            offer_destroy_common(wl, false, n);
            if (ok && wl->cbs.on_drop) wl->cbs.on_drop(wl->ud, buf, len);
            free(buf);
            return;
        }
    }
    offer_destroy_common(wl, false, n);
}
static const struct wl_data_device_listener dd_listener = { dd_offer, dd_enter, dd_leave, dd_motion, dd_drop, dd_selection };

static void ds_target(void *d, struct wl_data_source *s, const char *m) { (void)d; (void)s; (void)m; }
static void ds_noop(void *d, struct wl_data_source *s) { (void)d; (void)s; }
static void ds_noop_u32(void *d, struct wl_data_source *s, uint32_t v) { (void)d; (void)s; (void)v; }
static void ds_send(void *d, struct wl_data_source *s, const char *m, int32_t fd) { (void)s; sel_on_send(d, false, m, fd); }
static void ds_cancelled(void *d, struct wl_data_source *s) { sel_on_cancelled(d, false, s); }
static const struct wl_data_source_listener ds_listener = { ds_target, ds_send, ds_cancelled, ds_noop, ds_noop, ds_noop_u32 };

static void pd_offer(void *d, struct zwp_primary_selection_device_v1 *dev, struct zwp_primary_selection_offer_v1 *id) { (void)dev; sel_on_offer(d, true, id); }
static void pd_selection(void *d, struct zwp_primary_selection_device_v1 *dev, struct zwp_primary_selection_offer_v1 *id) { (void)dev; sel_on_selection(d, true, id); }
static const struct zwp_primary_selection_device_v1_listener pd_listener = { pd_offer, pd_selection };

static void ps_send(void *d, struct zwp_primary_selection_source_v1 *s, const char *m, int32_t fd) { (void)s; sel_on_send(d, true, m, fd); }
static void ps_cancelled(void *d, struct zwp_primary_selection_source_v1 *s) { sel_on_cancelled(d, true, s); }
static const struct zwp_primary_selection_source_v1_listener ps_listener = { ps_send, ps_cancelled };

static void ensure_seat_devices(kbit_wl_t *wl) {
    if (!wl->seat) return;
    if (wl->want_data_dev && !wl->data_dev && wl->data_dev_mgr) {
        wl->data_dev = wl_data_device_manager_get_data_device(wl->data_dev_mgr, wl->seat);
        if (wl->data_dev) wl_data_device_add_listener(wl->data_dev, &dd_listener, wl);
    }
    if (wl->want_data_dev && !wl->primary_dev && wl->primary_mgr) {
        wl->primary_dev = zwp_primary_selection_device_manager_v1_get_device(wl->primary_mgr, wl->seat);
        if (wl->primary_dev) zwp_primary_selection_device_v1_add_listener(wl->primary_dev, &pd_listener, wl);
    }
}

/* --- Text Input / IME (zwp_text_input_unstable_v3) --- */

static void ti_clear_pending(kbit_wl_t *wl) {
    if (!wl) return;
    free(wl->ti_pending_preedit); free(wl->ti_pending_commit);
    wl->ti_pending_preedit = wl->ti_pending_commit = NULL;
    wl->ti_pending_c0 = wl->ti_pending_c1 = 0;
    wl->ti_has_preedit = wl->ti_has_commit = false;
}

static void ti_send_state(kbit_wl_t *wl, bool enable, int x, int y, int w, int h) {
    if (!wl || !wl->text_input || !wl->ti_surface) return;
    if (enable) {
        bool hr = (w > 0 && h > 0);
        if (wl->ti_sent_enabled && wl->ti_sent_has_rect == hr &&
            (!hr || (wl->ti_sent_x == x && wl->ti_sent_y == y && wl->ti_sent_w == w && wl->ti_sent_h == h))) return;
        if (!wl->ti_sent_enabled) zwp_text_input_v3_enable(wl->text_input);
        if (hr) zwp_text_input_v3_set_cursor_rectangle(wl->text_input, x, y, w, h);
        zwp_text_input_v3_commit(wl->text_input);
        wl->ti_commit_serial++; wl->ti_sent_enabled = true; wl->ti_sent_has_rect = hr;
        wl->ti_sent_x = x; wl->ti_sent_y = y; wl->ti_sent_w = w; wl->ti_sent_h = h;
        kbit_wl_flush(wl);
    } else if (wl->ti_sent_enabled) {
        zwp_text_input_v3_disable(wl->text_input);
        zwp_text_input_v3_commit(wl->text_input);
        wl->ti_commit_serial++; wl->ti_sent_enabled = wl->ti_sent_has_rect = false;
        ti_clear_pending(wl);
        if (wl->ti_preedit_active) {
            wl->ti_preedit_active = false;
            if (wl->cbs.on_text_preedit) wl->cbs.on_text_preedit(wl->ud, "", 0, 0);
        }
        kbit_wl_flush(wl);
    }
}

static void ti_enter(void *d, struct zwp_text_input_v3 *ti, struct wl_surface *sf) {
    (void)ti;
    kbit_wl_t *wl = d;
    wl->ti_surface = sf; wl->ti_sent_enabled = wl->ti_sent_has_rect = wl->ti_preedit_active = false;
    ti_clear_pending(wl);
    if (sf == wl->surface && wl->ti_want_enabled) {
        ti_send_state(wl, true, wl->ti_want_x, wl->ti_want_y, wl->ti_want_w, wl->ti_want_h);
    }
}
static void ti_leave(void *d, struct zwp_text_input_v3 *ti, struct wl_surface *sf) {
    (void)ti;
    kbit_wl_t *wl = d;
    if (wl->ti_surface && sf && wl->ti_surface != sf) return;
    wl->ti_surface = NULL; wl->ti_sent_enabled = wl->ti_sent_has_rect = false;
    ti_clear_pending(wl);
    if (wl->ti_preedit_active) {
        wl->ti_preedit_active = false;
        if (wl->cbs.on_text_preedit) wl->cbs.on_text_preedit(wl->ud, "", 0, 0);
    }
}
static void ti_preedit(void *d, struct zwp_text_input_v3 *ti, const char *t, int32_t c0, int32_t c1) {
    (void)ti;
    kbit_wl_t *wl = d;
    free(wl->ti_pending_preedit);
    wl->ti_pending_preedit = strdup(t ? t : "");
    wl->ti_pending_c0 = c0; wl->ti_pending_c1 = c1; wl->ti_has_preedit = true;
}
static void ti_commit(void *d, struct zwp_text_input_v3 *ti, const char *t) {
    (void)ti;
    kbit_wl_t *wl = d;
    free(wl->ti_pending_commit);
    wl->ti_pending_commit = strdup(t ? t : "");
    wl->ti_has_commit = true;
}
static void ti_del_surr(void *d, struct zwp_text_input_v3 *t, uint32_t b, uint32_t a) { (void)d; (void)t; (void)b; (void)a; }
static void ti_done(void *d, struct zwp_text_input_v3 *ti, uint32_t serial) {
    (void)ti; (void)serial;
    kbit_wl_t *wl = d;
    bool hc = wl->ti_has_commit, hp = wl->ti_has_preedit, wp = wl->ti_preedit_active;
    char *cs = wl->ti_pending_commit, *ps = wl->ti_pending_preedit;
    int32_t c0 = wl->ti_pending_c0, c1 = wl->ti_pending_c1;
    wl->ti_has_commit = wl->ti_has_preedit = false;
    wl->ti_pending_commit = wl->ti_pending_preedit = NULL;
    wl->ti_pending_c0 = wl->ti_pending_c1 = 0;

    if (!wl->ti_sent_enabled || !wl->ti_surface) { free(cs); free(ps); return; }
    if (hp) wl->ti_preedit_active = (ps && ps[0] != '\0');
    else if (wp) wl->ti_preedit_active = false;
    if (hc && cs && cs[0] && wl->cbs.on_text_commit) wl->cbs.on_text_commit(wl->ud, cs);
    if (hp && wl->cbs.on_text_preedit) wl->cbs.on_text_preedit(wl->ud, ps ? ps : "", (int)c0, (int)c1);
    else if (!hp && wp && wl->cbs.on_text_preedit) wl->cbs.on_text_preedit(wl->ud, "", 0, 0);
    free(cs); free(ps);
}
static const struct zwp_text_input_v3_listener ti_listener = {
    .enter = ti_enter, .leave = ti_leave, .preedit_string = ti_preedit,
    .commit_string = ti_commit, .delete_surrounding_text = ti_del_surr, .done = ti_done,
};

static void ensure_text_input(kbit_wl_t *wl) {
    if (!wl || wl->text_input || !wl->ti_mgr || !wl->seat) return;
    wl->text_input = zwp_text_input_manager_v3_get_text_input(wl->ti_mgr, wl->seat);
    if (wl->text_input) zwp_text_input_v3_add_listener(wl->text_input, &ti_listener, wl);
}

/* --- Table-Driven Registry --- */

enum { REG_PLAIN = 0, REG_WM, REG_SEAT, REG_DATA_DEV, REG_PRIMARY, REG_TI };

static void reg_global(void *data, struct wl_registry *reg, uint32_t id, const char *iface, uint32_t ver) {
    kbit_wl_t *wl = data;
    static const struct { size_t off; const struct wl_interface *itf; uint32_t max_ver; uint8_t hook; } tbl[] = {
        { offsetof(kbit_wl_t, compositor),       &wl_compositor_interface,                        6, REG_PLAIN },
        { offsetof(kbit_wl_t, subcomp),          &wl_subcompositor_interface,                     1, REG_PLAIN },
        { offsetof(kbit_wl_t, shm),              &wl_shm_interface,                               1, REG_PLAIN },
        { offsetof(kbit_wl_t, viewporter),       &wp_viewporter_interface,                        1, REG_PLAIN },
        { offsetof(kbit_wl_t, frac_mgr),         &wp_fractional_scale_manager_v1_interface,       1, REG_PLAIN },
        { offsetof(kbit_wl_t, deco_mgr),         &zxdg_decoration_manager_v1_interface,           1, REG_PLAIN },
        { offsetof(kbit_wl_t, cursor_shape_mgr), &wp_cursor_shape_manager_v1_interface,           1, REG_PLAIN },
        { offsetof(kbit_wl_t, exporter),         &zxdg_exporter_v2_interface,                     1, REG_PLAIN },
        { offsetof(kbit_wl_t, wm_base),          &xdg_wm_base_interface,                          2, REG_WM },
        { offsetof(kbit_wl_t, seat),             &wl_seat_interface,                              5, REG_SEAT },
        { offsetof(kbit_wl_t, data_dev_mgr),     &wl_data_device_manager_interface,               3, REG_DATA_DEV },
        { offsetof(kbit_wl_t, primary_mgr),      &zwp_primary_selection_device_manager_v1_interface, 1, REG_PRIMARY },
        { offsetof(kbit_wl_t, ti_mgr),           &zwp_text_input_manager_v3_interface,            1, REG_TI },
    };
    for (size_t i = 0; i < sizeof(tbl) / sizeof(tbl[0]); i++) {
        if (strcmp(iface, tbl[i].itf->name) != 0) continue;
        if ((tbl[i].hook == REG_DATA_DEV || tbl[i].hook == REG_PRIMARY) && !wl->want_data_dev) return;
        void **slot = (void **)((char *)wl + tbl[i].off);
        if (*slot) return;
        uint32_t v = ver < tbl[i].max_ver ? ver : tbl[i].max_ver;
        *slot = wl_registry_bind(reg, id, tbl[i].itf, v);
        if (!*slot) return;
        if (tbl[i].hook == REG_WM) xdg_wm_base_add_listener(wl->wm_base, &wm_listener, wl);
        else if (tbl[i].hook == REG_SEAT) { wl_seat_add_listener(wl->seat, &seat_listener, wl); ensure_seat_devices(wl); ensure_text_input(wl); }
        else if (tbl[i].hook == REG_DATA_DEV) { wl->data_dev_mgr_ver = v; ensure_seat_devices(wl); }
        else if (tbl[i].hook == REG_PRIMARY) ensure_seat_devices(wl);
        else if (tbl[i].hook == REG_TI) ensure_text_input(wl);
        return;
    }
}
static void reg_global_remove(void *d, struct wl_registry *r, uint32_t id) { (void)d; (void)r; (void)id; }
static const struct wl_registry_listener reg_listener = { reg_global, reg_global_remove };

/* --- Frame callback, cached opaque/viewport, and dirty damage bbox --- */

static void frame_done(void *d, struct wl_callback *cb, uint32_t t) {
    (void)t;
    kbit_wl_t *wl = d;
    if (wl->frame_cb == cb) wl->frame_cb = NULL;
    wl_callback_destroy(cb);
    wl->frame_pending = false;
}
static const struct wl_callback_listener frame_listener = { frame_done };

static void arm_frame(kbit_wl_t *wl, struct wl_surface *target) {
    KBIT_D(wl->frame_cb, wl_callback_destroy);
    wl->frame_cb = wl_surface_frame(target);
    if (wl->frame_cb) { wl_callback_add_listener(wl->frame_cb, &frame_listener, wl); wl->frame_pending = true; }
}

static void set_opaque_cached(kbit_wl_t *wl, struct wl_surface *sf, int w, int h, int *lw, int *lh) {
    if (!sf) return;
    int ow = (w > 0 && h > 0) ? w : 0, oh = (w > 0 && h > 0) ? h : 0;
    if (ow == *lw && oh == *lh) return;
    *lw = ow; *lh = oh;
    if (ow == 0) { wl_surface_set_opaque_region(sf, NULL); return; }
    struct wl_region *r = wl_compositor_create_region(wl->compositor);
    if (!r) return;
    wl_region_add(r, 0, 0, ow, oh);
    wl_surface_set_opaque_region(sf, r);
    wl_region_destroy(r);
}

static bool compute_dirty_bbox(const kbit_shm_buf_t *cur, const kbit_shm_buf_t *prev,
                               int *dx, int *dy, int *dw, int *dh) {
    if (!prev || prev == cur || !prev->buf || !prev->pixels ||
        prev->w != cur->w || prev->h != cur->h || prev->fmt != cur->fmt) {
        *dx = *dy = 0; *dw = cur->w; *dh = cur->h;
        return true;
    }
    int w = cur->w, h = cur->h;
    size_t rb = (size_t)w * 4u;
    int y0 = 0, y1 = h - 1;
    while (y0 < h && memcmp(cur->pixels + (size_t)y0 * (size_t)w, prev->pixels + (size_t)y0 * (size_t)w, rb) == 0) y0++;
    if (y0 >= h) { *dx = *dy = *dw = *dh = 0; return false; }
    while (y1 > y0 && memcmp(cur->pixels + (size_t)y1 * (size_t)w, prev->pixels + (size_t)y1 * (size_t)w, rb) == 0) y1--;

    int x0 = w, x1 = -1;
    for (int y = y0; y <= y1; y++) {
        const uint32_t *a = cur->pixels + (size_t)y * (size_t)w, *b = prev->pixels + (size_t)y * (size_t)w;
        int lx = 0, rx = w - 1;
        uint64_t va, vb;
        while (lx < x0 && lx + 2 <= w) { memcpy(&va, a + lx, 8); memcpy(&vb, b + lx, 8); if (va != vb) break; lx += 2; }
        while (lx < x0 && a[lx] == b[lx]) lx++;
        if (lx < x0) x0 = lx;
        while (rx > x1 && rx >= 1) { memcpy(&va, a + rx - 1, 8); memcpy(&vb, b + rx - 1, 8); if (va != vb) break; rx -= 2; }
        while (rx > x1 && a[rx] == b[rx]) rx--;
        if (rx > x1) x1 = rx;
        if (x0 == 0 && x1 == w - 1) break;
    }
    if (x0 > x1) { *dx = *dy = *dw = *dh = 0; return false; }
    *dx = x0; *dy = y0; *dw = x1 - x0 + 1; *dh = y1 - y0 + 1;
    return true;
}

static void attach_shm_surface(kbit_wl_t *wl, struct wl_surface *sf, struct wp_viewport *vp,
                               kbit_shm_buf_t *s, int lw, int lh, kbit_surf_cache_t *sc,
                               const kbit_shm_buf_t *prev_s) {
    s->busy = true;
    wl_surface_attach(sf, s->buf, 0, 0);
    if (vp) {
        if (sc->vp_w != lw || sc->vp_h != lh) {
            wp_viewport_set_source(vp, wl_fixed_from_int(-1), wl_fixed_from_int(-1),
                                   wl_fixed_from_int(-1), wl_fixed_from_int(-1));
            wp_viewport_set_destination(vp, lw, lh);
            sc->vp_w = lw; sc->vp_h = lh;
        }
    } else {
        int bsc = wl->int_scale > 0 ? wl->int_scale : 1;
        if (sc->buf_scale != bsc) { wl_surface_set_buffer_scale(sf, bsc); sc->buf_scale = bsc; }
    }
    int dx, dy, dw, dh;
    if (compute_dirty_bbox(s, prev_s, &dx, &dy, &dw, &dh) && dw > 0 && dh > 0) {
        wl_surface_damage_buffer(sf, dx, dy, dw, dh);
    }
    set_opaque_cached(wl, sf, lw, lh, &sc->op_w, &sc->op_h);
}

static void sub_detach(kbit_sub_layer_t *l, bool free_slots) {
    if (!l->surf) return;
    l->active_slot = -1; l->state_valid = false; l->op_w = l->op_h = -1;
    if (l->attached) { wl_surface_attach(l->surf, NULL, 0, 0); wl_surface_commit(l->surf); l->attached = false; }
    if (free_slots) shm_free_pair(l->slots, false);
}

/* --- Public Lifecycle --- */

kbit_wl_t *kbit_wl_create(const kbit_wl_config_t *cfg, const kbit_wl_callbacks_t *cbs, void *ud) {
    kbit_wl_t *wl = calloc(1, sizeof(*wl));
    if (!wl) return NULL;
    wl->parent_active_slot = wl->parent_last_slot = -1;
    scache_reset(&wl->parent_cache);
    for (int i = 0; i < KBIT_WL_SUB_LAYERS; i++) { wl->layers[i].active_slot = -1; wl->layers[i].op_w = wl->layers[i].op_h = -1; }

    wl->init_w = clamp_dim(cfg ? cfg->init_w : 0, 800);
    wl->init_h = clamp_dim(cfg ? cfg->init_h : 0, 600);
    wl->logical_w = wl->pending_w = wl->init_w;
    wl->logical_h = wl->pending_h = wl->init_h;
    wl->scale_120 = 120; wl->int_scale = wl->ui_scale = 1;
    wl->repeat_rate = 25; wl->repeat_delay = 300;
    wl->sub_mode = cfg ? cfg->subsurface_mode : false;
    wl->enable_dnd = cfg ? cfg->enable_dnd : false;
    if (wl->sub_mode) wl->want_data_dev = cfg && (cfg->enable_dnd || cfg->enable_clipboard);
    else { wl->want_data_dev = true; if (!wl->enable_dnd && cbs && cbs->on_drop) wl->enable_dnd = true; }
    if (cbs) wl->cbs = *cbs;
    wl->ud = ud;

    if (!(wl->display = wl_display_connect(NULL))) { free(wl); return NULL; }
    wl->xkb_ctx = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    if (!(wl->registry = wl_display_get_registry(wl->display))) { kbit_wl_destroy(wl); return NULL; }
    wl_registry_add_listener(wl->registry, &reg_listener, wl);
    wl_display_roundtrip(wl->display);

    if (!wl->compositor || !wl->shm || !wl->wm_base ||
        !(wl->surface = wl_compositor_create_surface(wl->compositor))) { kbit_wl_destroy(wl); return NULL; }
    wl_surface_add_listener(wl->surface, &surf_listener, wl);
    if (!(wl->xdg_surf = xdg_wm_base_get_xdg_surface(wl->wm_base, wl->surface))) { kbit_wl_destroy(wl); return NULL; }
    xdg_surface_add_listener(wl->xdg_surf, &xdg_surf_listener, wl);
    if (!(wl->toplevel = xdg_surface_get_toplevel(wl->xdg_surf))) { kbit_wl_destroy(wl); return NULL; }
    xdg_toplevel_add_listener(wl->toplevel, &tl_listener, wl);

    const char *app_id = (cfg && cfg->app_id && cfg->app_id[0]) ? cfg->app_id : "kbit";
    xdg_toplevel_set_app_id(wl->toplevel, app_id);
    xdg_toplevel_set_title(wl->toplevel, (cfg && cfg->title && cfg->title[0]) ? cfg->title : app_id);
    if (cfg) { wl->min_w = cfg->min_w > 0 ? cfg->min_w : 0; wl->min_h = cfg->min_h > 0 ? cfg->min_h : 0; }
    if (wl->min_w > 0 || wl->min_h > 0) xdg_toplevel_set_min_size(wl->toplevel, wl->min_w, wl->min_h);

    wl->uses_csd = true;
    if (wl->deco_mgr && (wl->deco = zxdg_decoration_manager_v1_get_toplevel_decoration(wl->deco_mgr, wl->toplevel))) {
        wl->uses_csd = false;
        zxdg_toplevel_decoration_v1_add_listener(wl->deco, &deco_listener, wl);
        zxdg_toplevel_decoration_v1_set_mode(wl->deco, ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE);
    }
    if (wl->viewporter) {
        wl->parent_vp = wp_viewporter_get_viewport(wl->viewporter, wl->surface);
        if (wl->parent_vp && wl->frac_mgr &&
            (wl->frac_scale = wp_fractional_scale_manager_v1_get_fractional_scale(wl->frac_mgr, wl->surface))) {
            wp_fractional_scale_v1_add_listener(wl->frac_scale, &frac_listener, wl);
        }
    }
    if (wl->sub_mode && wl->subcomp && wl->viewporter) {
        wl->empty_reg = wl_compositor_create_region(wl->compositor);
        bool ok = (wl->empty_reg != NULL);
        for (int i = 0; ok && i < KBIT_WL_SUB_LAYERS; i++) {
            kbit_sub_layer_t *l = &wl->layers[i];
            if (!(l->surf = wl_compositor_create_surface(wl->compositor))) { ok = false; break; }
            wl_surface_set_input_region(l->surf, wl->empty_reg);
            if (!(l->sub = wl_subcompositor_get_subsurface(wl->subcomp, l->surf, wl->surface))) { ok = false; break; }
            wl_subsurface_set_sync(l->sub);
            if (i > 0) wl_subsurface_place_above(l->sub, wl->layers[i - 1].surf);
            if (!(l->vp = wp_viewporter_get_viewport(wl->viewporter, l->surf))) { ok = false; break; }
        }
        wl->sub_ready = ok;
    }
    if (cfg && cfg->fullscreen) xdg_toplevel_set_fullscreen(wl->toplevel, NULL);
    recompute_dims(wl);
    wl_surface_commit(wl->surface);
    wl_display_roundtrip(wl->display);
    return wl;
}

void kbit_wl_destroy(kbit_wl_t *wl) {
    if (!wl) return;
    wl->destroying = true;
    if (wl->read_prepared && wl->display) { wl_display_cancel_read(wl->display); wl->read_prepared = false; }
    while (wl->popups) kbit_wl_popup_destroy(wl->popups);
    KBIT_D(wl->img_buf, wl_buffer_destroy);
    shm_free_pair(wl->parent_slots, true);
    for (int i = KBIT_WL_SUB_LAYERS - 1; i >= 0; i--) {
        shm_free_pair(wl->layers[i].slots, true);
        KBIT_D(wl->layers[i].vp, wp_viewport_destroy);
        KBIT_D(wl->layers[i].sub, wl_subsurface_destroy);
        KBIT_D(wl->layers[i].surf, wl_surface_destroy);
    }
    sel_clear_source(wl, false); while (wl->clip.offers) offer_destroy_common(wl, false, wl->clip.offers);
    sel_clear_source(wl, true);  while (wl->prim.offers) offer_destroy_common(wl, true, wl->prim.offers);
    KBIT_D(wl->empty_reg, wl_region_destroy); KBIT_D(wl->frame_cb, wl_callback_destroy);
    ti_clear_pending(wl);
    KBIT_D(wl->text_input, zwp_text_input_v3_destroy); KBIT_D(wl->ti_mgr, zwp_text_input_manager_v3_destroy);
    KBIT_D(wl->primary_dev, zwp_primary_selection_device_v1_destroy);
    KBIT_D(wl->primary_mgr, zwp_primary_selection_device_manager_v1_destroy);
    if (wl->data_dev) {
        if (wl_data_device_get_version(wl->data_dev) >= 2) wl_data_device_release(wl->data_dev);
        else wl_data_device_destroy(wl->data_dev);
    }
    KBIT_D(wl->data_dev_mgr, wl_data_device_manager_destroy);
    destroy_pointer(wl, false); destroy_keyboard(wl);
    KBIT_D(wl->cursor_shape_mgr, wp_cursor_shape_manager_v1_destroy);
    KBIT_D(wl->cursor_surf, wl_surface_destroy); KBIT_D(wl->cursor_theme, wl_cursor_theme_destroy);
    KBIT_D(wl->frac_scale, wp_fractional_scale_v1_destroy); KBIT_D(wl->parent_vp, wp_viewport_destroy);
    KBIT_D(wl->exported, zxdg_exported_v2_destroy); KBIT_D(wl->exporter, zxdg_exporter_v2_destroy);
    KBIT_D(wl->deco, zxdg_toplevel_decoration_v1_destroy); KBIT_D(wl->toplevel, xdg_toplevel_destroy);
    KBIT_D(wl->xdg_surf, xdg_surface_destroy); KBIT_D(wl->surface, wl_surface_destroy);
    if (wl->seat) { if (wl_seat_get_version(wl->seat) >= 5) wl_seat_release(wl->seat); else wl_seat_destroy(wl->seat); }
    KBIT_D(wl->frac_mgr, wp_fractional_scale_manager_v1_destroy); KBIT_D(wl->viewporter, wp_viewporter_destroy);
    KBIT_D(wl->deco_mgr, zxdg_decoration_manager_v1_destroy); KBIT_D(wl->wm_base, xdg_wm_base_destroy);
    KBIT_D(wl->shm, wl_shm_destroy); KBIT_D(wl->subcomp, wl_subcompositor_destroy);
    KBIT_D(wl->compositor, wl_compositor_destroy); KBIT_D(wl->registry, wl_registry_destroy);
    KBIT_D(wl->xkb_state, xkb_state_unref); KBIT_D(wl->xkb_keymap, xkb_keymap_unref); KBIT_D(wl->xkb_ctx, xkb_context_unref);
    KBIT_D(wl->display, wl_display_disconnect);
    free(wl);
}

/* --- Event Loop, Flush & Key Repeat --- */

int  kbit_wl_fd(const kbit_wl_t *wl)             { return (wl && wl->display) ? wl_display_get_fd(wl->display) : -1; }
bool kbit_wl_is_configured(const kbit_wl_t *wl)  { return wl && wl->configured; }
bool kbit_wl_needs_flush(const kbit_wl_t *wl)    { return wl && wl->needs_flush; }
bool kbit_wl_uses_csd(const kbit_wl_t *wl)       { return wl && wl->uses_csd; }
bool kbit_wl_is_fullscreen(const kbit_wl_t *wl)  { return wl && wl->fullscreen; }
bool kbit_wl_is_maximized(const kbit_wl_t *wl)   { return wl && wl->maximized; }
bool kbit_wl_has_subsurface(const kbit_wl_t *wl) { return wl && wl->sub_ready; }

bool kbit_wl_can_draw(const kbit_wl_t *wl) {
    if (!wl || !wl->configured || (wl->frame_pending && !wl->configure_pending)) return false;
    bool pfree = (!wl->parent_slots[0].busy || !wl->parent_slots[1].busy);
    if (wl->sub_mode) return pfree && (!wl->layers[0].slots[0].busy || !wl->layers[0].slots[1].busy);
    if (!pfree) {
        return wl->configure_pending &&
               (wl->parent_slots[0].w != wl->phys_w || wl->parent_slots[0].h != wl->phys_h ||
                wl->parent_slots[1].w != wl->phys_w || wl->parent_slots[1].h != wl->phys_h);
    }
    return true;
}

bool kbit_wl_flush(kbit_wl_t *wl) {
    if (!wl || !wl->display) return false;
    while (wl_display_flush(wl->display) < 0) {
        if (errno == EAGAIN) { wl->needs_flush = true; return true; }
        return false;
    }
    wl->needs_flush = false;
    return true;
}

bool kbit_wl_prepare_read(kbit_wl_t *wl) {
    if (!wl || !wl->display) return false;
    while (wl_display_prepare_read(wl->display) != 0) {
        if (wl_display_dispatch_pending(wl->display) < 0) return false;
    }
    wl->read_prepared = true;
    if (!kbit_wl_flush(wl)) { wl_display_cancel_read(wl->display); wl->read_prepared = false; return false; }
    return true;
}

bool kbit_wl_finish_read(kbit_wl_t *wl, bool readable, bool writable) {
    if (!wl || !wl->display) return false;
    if (wl->read_prepared) {
        wl->read_prepared = false;
        if (readable) { if (wl_display_read_events(wl->display) < 0) return false; }
        else wl_display_cancel_read(wl->display);
        if (wl_display_dispatch_pending(wl->display) < 0) return false;
    }
    return !(writable && wl->needs_flush) || kbit_wl_flush(wl);
}

int64_t kbit_wl_repeat_next_ms(const kbit_wl_t *wl) {
    return (wl && wl->repeating && wl->repeat_rate > 0) ? wl->repeat_next_ms : -1;
}
int kbit_wl_repeat_timeout_ms(const kbit_wl_t *wl) {
    if (!wl || !wl->repeating || wl->repeat_rate <= 0) return -1;
    int64_t diff = wl->repeat_next_ms - now_mono_ms();
    return diff <= 0 ? 0 : (diff > INT_MAX ? INT_MAX : (int)diff);
}
void kbit_wl_repeat_tick(kbit_wl_t *wl) {
    if (!wl || !wl->repeating || wl->repeat_rate <= 0) return;
    int64_t now_ms = now_mono_ms();
    if (now_ms < wl->repeat_next_ms) return;
    int step = 1000 / wl->repeat_rate;
    wl->repeat_next_ms = now_ms + (step < 1 ? 1 : step);
    dispatch_keycode(wl, wl->repeat_keycode);
}

/* --- Window Metadata, Controls, IME --- */

void kbit_wl_get_size(const kbit_wl_t *wl, int *pw, int *ph, int *s120, int *us) {
    if (!wl) return;
    if (pw) *pw = wl->phys_w;
    if (ph) *ph = wl->phys_h;
    if (s120) *s120 = wl->scale_120;
    if (us) *us = wl->ui_scale;
}
void kbit_wl_logical_size(const kbit_wl_t *wl, int *lw, int *lh) {
    if (!wl) return;
    if (lw) *lw = wl->logical_w;
    if (lh) *lh = wl->logical_h;
}
void kbit_wl_set_title(kbit_wl_t *wl, const char *t) {
    if (wl && wl->toplevel && t) { xdg_toplevel_set_title(wl->toplevel, t); kbit_wl_flush(wl); }
}
void kbit_wl_set_min_size(kbit_wl_t *wl, int w, int h) {
    if (!wl) return;
    wl->min_w = w > 0 ? w : 0; wl->min_h = h > 0 ? h : 0;
    if (wl->toplevel) { xdg_toplevel_set_min_size(wl->toplevel, wl->min_w, wl->min_h); kbit_wl_flush(wl); }
}
void kbit_wl_set_max_size(kbit_wl_t *wl, int w, int h) {
    if (!wl) return;
    wl->max_w = w > 0 ? w : 0; wl->max_h = h > 0 ? h : 0;
    if (wl->toplevel) { xdg_toplevel_set_max_size(wl->toplevel, wl->max_w, wl->max_h); kbit_wl_flush(wl); }
}
void kbit_wl_set_fullscreen(kbit_wl_t *wl, bool fs) {
    if (!wl || !wl->toplevel) return;
    if (fs) xdg_toplevel_set_fullscreen(wl->toplevel, NULL); else xdg_toplevel_unset_fullscreen(wl->toplevel);
    kbit_wl_flush(wl);
}
void kbit_wl_toggle_fullscreen(kbit_wl_t *wl) { if (wl) kbit_wl_set_fullscreen(wl, !wl->fullscreen); }
void kbit_wl_toggle_maximize(kbit_wl_t *wl) {
    if (!wl || !wl->toplevel) return;
    if (wl->maximized) xdg_toplevel_unset_maximized(wl->toplevel); else xdg_toplevel_set_maximized(wl->toplevel);
    kbit_wl_flush(wl);
}
void kbit_wl_minimize(kbit_wl_t *wl) {
    if (wl && wl->toplevel) { xdg_toplevel_set_minimized(wl->toplevel); kbit_wl_flush(wl); }
}
void kbit_wl_start_move(kbit_wl_t *wl) {
    if (wl && wl->toplevel && wl->seat && wl->last_btn_serial) {
        xdg_toplevel_move(wl->toplevel, wl->seat, wl->last_btn_serial); kbit_wl_flush(wl);
    }
}
void kbit_wl_start_resize(kbit_wl_t *wl, kbit_resize_edge_t edge) {
    if (wl && wl->toplevel && wl->seat && wl->last_btn_serial && edge != KBIT_EDGE_NONE) {
        xdg_toplevel_resize(wl->toplevel, wl->seat, wl->last_btn_serial, (uint32_t)edge); kbit_wl_flush(wl);
    }
}
void kbit_wl_set_cursor(kbit_wl_t *wl, kbit_cursor_t c) {
    if (!wl) return;
    wl->want_cursor = c;
    if (!(wl->dragging && wl->cbs.on_pointer_drag)) apply_cursor(wl, c, false);
}
void kbit_wl_text_input_enable(kbit_wl_t *wl, bool en, int x, int y, int w, int h) {
    if (!wl) return;
    wl->ti_want_enabled = en; wl->ti_want_x = x; wl->ti_want_y = y; wl->ti_want_w = w; wl->ti_want_h = h;
    ti_send_state(wl, en, x, y, w, h);
}

/* --- Native xdg_popup surface (2-slot SHM, never destroys busy buffers) --- */

static void popup_recompute_dims(kbit_popup_t *p) {
    if (!p || !p->wl) return;
    p->logical_w = clamp_dim(p->logical_w, 1); p->logical_h = clamp_dim(p->logical_h, 1);
    compute_phys_dims(p->wl, p->vp != NULL, p->logical_w, p->logical_h, &p->phys_w, &p->phys_h);
}

static bool popup_commit_shm(kbit_popup_t *p) {
    if (!p || !p->wl || !p->surface || !p->xdg_surf || !p->popup || p->dismissed || !p->configured ||
        p->active_slot < 0 || p->active_slot >= KBIT_WL_SHM_SLOTS) return false;
    kbit_shm_buf_t *s = &p->slots[p->active_slot];
    if (!s->buf || s->w != p->phys_w || s->h != p->phys_h) return false;
    p->pending_present = false; p->attached = true;
    attach_shm_surface(p->wl, p->surface, p->vp, s, p->logical_w, p->logical_h, &p->scache, NULL);
    xdg_surface_set_window_geometry(p->xdg_surf, 0, 0, p->logical_w, p->logical_h);
    wl_surface_commit(p->surface);
    return kbit_wl_flush(p->wl);
}

static void popup_xdg_surf_configure(void *d, struct xdg_surface *sf, uint32_t serial) {
    kbit_popup_t *p = d;
    xdg_surface_ack_configure(sf, serial);
    if (p->pending_w > 0 && p->pending_h > 0) {
        p->logical_w = clamp_dim(p->pending_w, p->logical_w);
        p->logical_h = clamp_dim(p->pending_h, p->logical_h);
        popup_recompute_dims(p);
    }
    p->configured = true;
    if (p->pending_present && !p->dismissed && p->active_slot >= 0 &&
        p->slots[p->active_slot].buf &&
        p->slots[p->active_slot].w == p->phys_w && p->slots[p->active_slot].h == p->phys_h) {
        (void)popup_commit_shm(p);
    }
}
static const struct xdg_surface_listener popup_xdg_surf_listener = { popup_xdg_surf_configure };

static void popup_configure(void *d, struct xdg_popup *pop, int32_t x, int32_t y, int32_t w, int32_t h) {
    (void)pop; (void)x; (void)y;
    kbit_popup_t *p = d;
    p->pending_w = w; p->pending_h = h;
}
static void popup_done(void *d, struct xdg_popup *pop) { (void)pop; ((kbit_popup_t *)d)->dismissed = true; }
static const struct xdg_popup_listener popup_listener = {
    .configure = popup_configure, .popup_done = popup_done,
};

kbit_popup_t *kbit_wl_popup_create(kbit_wl_t *wl, int ax, int ay, int aw, int ah, int w, int h) {
    if (!wl || !wl->compositor || !wl->wm_base || !wl->shm || !wl->xdg_surf || w <= 0 || h <= 0) return NULL;
    kbit_popup_t *p = calloc(1, sizeof(*p));
    if (!p) return NULL;
    p->wl = wl; p->active_slot = -1; scache_reset(&p->scache);
    p->logical_w = clamp_dim(w, 1); p->logical_h = clamp_dim(h, 1);
    p->anchor_x = ax; p->anchor_y = ay; p->anchor_w = aw >= 0 ? aw : 0; p->anchor_h = ah >= 0 ? ah : 0;

    if (!(p->surface = wl_compositor_create_surface(wl->compositor)) ||
        !(p->xdg_surf = xdg_wm_base_get_xdg_surface(wl->wm_base, p->surface))) { kbit_wl_popup_destroy(p); return NULL; }
    xdg_surface_add_listener(p->xdg_surf, &popup_xdg_surf_listener, p);

    struct xdg_positioner *pos = xdg_wm_base_create_positioner(wl->wm_base);
    if (!pos) { kbit_wl_popup_destroy(p); return NULL; }
    xdg_positioner_set_size(pos, p->logical_w, p->logical_h);
    xdg_positioner_set_anchor_rect(pos, p->anchor_x, p->anchor_y, p->anchor_w, p->anchor_h);
    xdg_positioner_set_anchor(pos, XDG_POSITIONER_ANCHOR_BOTTOM_LEFT);
    xdg_positioner_set_gravity(pos, XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT);
    xdg_positioner_set_constraint_adjustment(pos,
        XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_X | XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_Y |
        XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_X | XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_Y);
    p->popup = xdg_surface_get_popup(p->xdg_surf, wl->xdg_surf, pos);
    xdg_positioner_destroy(pos);
    if (!p->popup) { kbit_wl_popup_destroy(p); return NULL; }
    xdg_popup_add_listener(p->popup, &popup_listener, p);

    if (wl->viewporter) p->vp = wp_viewporter_get_viewport(wl->viewporter, p->surface);
    popup_recompute_dims(p);
    xdg_surface_set_window_geometry(p->xdg_surf, 0, 0, p->logical_w, p->logical_h);
    wl_surface_commit(p->surface);
    p->next = wl->popups; wl->popups = p;
    kbit_wl_flush(wl);
    return p;
}

uint32_t *kbit_wl_popup_pixels(kbit_popup_t *p, int *w, int *h, int *st, int *us) {
    if (!p || !p->wl || p->dismissed) return NULL;
    popup_recompute_dims(p);
    shm_reclaim_mismatched(p->slots, p->phys_w, p->phys_h);
    kbit_shm_buf_t *s = shm_pick(p->wl, p->slots, p->phys_w, p->phys_h, WL_SHM_FORMAT_XRGB8888, false, -1);
    if (!s) return NULL;
    p->pending_resize = false; p->active_slot = (int)(s - p->slots);
    if (w) *w = s->w;
    if (h) *h = s->h;
    if (st) *st = s->w;
    if (us) *us = p->wl->ui_scale > 0 ? p->wl->ui_scale : 1;
    return s->pixels;
}

bool kbit_wl_popup_present(kbit_popup_t *p) {
    if (!p || !p->wl || !p->surface || !p->xdg_surf || !p->popup || p->dismissed ||
        p->active_slot < 0 || !p->slots[p->active_slot].buf) return false;
    if (!p->configured) { p->pending_present = true; return kbit_wl_flush(p->wl); }
    return popup_commit_shm(p);
}

bool kbit_wl_popup_resize(kbit_popup_t *p, int w, int h) {
    if (!p || !p->wl || !p->xdg_surf || p->dismissed || w <= 0 || h <= 0) return false;
    p->logical_w = clamp_dim(w, 1); p->logical_h = clamp_dim(h, 1);
    popup_recompute_dims(p);
    xdg_surface_set_window_geometry(p->xdg_surf, 0, 0, p->logical_w, p->logical_h);
    shm_reclaim_mismatched(p->slots, p->phys_w, p->phys_h);
    kbit_shm_buf_t *s = shm_pick(p->wl, p->slots, p->phys_w, p->phys_h, WL_SHM_FORMAT_XRGB8888, false, -1);
    if (s) { p->active_slot = (int)(s - p->slots); p->pending_resize = false; }
    else p->pending_resize = true;
    return true;
}

void kbit_wl_popup_destroy(kbit_popup_t *p) {
    if (!p) return;
    kbit_wl_t *wl = p->wl;
    if (wl) {
        for (kbit_popup_t **pp = &wl->popups; *pp; pp = &(*pp)->next) {
            if (*pp == p) { *pp = p->next; break; }
        }
    }
    shm_free_pair(p->slots, true);
    KBIT_D(p->vp, wp_viewport_destroy); KBIT_D(p->popup, xdg_popup_destroy);
    KBIT_D(p->xdg_surf, xdg_surface_destroy); KBIT_D(p->surface, wl_surface_destroy);
    if (wl && !wl->destroying) kbit_wl_flush(wl);
    free(p);
}

/* --- Clipboard & Primary Selection Public API (Unified) --- */

static bool sel_read_common(kbit_wl_t *wl, bool primary, char *buf, size_t cap, size_t *out_len) {
    if (out_len) *out_len = 0;
    if (!wl || !buf || cap < 2 || (primary && !wl->primary_dev)) return false;
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    if (st->source && st->text) {
        size_t n = utf8_trunc_len(st->text, st->len < cap - 1 ? st->len : cap - 1, st->len);
        memcpy(buf, st->text, n); buf[n] = '\0';
        if (out_len) *out_len = n;
        return n > 0;
    }
    const char *mime = (st->cur_offer && st->cur_offer->offer) ? pick_offer_mime(st->cur_offer, false) : NULL;
    return mime && read_offer_common(wl, primary, st->cur_offer->offer, mime, buf, cap, out_len, KBIT_WL_CLIP_TIMEOUT_MS);
}

static bool sel_write_common(kbit_wl_t *wl, bool primary, const char *utf8) {
    if (!wl || (primary ? (!wl->primary_mgr || !wl->primary_dev) : (!wl->data_dev_mgr || !wl->data_dev))) return false;
    uint32_t serial = wl->last_input_serial ? wl->last_input_serial : wl->ptr_enter_serial;
    if (serial == 0) return false;
    sel_clear_source(wl, primary);
    if (!utf8 || !*utf8) {
        if (primary) zwp_primary_selection_device_v1_set_selection(wl->primary_dev, NULL, serial);
        else wl_data_device_set_selection(wl->data_dev, NULL, serial);
        return kbit_wl_flush(wl);
    }
    size_t len = strlen(utf8);
    char *copy = malloc(len + 1);
    if (!copy) return false;
    memcpy(copy, utf8, len + 1);
    void *src = primary ? (void *)zwp_primary_selection_device_manager_v1_create_source(wl->primary_mgr)
                        : (void *)wl_data_device_manager_create_data_source(wl->data_dev_mgr);
    if (!src) { free(copy); return false; }
    static const char *const mimes[4] = { "text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING" };
    for (int i = 0; i < 4; i++) {
        if (primary) zwp_primary_selection_source_v1_offer(src, mimes[i]);
        else wl_data_source_offer(src, mimes[i]);
    }
    kbit_sel_state_t *st = primary ? &wl->prim : &wl->clip;
    st->source = src; st->text = copy; st->len = len;
    if (primary) {
        zwp_primary_selection_source_v1_add_listener(src, &ps_listener, wl);
        zwp_primary_selection_device_v1_set_selection(wl->primary_dev, src, serial);
    } else {
        wl_data_source_add_listener(src, &ds_listener, wl);
        wl_data_device_set_selection(wl->data_dev, src, serial);
    }
    return kbit_wl_flush(wl);
}

bool kbit_wl_clipboard_read(kbit_wl_t *wl, char *b, size_t c, size_t *o) { return sel_read_common(wl, false, b, c, o); }
bool kbit_wl_clipboard_write(kbit_wl_t *wl, const char *s)               { return sel_write_common(wl, false, s); }
bool kbit_wl_primary_read(kbit_wl_t *wl, char *b, size_t c, size_t *o)   { return sel_read_common(wl, true, b, c, o); }
bool kbit_wl_primary_write(kbit_wl_t *wl, const char *s)                 { return sel_write_common(wl, true, s); }

/* --- xdg-foreign Export --- */

static void exp_handle(void *d, struct zxdg_exported_v2 *e, const char *h) {
    (void)e;
    kbit_wl_t *wl = d;
    if (h && *h) snprintf(wl->export_handle, sizeof(wl->export_handle), "%s", h);
}
static const struct zxdg_exported_v2_listener exp_listener = { exp_handle };

void kbit_wl_unexport_toplevel(kbit_wl_t *wl) {
    if (!wl || !wl->exported) return;
    zxdg_exported_v2_destroy(wl->exported);
    wl->exported = NULL; wl->export_handle[0] = '\0'; wl->needs_flush = true;
}

bool kbit_wl_export_toplevel(kbit_wl_t *wl, char *out, size_t out_sz) {
    if (!wl || !wl->exporter || !wl->surface || !out || out_sz < 16) return false;
    kbit_wl_unexport_toplevel(wl);
    struct wl_event_queue *q = wl_display_create_queue(wl->display);
    if (!q) return false;
    struct zxdg_exporter_v2 *wrap = wl_proxy_create_wrapper(wl->exporter);
    if (!wrap) { wl_event_queue_destroy(q); return false; }
    wl_proxy_set_queue((struct wl_proxy *)wrap, q);
    wl->exported = zxdg_exporter_v2_export_toplevel(wrap, wl->surface);
    wl_proxy_wrapper_destroy(wrap);
    if (!wl->exported) { wl_event_queue_destroy(q); return false; }
    zxdg_exported_v2_add_listener(wl->exported, &exp_listener, wl);
    wl_display_roundtrip_queue(wl->display, q);
    wl_proxy_set_queue((struct wl_proxy *)wl->exported, NULL);
    wl_event_queue_destroy(q);
    int n = wl->export_handle[0] ? snprintf(out, out_sz, "wayland:%s", wl->export_handle) : -1;
    if (n < 0 || (size_t)n >= out_sz) { kbit_wl_unexport_toplevel(wl); return false; }
    return true;
}

/* --- Mode 1 Canvas & Mode 2 CPU Fallback (Shared) --- */

static uint32_t *parent_begin_shm(kbit_wl_t *wl, bool allow_replace, int *pw, int *ph, int *st, int *us) {
    if (!wl || !wl->configured || !wl->shm) return NULL;
    int prefer = (wl->parent_last_slot >= 0) ? (wl->parent_last_slot ^ 1) : -1;
    kbit_shm_buf_t *s = shm_pick(wl, wl->parent_slots, wl->phys_w, wl->phys_h, WL_SHM_FORMAT_XRGB8888, allow_replace, prefer);
    if (!s) return NULL;
    wl->parent_active_slot = (int)(s - wl->parent_slots);
    if (pw) *pw = s->w;
    if (ph) *ph = s->h;
    if (st) *st = s->w;
    if (us) *us = wl->ui_scale;
    return s->pixels;
}

static bool parent_end_shm(kbit_wl_t *wl, bool detach_subs) {
    if (!wl || wl->parent_active_slot < 0 || wl->parent_active_slot >= KBIT_WL_SHM_SLOTS) return false;
    int slot = wl->parent_active_slot;
    kbit_shm_buf_t *s = &wl->parent_slots[slot];
    wl->parent_active_slot = -1;
    if (!s->buf) return false;
    if (detach_subs) {
        sub_detach(&wl->layers[0], false); sub_detach(&wl->layers[1], true); sub_detach(&wl->layers[2], true);
        wl->bg_valid = false;
    }
    const kbit_shm_buf_t *prev = (!wl->configure_pending && !detach_subs &&
                                  wl->parent_last_slot >= 0 && wl->parent_last_slot < KBIT_WL_SHM_SLOTS)
        ? &wl->parent_slots[wl->parent_last_slot] : NULL;
    wl->configure_pending = false;
    attach_shm_surface(wl, wl->surface, wl->parent_vp, s, wl->logical_w, wl->logical_h, &wl->parent_cache, prev);
    wl->parent_last_slot = slot;
    arm_frame(wl, wl->surface);
    wl_surface_commit(wl->surface);
    return kbit_wl_flush(wl);
}

uint32_t *kbit_wl_begin_frame(kbit_wl_t *wl, int *pw, int *ph, int *st, int *us) { return parent_begin_shm(wl, true, pw, ph, st, us); }
bool      kbit_wl_end_frame(kbit_wl_t *wl)                                       { return parent_end_shm(wl, false); }
uint32_t *kbit_wl_sub_begin_cpu(kbit_wl_t *wl, int *pw, int *ph, int *st)        { return parent_begin_shm(wl, false, pw, ph, st, NULL); }
bool      kbit_wl_sub_end_cpu(kbit_wl_t *wl)                                     { return parent_end_shm(wl, true); }

/* --- Mode 2: Zero-CPU-Rasterize Subsurface + Viewporter + Overlay --- */

bool kbit_wl_sub_set_bg(kbit_wl_t *wl, bool checks, uint32_t bg_rgb) {
    if (!wl || !wl->configured || !wl->sub_ready || wl->logical_w <= 0 || wl->logical_h <= 0) return false;
    if (wl->bg_valid && wl->last_bg_checks == checks && wl->last_bg_lw == wl->logical_w &&
        wl->last_bg_lh == wl->logical_h && (checks || wl->last_bg_rgb == bg_rgb)) return true;
    if (!wl->bg_valid || wl->last_bg_checks) shm_free_pair(wl->parent_slots, false);

    int bw = checks ? wl->logical_w : 1, bh = checks ? wl->logical_h : 1;
    kbit_shm_buf_t *bs = shm_pick(wl, wl->parent_slots, bw, bh, WL_SHM_FORMAT_XRGB8888, false, -1);
    if (!bs) return false;
    if (!checks) bs->pixels[0] = 0xFF000000u | (bg_rgb & 0xFFFFFFu);
    else {
        for (int y = 0; y < bh; y++) {
            uint32_t *row = bs->pixels + (size_t)y * (size_t)bw;
            for (int x = 0; x < bw; x++) row[x] = (((x >> 4) ^ (y >> 4)) & 1) ? 0xFFC0C0C0u : 0xFF808080u;
        }
    }
    wl->parent_last_slot = -1;
    attach_shm_surface(wl, wl->surface, wl->parent_vp, bs, wl->logical_w, wl->logical_h, &wl->parent_cache, NULL);
    wl->bg_valid = true; wl->last_bg_checks = checks; wl->last_bg_rgb = bg_rgb;
    wl->last_bg_lw = wl->logical_w; wl->last_bg_lh = wl->logical_h;
    return true;
}

bool kbit_wl_sub_overlay_attached(const kbit_wl_t *wl, int idx) {
    return wl && wl->sub_ready && idx >= 0 && idx < KBIT_WL_SUB_LAYERS - 1 && wl->layers[idx + 1].attached;
}

uint32_t *kbit_wl_sub_begin_overlay(kbit_wl_t *wl, int idx, int pw, int ph, int *st) {
    if (!wl || !wl->sub_ready || idx < 0 || idx >= KBIT_WL_SUB_LAYERS - 1 || pw <= 0 || ph <= 0) return NULL;
    kbit_sub_layer_t *l = &wl->layers[idx + 1];
    if (!l->surf) return NULL;
    shm_reclaim_mismatched(l->slots, pw, ph);
    kbit_shm_buf_t *s = shm_pick(wl, l->slots, pw, ph, WL_SHM_FORMAT_ARGB8888, false, -1);
    if (!s) return NULL;
    memset(s->pixels, 0, s->bytes);
    l->active_slot = (int)(s - l->slots);
    if (st) *st = s->w;
    return s->pixels;
}

bool kbit_wl_sub_commit_overlay(kbit_wl_t *wl, int idx, int lx, int ly, int lw, int lh) {
    if (!wl || !wl->sub_ready || idx < 0 || idx >= KBIT_WL_SUB_LAYERS - 1) return false;
    kbit_sub_layer_t *l = &wl->layers[idx + 1];
    if (l->active_slot < 0 || l->active_slot >= KBIT_WL_SHM_SLOTS) return false;
    kbit_shm_buf_t *s = &l->slots[l->active_slot];
    l->active_slot = -1;
    if (!s->buf || lw <= 0 || lh <= 0) return false;
    s->busy = true; l->attached = true;
    wl_surface_attach(l->surf, s->buf, 0, 0);
    if (!l->state_valid || l->dst_w != lw || l->dst_h != lh) { wp_viewport_set_destination(l->vp, lw, lh); l->dst_w = lw; l->dst_h = lh; }
    if (!l->state_valid || l->pos_x != lx || l->pos_y != ly) { wl_subsurface_set_position(l->sub, lx, ly); l->pos_x = lx; l->pos_y = ly; }
    l->state_valid = true;
    wl_surface_damage_buffer(l->surf, 0, 0, s->w, s->h);
    wl_surface_commit(l->surf);
    return true;
}

void kbit_wl_sub_hide_overlay(kbit_wl_t *wl, int idx) {
    if (wl && wl->sub_ready && idx >= 0 && idx < KBIT_WL_SUB_LAYERS - 1) sub_detach(&wl->layers[idx + 1], true);
}

bool kbit_wl_sub_present(kbit_wl_t *wl, const kbit_wl_content_t *c) {
    if (!wl || !wl->configured || !wl->sub_ready) return false;
    wl->configure_pending = false;
    kbit_sub_layer_t *il = &wl->layers[0];
    if (!c || !c->visible || c->gen == 0) {
        bool rel = (!c || c->gen == 0);
        sub_detach(il, rel);
        if (rel) { KBIT_D(wl->img_buf, wl_buffer_destroy); wl->img_buf = NULL; wl->bound_img_gen = 0; }
        arm_frame(wl, wl->surface); wl_surface_commit(wl->surface);
        return kbit_wl_flush(wl);
    }
    if (c->buf_w <= 0 || c->buf_h <= 0 || c->buf_w > KBIT_WL_FIXED_MAX_INT || c->buf_h > KBIT_WL_FIXED_MAX_INT ||
        c->dst_w <= 0 || c->dst_h <= 0 || !isfinite(c->src_x) || !isfinite(c->src_y) ||
        !isfinite(c->src_w) || !isfinite(c->src_h)) return false;

    uint32_t fmt = (c->fmt == KBIT_PIX_ARGB8888) ? WL_SHM_FORMAT_ARGB8888 : WL_SHM_FORMAT_XRGB8888;
    struct wl_buffer *old_b = NULL;
    if (c->gen != wl->bound_img_gen) {
        struct wl_buffer *nb = NULL;
        if (c->shm_fd >= 0 && c->bytes > 0) {
            shm_free_pair(il->slots, false);
            if (!(nb = shm_wrap_fd(wl, c->shm_fd, c->bytes, c->buf_w, c->buf_h, fmt))) return false;
            old_b = wl->img_buf; wl->img_buf = nb;
        } else if (c->pixels) {
            kbit_shm_buf_t *s = shm_pick(wl, il->slots, c->buf_w, c->buf_h, fmt, false, -1);
            if (!s) return false;
            old_b = wl->img_buf; wl->img_buf = NULL;
            wl->anim_cur = (s == &il->slots[1]) ? 1 : 0;
            memcpy(s->pixels, c->pixels, (size_t)c->buf_w * (size_t)c->buf_h * 4u);
            s->busy = true; nb = s->buf;
        } else return false;
        wl->bound_img_gen = c->gen; il->attached = true;
        wl_surface_attach(il->surf, nb, 0, 0);
        wl_surface_damage_buffer(il->surf, 0, 0, c->buf_w, c->buf_h);
    } else if (!il->attached) {
        struct wl_buffer *ab = wl->img_buf ? wl->img_buf : il->slots[wl->anim_cur].buf;
        if (!ab) return false;
        if (!wl->img_buf) { il->slots[wl->anim_cur].busy = true; wl_surface_damage_buffer(il->surf, 0, 0, c->buf_w, c->buf_h); }
        il->attached = true; wl_surface_attach(il->surf, ab, 0, 0);
    }

    int tr = (c->wl_transform >= 0 && c->wl_transform <= 7) ? c->wl_transform : 0;
    wl_fixed_t mx = wl_fixed_from_int((tr & 1) ? c->buf_h : c->buf_w);
    wl_fixed_t my = wl_fixed_from_int((tr & 1) ? c->buf_w : c->buf_h);
    wl_fixed_t fx0 = clamp_fx(c->src_x, 0, mx - 1), fy0 = clamp_fx(c->src_y, 0, my - 1);
    wl_fixed_t fx1 = clamp_fx(c->src_x + c->src_w, fx0 + 1, mx), fy1 = clamp_fx(c->src_y + c->src_h, fy0 + 1, my);
    wl_fixed_t sw = fx1 - fx0, sh = fy1 - fy0;

    if (!il->state_valid || il->transform != tr) { wl_surface_set_buffer_transform(il->surf, tr); il->transform = tr; }
    if (!il->state_valid || il->sx != fx0 || il->sy != fy0 || il->sw != sw || il->sh != sh) {
        wp_viewport_set_source(il->vp, fx0, fy0, sw, sh); il->sx = fx0; il->sy = fy0; il->sw = sw; il->sh = sh;
    }
    if (!il->state_valid || il->dst_w != c->dst_w || il->dst_h != c->dst_h) {
        wp_viewport_set_destination(il->vp, c->dst_w, c->dst_h); il->dst_w = c->dst_w; il->dst_h = c->dst_h;
    }
    if (!il->state_valid || il->pos_x != c->dst_x || il->pos_y != c->dst_y) {
        wl_subsurface_set_position(il->sub, c->dst_x, c->dst_y); il->pos_x = c->dst_x; il->pos_y = c->dst_y;
    }
    il->state_valid = true;
    set_opaque_cached(wl, il->surf, c->fmt == KBIT_PIX_XRGB8888 ? c->dst_w : 0,
                      c->fmt == KBIT_PIX_XRGB8888 ? c->dst_h : 0, &il->op_w, &il->op_h);
    wl_surface_damage(il->surf, 0, 0, c->dst_w, c->dst_h);
    arm_frame(wl, il->surf); wl_surface_commit(il->surf); wl_surface_commit(wl->surface);
    KBIT_D(old_b, wl_buffer_destroy);
    return kbit_wl_flush(wl);
}
