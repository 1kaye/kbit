#include "kbit_wl.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/input-event-codes.h>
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
#define KBIT_WL_SHM_SLOTS       2
#define KBIT_WL_SUB_LAYERS      3   /* 0 = content, 1 = overlay 0, 2 = overlay 1 */
#define KBIT_WL_DROP_MAX_BYTES  (256u * 1024u)
#define KBIT_WL_DROP_TIMEOUT_MS 500
#define KBIT_WL_CLIP_TIMEOUT_MS 300

#define KBIT_D(p, fn) do { if (p) fn(p); } while (0)

typedef struct kbit_shm_buf {
    struct wl_buffer *buf;
    uint32_t *pixels;
    size_t bytes;
    int w;
    int h;
    uint32_t fmt;
    bool busy;
    bool destroy_on_release;
} kbit_shm_buf_t;

typedef struct kbit_sub_layer {
    struct wl_surface *surf;
    struct wl_subsurface *sub;
    struct wp_viewport *vp;
    kbit_shm_buf_t slots[KBIT_WL_SHM_SLOTS];
    int active_slot;
    bool attached;
} kbit_sub_layer_t;

typedef struct kbit_offer_node {
    struct wl_data_offer *offer;
    bool has_uri_list;
    bool has_utf8;
    bool has_plain;
    struct kbit_offer_node *next;
} kbit_offer_node_t;

typedef struct kbit_prim_offer_node {
    struct zwp_primary_selection_offer_v1 *offer;
    bool has_uri_list;
    bool has_utf8;
    bool has_plain;
    struct kbit_prim_offer_node *next;
} kbit_prim_offer_node_t;

struct kbit_popup {
    kbit_wl_t *wl;
    struct wl_surface *surface;
    struct xdg_surface *xdg_surf;
    struct xdg_popup *popup;
    struct wp_viewport *vp;
    kbit_shm_buf_t shm;
    int logical_w;
    int logical_h;
    int phys_w;
    int phys_h;
    int anchor_x;
    int anchor_y;
    int anchor_w;
    int anchor_h;
    int pending_w;
    int pending_h;
    bool configured;
    bool dismissed;
    bool attached;
    bool pending_present;
    struct kbit_popup *next;
};

struct kbit_wl {
    /* Core Wayland globals */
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

    /* Toplevel, surface, decoration, scaling, export */
    struct wl_surface *surface;
    struct xdg_surface *xdg_surf;
    struct xdg_toplevel *toplevel;
    struct zxdg_toplevel_decoration_v1 *deco;
    struct wp_viewport *parent_vp;
    struct wp_fractional_scale_v1 *frac_scale;
    struct zxdg_exported_v2 *exported;
    char export_handle[128];
    struct wl_callback *frame_cb;

    /* Subsurface scene stack (Mode 2) */
    struct wl_region *empty_reg;
    struct wl_buffer *img_buf;
    kbit_sub_layer_t layers[KBIT_WL_SUB_LAYERS];
    uint64_t bound_img_gen;
    int anim_cur;
    bool sub_mode;
    bool sub_ready;
    bool bg_valid;
    bool last_bg_checks;
    uint32_t last_bg_rgb;
    int last_bg_lw;
    int last_bg_lh;

    /* Parent 2-slot SHM ring (Mode 1 canvas + Mode 2 bg/checks/CPU fallback) */
    kbit_shm_buf_t parent_slots[KBIT_WL_SHM_SLOTS];
    int parent_active_slot;

    /* Input devices */
    struct wl_keyboard *keyboard;
    struct wl_pointer *pointer;
    struct wp_cursor_shape_device_v1 *cursor_shape_dev;
    struct wl_data_device *data_dev;
    struct zwp_primary_selection_device_v1 *primary_dev;
    uint32_t data_dev_mgr_ver;
    bool want_data_dev;
    bool enable_dnd;

    /* Lazy cursor-theme fallback (allocated only if cursor_shape_mgr == NULL) */
    struct wl_cursor_theme *cursor_theme;
    struct wl_surface *cursor_surf;
    int cursor_theme_scale;
    kbit_cursor_t want_cursor;
    kbit_cursor_t active_cursor;

    /* XKB keyboard & repeat state */
    struct xkb_context *xkb_ctx;
    struct xkb_keymap *xkb_keymap;
    struct xkb_state *xkb_state;
    uint32_t mods;
    int repeat_rate;
    int repeat_delay;
    bool repeating;
    uint32_t repeat_keycode;
    int64_t repeat_next_ms;

    /* Pointer state */
    bool ptr_inside;
    bool dragging;
    uint32_t ptr_down_mask;
    uint32_t ptr_enter_serial;
    uint32_t last_btn_serial;
    uint32_t last_input_serial;
    double ptr_lx;
    double ptr_ly;
    int ptr_px;
    int ptr_py;
    double scroll_accum;
    double scroll_accum_x;

    /* Tracked data offers (clipboard + DnD) & owned clipboard source */
    kbit_offer_node_t *offers;
    kbit_offer_node_t *sel_offer;
    kbit_offer_node_t *dnd_offer;
    uint32_t dnd_serial;
    struct wl_data_source *sel_source;
    char *sel_text;
    size_t sel_len;

    /* Tracked primary-selection offers & owned source */
    kbit_prim_offer_node_t *prim_offers;
    kbit_prim_offer_node_t *prim_offer;
    struct zwp_primary_selection_source_v1 *prim_source;
    char *prim_text;
    size_t prim_len;

    /* Text input (IME, zwp_text_input_v3) */
    struct zwp_text_input_v3 *text_input;
    struct wl_surface *ti_surface;
    uint32_t ti_commit_serial;
    bool ti_want_enabled;
    int ti_want_x;
    int ti_want_y;
    int ti_want_w;
    int ti_want_h;
    bool ti_sent_enabled;
    bool ti_sent_has_rect;
    int ti_sent_x;
    int ti_sent_y;
    int ti_sent_w;
    int ti_sent_h;
    bool ti_preedit_active;
    char *ti_pending_preedit;
    int32_t ti_pending_c0;
    int32_t ti_pending_c1;
    bool ti_has_preedit;
    char *ti_pending_commit;
    bool ti_has_commit;

    /* Optional child xdg_popup surfaces (cleaned up on kbit_wl_destroy) */
    kbit_popup_t *popups;
    bool destroying;

    /* Geometry & scaling */
    int init_w;
    int init_h;
    int min_w;
    int min_h;
    int max_w;
    int max_h;
    int logical_w;
    int logical_h;
    int pending_w;
    int pending_h;
    int phys_w;
    int phys_h;
    int scale_120;
    int int_scale;
    int ui_scale;
    int last_rep_pw;
    int last_rep_ph;
    int last_rep_s120;
    int last_rep_ui;

    /* Window & protocol state */
    bool configured;
    bool configure_pending;
    bool frame_pending;
    bool needs_flush;
    bool read_prepared;
    bool uses_csd;
    bool fullscreen;
    bool pending_fs;
    bool maximized;
    bool pending_max;

    /* User callbacks */
    kbit_wl_callbacks_t cbs;
    void *ud;
};

static int64_t now_mono_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000LL + (int64_t)(ts.tv_nsec / 1000000L);
}

static inline int clamp_dim(int v, int fb) {
    if (v <= 0) v = fb;
    if (v < KBIT_WL_MIN_DIM) return KBIT_WL_MIN_DIM;
    if (v > KBIT_WL_MAX_DIM) return KBIT_WL_MAX_DIM;
    return v;
}

static inline wl_fixed_t clamp_fx(double v, wl_fixed_t lo, wl_fixed_t hi) {
    wl_fixed_t f = wl_fixed_from_double(v);
    if (f < lo) return lo;
    if (f > hi) return hi;
    return f;
}

/* --- SHM helpers (memfd_create + mmap + instant munmap reclaim) --- */

static void shm_destroy(kbit_shm_buf_t *s) {
    if (!s) return;
    KBIT_D(s->buf, wl_buffer_destroy);
    s->buf = NULL;
    if (s->pixels && s->bytes > 0) {
        munmap(s->pixels, s->bytes);
        s->pixels = NULL;
    }
    s->bytes = 0;
    s->w = 0;
    s->h = 0;
    s->fmt = 0;
    s->busy = false;
    s->destroy_on_release = false;
}

static void shm_free_pair(kbit_shm_buf_t sl[KBIT_WL_SHM_SLOTS], bool force) {
    for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
        if (!sl[i].buf) continue;
        if (!force && sl[i].busy) sl[i].destroy_on_release = true;
        else shm_destroy(&sl[i]);
    }
}

static void shm_reclaim_parent_mismatched(kbit_wl_t *wl) {
    if (wl->sub_mode) return;
    for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
        kbit_shm_buf_t *s = &wl->parent_slots[i];
        if (!s->buf) continue;
        if (s->w != wl->phys_w || s->h != wl->phys_h) {
            if (s->busy) s->destroy_on_release = true;
            else shm_destroy(s);
        }
    }
}

static void buf_release(void *data, struct wl_buffer *buf) {
    (void)buf;
    kbit_shm_buf_t *s = data;
    s->busy = false;
    if (s->destroy_on_release) shm_destroy(s);
}

static const struct wl_buffer_listener buf_listener = {
    .release = buf_release,
};

static struct wl_buffer *shm_wrap_fd(kbit_wl_t *wl, int fd, size_t bytes,
                                     int w, int h, uint32_t fmt) {
    if (!wl || !wl->shm || fd < 0 || w <= 0 || h <= 0) return NULL;
    uint64_t stride = (uint64_t)w * 4ULL;
    uint64_t need = stride * (uint64_t)h;
    if (stride > (uint64_t)INT32_MAX || need == 0 || bytes < need ||
        bytes > (size_t)INT32_MAX) {
        return NULL;
    }
    struct wl_shm_pool *pool = wl_shm_create_pool(wl->shm, fd, (int32_t)bytes);
    if (!pool) return NULL;
    struct wl_buffer *buf = wl_shm_pool_create_buffer(
        pool, 0, w, h, (int32_t)stride, fmt);
    wl_shm_pool_destroy(pool);
    return buf;
}

static bool shm_alloc_slot(kbit_wl_t *wl, kbit_shm_buf_t *s,
                           int w, int h, uint32_t fmt) {
    shm_destroy(s);
    if (!wl || !wl->shm || w < KBIT_WL_MIN_DIM || h < KBIT_WL_MIN_DIM ||
        w > KBIT_WL_MAX_DIM || h > KBIT_WL_MAX_DIM) {
        return false;
    }
    uint64_t stride = (uint64_t)w * 4ULL;
    uint64_t bytes = stride * (uint64_t)h;
    if (stride > (uint64_t)INT32_MAX || bytes == 0 ||
        bytes > (uint64_t)INT32_MAX) {
        return false;
    }

    int fd = memfd_create("kbit-shm", MFD_CLOEXEC);
    if (fd < 0) return false;
    if (ftruncate(fd, (off_t)bytes) != 0) {
        close(fd);
        return false;
    }
    void *mem = mmap(NULL, (size_t)bytes, PROT_READ | PROT_WRITE,
                     MAP_SHARED, fd, 0);
    if (mem == MAP_FAILED) {
        close(fd);
        return false;
    }
    struct wl_buffer *buf = shm_wrap_fd(wl, fd, (size_t)bytes, w, h, fmt);
    close(fd);
    if (!buf) {
        munmap(mem, (size_t)bytes);
        return false;
    }

    wl_buffer_add_listener(buf, &buf_listener, s);
    s->buf = buf;
    s->pixels = (uint32_t *)mem;
    s->bytes = (size_t)bytes;
    s->w = w;
    s->h = h;
    s->fmt = fmt;
    s->busy = false;
    s->destroy_on_release = false;
    return true;
}

static kbit_shm_buf_t *shm_pick(kbit_wl_t *wl,
                                kbit_shm_buf_t sl[KBIT_WL_SHM_SLOTS],
                                int w, int h, uint32_t fmt,
                                bool allow_replace_mismatched) {
    if (!wl || w < KBIT_WL_MIN_DIM || h < KBIT_WL_MIN_DIM ||
        w > KBIT_WL_MAX_DIM || h > KBIT_WL_MAX_DIM) {
        return NULL;
    }
    int chosen = -1;
    /* Prefer a free slot already matching (w, h, fmt) */
    for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
        if (!sl[i].busy && sl[i].buf && sl[i].w == w && sl[i].h == h &&
            sl[i].fmt == fmt) {
            chosen = i;
            break;
        }
    }
    /* Else pick any free slot */
    if (chosen < 0) {
        for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
            if (!sl[i].busy) {
                chosen = i;
                break;
            }
        }
    }
    /* Optional fallback during rapid resize when both slots are busy */
    if (chosen < 0 && allow_replace_mismatched) {
        for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
            if (sl[i].w != w || sl[i].h != h || sl[i].fmt != fmt) {
                chosen = i;
                break;
            }
        }
    }
    if (chosen < 0) return NULL;
    kbit_shm_buf_t *s = &sl[chosen];
    if (!s->buf || s->w != w || s->h != h || s->fmt != fmt) {
        if (!shm_alloc_slot(wl, s, w, h, fmt)) return NULL;
    }
    return s;
}

/* --- Geometry & Scaling --- */

static void update_ptr_phys(kbit_wl_t *wl) {
    if (wl->logical_w > 0 && wl->logical_h > 0) {
        double sx = (double)wl->phys_w / (double)wl->logical_w;
        double sy = (double)wl->phys_h / (double)wl->logical_h;
        wl->ptr_px = (int)(wl->ptr_lx * sx + 0.5);
        wl->ptr_py = (int)(wl->ptr_ly * sy + 0.5);
    } else {
        wl->ptr_px = (int)wl->ptr_lx;
        wl->ptr_py = (int)wl->ptr_ly;
    }
}

static void recompute_dims(kbit_wl_t *wl) {
    int lw = clamp_dim(wl->logical_w, wl->init_w);
    int lh = clamp_dim(wl->logical_h, wl->init_h);
    wl->logical_w = lw;
    wl->logical_h = lh;

    if (wl->parent_vp && wl->frac_scale) {
        int s120 = wl->scale_120;
        if (s120 < 60) s120 = 120;
        if (s120 > 1920) s120 = 1920;
        wl->scale_120 = s120;
        int pw = (int)(((int64_t)lw * s120 + 60) / 120);
        int ph = (int)(((int64_t)lh * s120 + 60) / 120);
        wl->phys_w = clamp_dim(pw, 1);
        wl->phys_h = clamp_dim(ph, 1);
        int us = (s120 + 60) / 120;
        if (us < 1) us = 1;
        if (us > 16) us = 16;
        wl->ui_scale = us;
    } else {
        int sc = wl->int_scale;
        if (sc < 1) sc = 1;
        if (sc > 16) sc = 16;
        wl->int_scale = sc;
        wl->scale_120 = sc * 120;
        wl->ui_scale = sc;
        wl->phys_w = clamp_dim(lw * sc, 1);
        wl->phys_h = clamp_dim(lh * sc, 1);
    }
    update_ptr_phys(wl);
}

static void notify_resize_if_changed(kbit_wl_t *wl, bool force) {
    if (!wl->configured) return;
    bool chg = force || wl->phys_w != wl->last_rep_pw ||
               wl->phys_h != wl->last_rep_ph ||
               wl->scale_120 != wl->last_rep_s120 ||
               wl->ui_scale != wl->last_rep_ui;
    if (!chg) return;
    wl->last_rep_pw = wl->phys_w;
    wl->last_rep_ph = wl->phys_h;
    wl->last_rep_s120 = wl->scale_120;
    wl->last_rep_ui = wl->ui_scale;
    if (wl->cbs.on_resize) {
        wl->cbs.on_resize(wl->ud, wl->phys_w, wl->phys_h,
                          wl->scale_120, wl->ui_scale);
    }
}

/* --- Cursor (cursor-shape-v1 with lazy wayland-cursor fallback) --- */

static enum wp_cursor_shape_device_v1_shape cursor_to_shape(kbit_cursor_t c) {
    switch (c) {
    case KBIT_CURSOR_POINTER:     return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_POINTER;
    case KBIT_CURSOR_TEXT:        return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_TEXT;
    case KBIT_CURSOR_GRABBING:    return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_GRABBING;
    case KBIT_CURSOR_EW_RESIZE:   return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_EW_RESIZE;
    case KBIT_CURSOR_NS_RESIZE:   return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NS_RESIZE;
    case KBIT_CURSOR_NWSE_RESIZE: return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NWSE_RESIZE;
    case KBIT_CURSOR_NESW_RESIZE: return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NESW_RESIZE;
    case KBIT_CURSOR_GRAB:        return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_GRAB;
    case KBIT_CURSOR_COL_RESIZE:  return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_COL_RESIZE;
    case KBIT_CURSOR_ROW_RESIZE:  return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_ROW_RESIZE;
    case KBIT_CURSOR_CROSSHAIR:   return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_CROSSHAIR;
    case KBIT_CURSOR_NOT_ALLOWED: return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_NOT_ALLOWED;
    case KBIT_CURSOR_DEFAULT:
    default:                      return WP_CURSOR_SHAPE_DEVICE_V1_SHAPE_DEFAULT;
    }
}

static struct wl_cursor *lookup_fallback_cursor(struct wl_cursor_theme *th,
                                                kbit_cursor_t c) {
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
    if (!wl->pointer || !wl->ptr_inside || wl->ptr_enter_serial == 0) return;
    if (!force && wl->active_cursor == want) return;

    if (wl->cursor_shape_mgr) {
        if (!wl->cursor_shape_dev) {
            wl->cursor_shape_dev = wp_cursor_shape_manager_v1_get_pointer(
                wl->cursor_shape_mgr, wl->pointer);
        }
        if (wl->cursor_shape_dev) {
            wp_cursor_shape_device_v1_set_shape(
                wl->cursor_shape_dev, wl->ptr_enter_serial,
                cursor_to_shape(want));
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
    if (!wl->cursor_surf && wl->compositor) {
        wl->cursor_surf = wl_compositor_create_surface(wl->compositor);
    }
    if (!wl->cursor_theme || !wl->cursor_surf) return;

    struct wl_cursor *cur = lookup_fallback_cursor(wl->cursor_theme, want);
    if (!cur || cur->image_count == 0) return;
    struct wl_cursor_image *ci = cur->images[0];
    struct wl_buffer *cbuf = wl_cursor_image_get_buffer(ci);
    if (!cbuf) return;

    wl_surface_set_buffer_scale(wl->cursor_surf, sc);
    wl_pointer_set_cursor(wl->pointer, wl->ptr_enter_serial, wl->cursor_surf,
                          (int32_t)(ci->hotspot_x / (uint32_t)sc),
                          (int32_t)(ci->hotspot_y / (uint32_t)sc));
    wl_surface_attach(wl->cursor_surf, cbuf, 0, 0);
    wl_surface_damage_buffer(wl->cursor_surf, 0, 0,
                             (int32_t)ci->width, (int32_t)ci->height);
    wl_surface_commit(wl->cursor_surf);
    wl->active_cursor = want;
}

/* --- Surface preferred_buffer_scale (integer fallback on compositor v6+) --- */

static void surf_enter(void *data, struct wl_surface *surf,
                       struct wl_output *output) {
    (void)data; (void)surf; (void)output;
}

static void surf_leave(void *data, struct wl_surface *surf,
                       struct wl_output *output) {
    (void)data; (void)surf; (void)output;
}

static void surf_preferred_scale(void *data, struct wl_surface *surf,
                                 int32_t factor) {
    (void)surf;
    kbit_wl_t *wl = data;
    if (factor < 1 || factor > 16 || factor == wl->int_scale) return;
    wl->int_scale = factor;
    if (!wl->frac_scale) {
        recompute_dims(wl);
        shm_reclaim_parent_mismatched(wl);
        if (wl->configured) {
            wl->configure_pending = true;
            notify_resize_if_changed(wl, false);
        }
    }
}

static void surf_preferred_transform(void *data, struct wl_surface *surf,
                                     uint32_t transform) {
    (void)data; (void)surf; (void)transform;
}

static const struct wl_surface_listener surf_listener = {
    .enter = surf_enter,
    .leave = surf_leave,
    .preferred_buffer_scale = surf_preferred_scale,
    .preferred_buffer_transform = surf_preferred_transform,
};

/* --- Fractional scale, Decoration, XDG Shell --- */

static void frac_preferred_scale(void *data, struct wp_fractional_scale_v1 *fs,
                                 uint32_t scale) {
    (void)fs;
    kbit_wl_t *wl = data;
    int s120 = (scale < 60) ? 120 : (scale > 1920 ? 1920 : (int)scale);
    if (s120 == wl->scale_120) return;
    wl->scale_120 = s120;
    recompute_dims(wl);
    shm_reclaim_parent_mismatched(wl);
    if (wl->configured) {
        wl->configure_pending = true;
        notify_resize_if_changed(wl, false);
    }
}

static const struct wp_fractional_scale_v1_listener frac_listener = {
    .preferred_scale = frac_preferred_scale,
};

static void deco_configure(void *data,
                           struct zxdg_toplevel_decoration_v1 *deco,
                           uint32_t mode) {
    (void)deco;
    kbit_wl_t *wl = data;
    bool csd = (mode == ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE);
    if (csd != wl->uses_csd) {
        wl->uses_csd = csd;
        if (wl->configured) {
            wl->configure_pending = true;
            notify_resize_if_changed(wl, true);
        }
    }
}

static const struct zxdg_toplevel_decoration_v1_listener deco_listener = {
    .configure = deco_configure,
};

static void wm_ping(void *data, struct xdg_wm_base *wm, uint32_t serial) {
    (void)data;
    xdg_wm_base_pong(wm, serial);
}

static const struct xdg_wm_base_listener wm_listener = {
    .ping = wm_ping,
};

static void xdg_surf_configure(void *data, struct xdg_surface *sf,
                               uint32_t serial) {
    kbit_wl_t *wl = data;
    xdg_surface_ack_configure(sf, serial);

    int nw = clamp_dim(wl->pending_w > 0 ? wl->pending_w : wl->logical_w,
                       wl->init_w);
    int nh = clamp_dim(wl->pending_h > 0 ? wl->pending_h : wl->logical_h,
                       wl->init_h);
    bool first_cfg = !wl->configured;
    bool logical_chg = (nw != wl->logical_w || nh != wl->logical_h);

    wl->logical_w = nw;
    wl->logical_h = nh;
    wl->fullscreen = wl->pending_fs;
    wl->maximized = wl->pending_max;
    recompute_dims(wl);
    shm_reclaim_parent_mismatched(wl);

    wl->configured = true;
    wl->configure_pending = true;
    notify_resize_if_changed(wl, first_cfg || logical_chg);
}

static const struct xdg_surface_listener xdg_surf_listener = {
    .configure = xdg_surf_configure,
};

static void tl_configure(void *data, struct xdg_toplevel *tl,
                         int32_t w, int32_t h, struct wl_array *states) {
    (void)tl;
    kbit_wl_t *wl = data;
    wl->pending_w = w;
    wl->pending_h = h;
    wl->pending_fs = false;
    wl->pending_max = false;
    uint32_t *st;
    wl_array_for_each(st, states) {
        if (*st == XDG_TOPLEVEL_STATE_FULLSCREEN) wl->pending_fs = true;
        else if (*st == XDG_TOPLEVEL_STATE_MAXIMIZED) wl->pending_max = true;
    }
}

static void tl_close(void *data, struct xdg_toplevel *tl) {
    (void)tl;
    kbit_wl_t *wl = data;
    if (wl->cbs.on_close) wl->cbs.on_close(wl->ud);
}

static const struct xdg_toplevel_listener tl_listener = {
    .configure = tl_configure,
    .close = tl_close,
};

/* --- Keyboard (xkbcommon + UTF-8 + UTF-32 + repeat) --- */

static void dispatch_keycode(kbit_wl_t *wl, uint32_t keycode) {
    if (!wl->xkb_state || !wl->cbs.on_key) return;
    xkb_keysym_t sym = xkb_state_key_get_one_sym(wl->xkb_state, keycode);
    uint32_t utf32 = xkb_state_key_get_utf32(wl->xkb_state, keycode);
    char utf8[32] = {0};
    int n = xkb_state_key_get_utf8(wl->xkb_state, keycode, utf8, sizeof(utf8));
    if (n < 0 || (size_t)n >= sizeof(utf8)) utf8[0] = '\0';
    wl->cbs.on_key(wl->ud, (uint32_t)sym, utf32, wl->mods, utf8);
}

static void kbd_keymap(void *data, struct wl_keyboard *kbd, uint32_t format,
                       int32_t fd, uint32_t size) {
    (void)kbd;
    kbit_wl_t *wl = data;
    if (format != WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1 || size == 0) {
        close(fd);
        return;
    }
    char *map_str = mmap(NULL, size, PROT_READ, MAP_PRIVATE, fd, 0);
    close(fd);
    if (map_str == MAP_FAILED) return;

    if (!wl->xkb_ctx) wl->xkb_ctx = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    struct xkb_keymap *km = wl->xkb_ctx
        ? xkb_keymap_new_from_string(wl->xkb_ctx, map_str,
                                     XKB_KEYMAP_FORMAT_TEXT_V1,
                                     XKB_KEYMAP_COMPILE_NO_FLAGS)
        : NULL;
    munmap(map_str, size);
    if (!km) return;

    struct xkb_state *st = xkb_state_new(km);
    if (!st) {
        xkb_keymap_unref(km);
        return;
    }
    KBIT_D(wl->xkb_state, xkb_state_unref);
    KBIT_D(wl->xkb_keymap, xkb_keymap_unref);
    wl->xkb_keymap = km;
    wl->xkb_state = st;
}

static void kbd_enter(void *data, struct wl_keyboard *kbd, uint32_t serial,
                      struct wl_surface *surf, struct wl_array *keys) {
    (void)data; (void)kbd; (void)serial; (void)surf; (void)keys;
}

static void kbd_leave(void *data, struct wl_keyboard *kbd, uint32_t serial,
                      struct wl_surface *surf) {
    (void)kbd; (void)serial; (void)surf;
    kbit_wl_t *wl = data;
    wl->repeating = false;
    wl->mods = 0;
}

static void kbd_key(void *data, struct wl_keyboard *kbd, uint32_t serial,
                    uint32_t time_ms, uint32_t key, uint32_t state) {
    (void)kbd; (void)time_ms;
    kbit_wl_t *wl = data;
    uint32_t kc = key + 8;

    if (state == WL_KEYBOARD_KEY_STATE_RELEASED) {
        if (wl->repeating && wl->repeat_keycode == kc) wl->repeating = false;
        return;
    }
    if (state != WL_KEYBOARD_KEY_STATE_PRESSED) return;
    wl->last_input_serial = serial;

    dispatch_keycode(wl, kc);
    if (wl->xkb_keymap && xkb_keymap_key_repeats(wl->xkb_keymap, kc) &&
        wl->repeat_rate > 0) {
        wl->repeating = true;
        wl->repeat_keycode = kc;
        wl->repeat_next_ms = now_mono_ms() +
                             (wl->repeat_delay > 0 ? wl->repeat_delay : 300);
    } else {
        wl->repeating = false;
    }
}

static void kbd_modifiers(void *data, struct wl_keyboard *kbd, uint32_t serial,
                          uint32_t depressed, uint32_t latched,
                          uint32_t locked, uint32_t group) {
    (void)kbd; (void)serial;
    kbit_wl_t *wl = data;
    if (!wl->xkb_state) return;
    xkb_state_update_mask(wl->xkb_state, depressed, latched, locked, 0, 0, group);

    uint32_t m = 0;
    if (xkb_state_mod_name_is_active(wl->xkb_state, XKB_MOD_NAME_SHIFT,
                                     XKB_STATE_MODS_EFFECTIVE) > 0) m |= KBIT_MOD_SHIFT;
    if (xkb_state_mod_name_is_active(wl->xkb_state, XKB_MOD_NAME_CTRL,
                                     XKB_STATE_MODS_EFFECTIVE) > 0) m |= KBIT_MOD_CTRL;
    if (xkb_state_mod_name_is_active(wl->xkb_state, XKB_MOD_NAME_ALT,
                                     XKB_STATE_MODS_EFFECTIVE) > 0) m |= KBIT_MOD_ALT;
    if (xkb_state_mod_name_is_active(wl->xkb_state, XKB_MOD_NAME_LOGO,
                                     XKB_STATE_MODS_EFFECTIVE) > 0) m |= KBIT_MOD_LOGO;
    wl->mods = m;
}

static void kbd_repeat_info(void *data, struct wl_keyboard *kbd,
                            int32_t rate, int32_t delay) {
    (void)kbd;
    kbit_wl_t *wl = data;
    wl->repeat_rate = rate;
    wl->repeat_delay = delay > 0 ? delay : 300;
}

static const struct wl_keyboard_listener kbd_listener = {
    .keymap = kbd_keymap,
    .enter = kbd_enter,
    .leave = kbd_leave,
    .key = kbd_key,
    .modifiers = kbd_modifiers,
    .repeat_info = kbd_repeat_info,
};

/* --- Pointer --- */

static uint32_t ptr_btn_bit(uint32_t button) {
    if (button >= BTN_LEFT && button < BTN_LEFT + 32u) {
        return 1u << (button - BTN_LEFT);
    }
    return 0u;
}

static void flush_scroll(kbit_wl_t *wl) {
    if (wl->scroll_accum_x == 0.0 && wl->scroll_accum == 0.0) return;
    double dx = wl->scroll_accum_x;
    double dy = wl->scroll_accum;
    wl->scroll_accum_x = 0.0;
    wl->scroll_accum = 0.0;
    double sx = wl->logical_w > 0 ? (double)wl->phys_w / (double)wl->logical_w : 1.0;
    double sy = wl->logical_h > 0 ? (double)wl->phys_h / (double)wl->logical_h : 1.0;
    double px = wl->ptr_lx * sx;
    double py = wl->ptr_ly * sy;
    if (wl->cbs.on_scroll_xy) {
        wl->cbs.on_scroll_xy(wl->ud, dx, dy, px, py);
    } else if (dy != 0.0 && wl->cbs.on_scroll) {
        wl->cbs.on_scroll(wl->ud, dy, px, py);
    }
}

static void ptr_enter(void *data, struct wl_pointer *ptr, uint32_t serial,
                      struct wl_surface *surf, wl_fixed_t sx, wl_fixed_t sy) {
    (void)ptr; (void)surf;
    kbit_wl_t *wl = data;
    wl->ptr_inside = true;
    wl->ptr_enter_serial = serial;
    wl->ptr_lx = wl_fixed_to_double(sx);
    wl->ptr_ly = wl_fixed_to_double(sy);
    update_ptr_phys(wl);
    kbit_cursor_t want = (wl->dragging && wl->cbs.on_pointer_drag)
        ? KBIT_CURSOR_GRABBING : wl->want_cursor;
    apply_cursor(wl, want, true);
    if (wl->cbs.on_pointer_move) {
        wl->cbs.on_pointer_move(wl->ud, wl->ptr_px, wl->ptr_py);
    }
}

static void ptr_leave(void *data, struct wl_pointer *ptr, uint32_t serial,
                      struct wl_surface *surf) {
    (void)ptr; (void)serial; (void)surf;
    kbit_wl_t *wl = data;
    wl->ptr_inside = false;
    wl->dragging = false;
    wl->ptr_down_mask = 0;
    wl->ptr_enter_serial = 0;
    wl->scroll_accum = 0.0;
    wl->scroll_accum_x = 0.0;
    if (wl->cbs.on_pointer_leave) wl->cbs.on_pointer_leave(wl->ud);
}

static void ptr_motion(void *data, struct wl_pointer *ptr, uint32_t time_ms,
                       wl_fixed_t sx, wl_fixed_t sy) {
    (void)ptr; (void)time_ms;
    kbit_wl_t *wl = data;
    double nx = wl_fixed_to_double(sx);
    double ny = wl_fixed_to_double(sy);
    if (wl->dragging && wl->cbs.on_pointer_drag) {
        double scx = wl->logical_w > 0 ? (double)wl->phys_w / (double)wl->logical_w : 1.0;
        double scy = wl->logical_h > 0 ? (double)wl->phys_h / (double)wl->logical_h : 1.0;
        wl->cbs.on_pointer_drag(wl->ud, (nx - wl->ptr_lx) * scx,
                                (ny - wl->ptr_ly) * scy);
    }
    wl->ptr_lx = nx;
    wl->ptr_ly = ny;
    update_ptr_phys(wl);
    if (wl->cbs.on_pointer_move) {
        wl->cbs.on_pointer_move(wl->ud, wl->ptr_px, wl->ptr_py);
    }
}

static void ptr_button(void *data, struct wl_pointer *ptr, uint32_t serial,
                       uint32_t time_ms, uint32_t button, uint32_t state) {
    (void)ptr;
    kbit_wl_t *wl = data;
    bool pressed = (state == WL_POINTER_BUTTON_STATE_PRESSED);
    if (pressed) {
        wl->last_btn_serial = serial;
        wl->last_input_serial = serial;
    }
    uint32_t bit = ptr_btn_bit(button);
    if (bit) {
        if (pressed) wl->ptr_down_mask |= bit;
        else wl->ptr_down_mask &= ~bit;
    }
    if (wl->cbs.on_pointer_drag) {
        if (button == BTN_LEFT) {
            wl->dragging = pressed;
            apply_cursor(wl, pressed ? KBIT_CURSOR_GRABBING : wl->want_cursor, false);
        }
    } else {
        wl->dragging = (wl->ptr_down_mask != 0u);
    }
    if (wl->cbs.on_pointer_button) {
        wl->cbs.on_pointer_button(wl->ud, wl->ptr_px, wl->ptr_py, button, pressed);
    }
    if (wl->cbs.on_pointer_button_time) {
        wl->cbs.on_pointer_button_time(wl->ud, wl->ptr_px, wl->ptr_py,
                                       button, pressed, time_ms);
    }
}

static void ptr_axis(void *data, struct wl_pointer *ptr, uint32_t time_ms,
                     uint32_t axis, wl_fixed_t value) {
    (void)time_ms;
    kbit_wl_t *wl = data;
    if (axis == WL_POINTER_AXIS_VERTICAL_SCROLL) {
        wl->scroll_accum += wl_fixed_to_double(value) / 15.0;
    } else if (axis == WL_POINTER_AXIS_HORIZONTAL_SCROLL) {
        wl->scroll_accum_x += wl_fixed_to_double(value) / 15.0;
    } else {
        return;
    }
    if (wl_pointer_get_version(ptr) < 5) flush_scroll(wl);
}

static void ptr_frame(void *data, struct wl_pointer *ptr) {
    (void)ptr;
    flush_scroll((kbit_wl_t *)data);
}

static void ptr_axis_source(void *data, struct wl_pointer *ptr, uint32_t src) {
    (void)data; (void)ptr; (void)src;
}

static void ptr_axis_stop(void *data, struct wl_pointer *ptr, uint32_t time_ms,
                          uint32_t axis) {
    (void)data; (void)ptr; (void)time_ms; (void)axis;
}

static void ptr_axis_discrete(void *data, struct wl_pointer *ptr, uint32_t axis,
                              int32_t discrete) {
    (void)data; (void)ptr; (void)axis; (void)discrete;
}

static const struct wl_pointer_listener ptr_listener = {
    .enter = ptr_enter,
    .leave = ptr_leave,
    .motion = ptr_motion,
    .button = ptr_button,
    .axis = ptr_axis,
    .frame = ptr_frame,
    .axis_source = ptr_axis_source,
    .axis_stop = ptr_axis_stop,
    .axis_discrete = ptr_axis_discrete,
};

/* --- Seat --- */

static void destroy_keyboard(kbit_wl_t *wl) {
    if (!wl->keyboard) return;
    if (wl_keyboard_get_version(wl->keyboard) >= 3) {
        wl_keyboard_release(wl->keyboard);
    } else {
        wl_keyboard_destroy(wl->keyboard);
    }
    wl->keyboard = NULL;
    wl->repeating = false;
    wl->mods = 0;
}

static void destroy_pointer(kbit_wl_t *wl, bool notify_leave) {
    if (!wl->pointer) return;
    KBIT_D(wl->cursor_shape_dev, wp_cursor_shape_device_v1_destroy);
    wl->cursor_shape_dev = NULL;
    if (wl_pointer_get_version(wl->pointer) >= 3) {
        wl_pointer_release(wl->pointer);
    } else {
        wl_pointer_destroy(wl->pointer);
    }
    wl->pointer = NULL;
    wl->ptr_inside = false;
    wl->dragging = false;
    wl->ptr_down_mask = 0;
    wl->ptr_enter_serial = 0;
    wl->last_btn_serial = 0;
    wl->scroll_accum = 0.0;
    wl->scroll_accum_x = 0.0;
    if (notify_leave && wl->cbs.on_pointer_leave) {
        wl->cbs.on_pointer_leave(wl->ud);
    }
}

static void seat_capabilities(void *data, struct wl_seat *seat, uint32_t caps) {
    kbit_wl_t *wl = data;
    if ((caps & WL_SEAT_CAPABILITY_KEYBOARD) && !wl->keyboard) {
        wl->keyboard = wl_seat_get_keyboard(seat);
        wl_keyboard_add_listener(wl->keyboard, &kbd_listener, wl);
    } else if (!(caps & WL_SEAT_CAPABILITY_KEYBOARD) && wl->keyboard) {
        destroy_keyboard(wl);
    }

    if ((caps & WL_SEAT_CAPABILITY_POINTER) && !wl->pointer) {
        wl->pointer = wl_seat_get_pointer(seat);
        wl_pointer_add_listener(wl->pointer, &ptr_listener, wl);
    } else if (!(caps & WL_SEAT_CAPABILITY_POINTER) && wl->pointer) {
        destroy_pointer(wl, true);
    }
}

static void seat_name(void *data, struct wl_seat *seat, const char *name) {
    (void)data; (void)seat; (void)name;
}

static const struct wl_seat_listener seat_listener = {
    .capabilities = seat_capabilities,
    .name = seat_name,
};

/* --- Data Device (Clipboard + Drag & Drop, tracked offer list, EINTR-safe) --- */

static kbit_offer_node_t *offer_find(kbit_wl_t *wl, struct wl_data_offer *off) {
    for (kbit_offer_node_t *n = wl->offers; n; n = n->next) {
        if (n->offer == off) return n;
    }
    return NULL;
}

static void offer_destroy(kbit_wl_t *wl, kbit_offer_node_t *target) {
    if (!target) return;
    for (kbit_offer_node_t **pp = &wl->offers; *pp; pp = &(*pp)->next) {
        if (*pp == target) {
            *pp = target->next;
            break;
        }
    }
    if (wl->sel_offer == target) wl->sel_offer = NULL;
    if (wl->dnd_offer == target) wl->dnd_offer = NULL;
    KBIT_D(target->offer, wl_data_offer_destroy);
    free(target);
}

static void offer_mime(void *data, struct wl_data_offer *off, const char *mime) {
    (void)off;
    kbit_offer_node_t *n = data;
    if (!n || !mime) return;
    if (strcmp(mime, "text/uri-list") == 0) n->has_uri_list = true;
    else if (strcmp(mime, "text/plain;charset=utf-8") == 0) n->has_utf8 = true;
    else if (strcmp(mime, "text/plain") == 0) n->has_plain = true;
}

static void offer_noop_u32(void *data, struct wl_data_offer *off, uint32_t v) {
    (void)data; (void)off; (void)v;
}

static const struct wl_data_offer_listener offer_listener = {
    .offer = offer_mime,
    .source_actions = offer_noop_u32,
    .action = offer_noop_u32,
};

static const char *pick_dnd_mime(const kbit_offer_node_t *n) {
    if (!n) return NULL;
    if (n->has_uri_list) return "text/uri-list";
    if (n->has_utf8) return "text/plain;charset=utf-8";
    if (n->has_plain) return "text/plain";
    return NULL;
}

static bool read_pipe_bounded(int rfd, char *buf, size_t cap,
                              size_t *out_len, int timeout_ms) {
    size_t max_read = cap - 1;
    if (max_read > KBIT_WL_DROP_MAX_BYTES) max_read = KBIT_WL_DROP_MAX_BYTES;
    size_t total = 0;
    int64_t deadline = now_mono_ms() + timeout_ms;

    for (;;) {
        int64_t now = now_mono_ms();
        int rem = (now < deadline) ? (int)(deadline - now) : 0;
        struct pollfd fds[1] = {{ .fd = rfd, .events = POLLIN }};
        int pr = poll(fds, 1, rem);
        if (pr < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (pr == 0) break;

        if (fds[0].revents & (POLLIN | POLLHUP)) {
            ssize_t r = read(rfd, buf + total, max_read - total);
            if (r > 0) {
                total += (size_t)r;
                if (total >= max_read) break;
            } else if (r == 0) {
                break;
            } else if (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR) {
                break;
            }
        }
        if (fds[0].revents & POLLERR) break;
    }

    close(rfd);
    buf[total] = '\0';
    if (out_len) *out_len = total;
    return total > 0;
}

static bool is_text_mime(const char *mime) {
    return mime &&
           (strcmp(mime, "text/plain;charset=utf-8") == 0 ||
            strcmp(mime, "text/plain") == 0 ||
            strcmp(mime, "UTF8_STRING") == 0 ||
            strcmp(mime, "STRING") == 0);
}

static void write_all_nosigpipe(int fd, const char *text, size_t len) {
    struct sigaction ign, old_sa;
    memset(&ign, 0, sizeof(ign));
    ign.sa_handler = SIG_IGN;
    sigemptyset(&ign.sa_mask);
    bool swapped = (sigaction(SIGPIPE, &ign, &old_sa) == 0);

    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, text + off, len - off);
        if (n > 0) off += (size_t)n;
        else if (n < 0 && errno == EINTR) continue;
        else break;
    }

    if (swapped) (void)sigaction(SIGPIPE, &old_sa, NULL);
}

static bool read_offer_mime(kbit_wl_t *wl, struct wl_data_offer *offer,
                            const char *mime, char *buf, size_t cap,
                            size_t *out_len, int timeout_ms) {
    if (!wl || !offer || !mime || !buf || cap < 2) return false;
    int pfd[2];
    if (pipe2(pfd, O_NONBLOCK | O_CLOEXEC) != 0) return false;

    wl_data_offer_receive(offer, mime, pfd[1]);
    close(pfd[1]);
    wl_display_flush(wl->display);

    return read_pipe_bounded(pfd[0], buf, cap, out_len, timeout_ms);
}

static void dd_offer(void *data, struct wl_data_device *dev,
                     struct wl_data_offer *id) {
    (void)dev;
    kbit_wl_t *wl = data;
    if (!id) return;
    kbit_offer_node_t *n = calloc(1, sizeof(*n));
    if (!n) {
        wl_data_offer_destroy(id);
        return;
    }
    n->offer = id;
    n->next = wl->offers;
    wl->offers = n;
    wl_data_offer_add_listener(id, &offer_listener, n);
}

static void dd_enter(void *data, struct wl_data_device *dev, uint32_t serial,
                     struct wl_surface *surf, wl_fixed_t x, wl_fixed_t y,
                     struct wl_data_offer *id) {
    (void)dev; (void)surf; (void)x; (void)y;
    kbit_wl_t *wl = data;
    if (wl->dnd_offer && wl->dnd_offer->offer != id) {
        offer_destroy(wl, wl->dnd_offer);
    }
    wl->dnd_serial = serial;
    wl->dnd_offer = id ? offer_find(wl, id) : NULL;
    if (wl->dnd_offer) {
        const char *mime = wl->enable_dnd ? pick_dnd_mime(wl->dnd_offer) : NULL;
        wl_data_offer_accept(wl->dnd_offer->offer, serial, mime);
        if (wl->data_dev_mgr_ver >= 3) {
            uint32_t act = mime ? WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY : 0;
            wl_data_offer_set_actions(wl->dnd_offer->offer, act, act);
        }
    }
}

static void dd_leave(void *data, struct wl_data_device *dev) {
    (void)dev;
    kbit_wl_t *wl = data;
    offer_destroy(wl, wl->dnd_offer);
}

static void dd_motion(void *data, struct wl_data_device *dev, uint32_t time_ms,
                      wl_fixed_t x, wl_fixed_t y) {
    (void)dev; (void)time_ms; (void)x; (void)y;
    kbit_wl_t *wl = data;
    if (wl->dnd_offer) {
        const char *mime = wl->enable_dnd ? pick_dnd_mime(wl->dnd_offer) : NULL;
        wl_data_offer_accept(wl->dnd_offer->offer, wl->dnd_serial, mime);
    }
}

static void dd_drop(void *data, struct wl_data_device *dev) {
    (void)dev;
    kbit_wl_t *wl = data;
    kbit_offer_node_t *n = wl->dnd_offer;
    if (!n) return;

    const char *mime = wl->enable_dnd ? pick_dnd_mime(n) : NULL;
    if (mime) {
        char *buf = malloc(KBIT_WL_DROP_MAX_BYTES + 1);
        if (buf) {
            size_t len = 0;
            bool ok = read_offer_mime(wl, n->offer, mime, buf,
                                      KBIT_WL_DROP_MAX_BYTES + 1, &len,
                                      KBIT_WL_DROP_TIMEOUT_MS);
            if (wl->data_dev_mgr_ver >= 3) wl_data_offer_finish(n->offer);
            offer_destroy(wl, n);
            if (ok && wl->cbs.on_drop) wl->cbs.on_drop(wl->ud, buf, len);
            free(buf);
            return;
        }
    }
    offer_destroy(wl, n);
}

static void dd_selection(void *data, struct wl_data_device *dev,
                         struct wl_data_offer *id) {
    (void)dev;
    kbit_wl_t *wl = data;
    if (wl->sel_offer && wl->sel_offer->offer != id) {
        offer_destroy(wl, wl->sel_offer);
    }
    wl->sel_offer = id ? offer_find(wl, id) : NULL;
}

static const struct wl_data_device_listener dd_listener = {
    .data_offer = dd_offer,
    .enter = dd_enter,
    .leave = dd_leave,
    .motion = dd_motion,
    .drop = dd_drop,
    .selection = dd_selection,
};

static void clear_sel_source(kbit_wl_t *wl) {
    if (!wl) return;
    KBIT_D(wl->sel_source, wl_data_source_destroy);
    wl->sel_source = NULL;
    free(wl->sel_text);
    wl->sel_text = NULL;
    wl->sel_len = 0;
}

static void ds_target(void *data, struct wl_data_source *src, const char *mime) {
    (void)data; (void)src; (void)mime;
}

static void ds_send(void *data, struct wl_data_source *src, const char *mime, int32_t fd) {
    (void)src;
    kbit_wl_t *wl = data;
    if (wl && wl->sel_text && wl->sel_len > 0 && is_text_mime(mime)) {
        write_all_nosigpipe(fd, wl->sel_text, wl->sel_len);
    }
    close(fd);
}

static void ds_cancelled(void *data, struct wl_data_source *src) {
    kbit_wl_t *wl = data;
    if (wl && wl->sel_source == src) {
        clear_sel_source(wl);
    } else if (src) {
        wl_data_source_destroy(src);
    }
}

static void ds_noop_u32(void *data, struct wl_data_source *src, uint32_t v) {
    (void)data; (void)src; (void)v;
}

static void ds_noop(void *data, struct wl_data_source *src) {
    (void)data; (void)src;
}

static const struct wl_data_source_listener ds_listener = {
    .target = ds_target,
    .send = ds_send,
    .cancelled = ds_cancelled,
    .dnd_drop_performed = ds_noop,
    .dnd_finished = ds_noop,
    .action = ds_noop_u32,
};

static void ensure_data_device(kbit_wl_t *wl) {
    if (!wl->want_data_dev || wl->data_dev || !wl->data_dev_mgr || !wl->seat) {
        return;
    }
    wl->data_dev = wl_data_device_manager_get_data_device(wl->data_dev_mgr,
                                                          wl->seat);
    if (wl->data_dev) {
        wl_data_device_add_listener(wl->data_dev, &dd_listener, wl);
    }
}

/* --- Primary Selection (zwp_primary_selection_unstable_v1) --- */

static kbit_prim_offer_node_t *prim_offer_find(
    kbit_wl_t *wl, struct zwp_primary_selection_offer_v1 *off) {
    for (kbit_prim_offer_node_t *n = wl->prim_offers; n; n = n->next) {
        if (n->offer == off) return n;
    }
    return NULL;
}

static void prim_offer_destroy(kbit_wl_t *wl, kbit_prim_offer_node_t *target) {
    if (!target) return;
    for (kbit_prim_offer_node_t **pp = &wl->prim_offers; *pp; pp = &(*pp)->next) {
        if (*pp == target) {
            *pp = target->next;
            break;
        }
    }
    if (wl->prim_offer == target) wl->prim_offer = NULL;
    KBIT_D(target->offer, zwp_primary_selection_offer_v1_destroy);
    free(target);
}

static void prim_offer_mime(void *data,
                            struct zwp_primary_selection_offer_v1 *off,
                            const char *mime) {
    (void)off;
    kbit_prim_offer_node_t *n = data;
    if (!n || !mime) return;
    if (strcmp(mime, "text/uri-list") == 0) n->has_uri_list = true;
    else if (strcmp(mime, "text/plain;charset=utf-8") == 0) n->has_utf8 = true;
    else if (strcmp(mime, "text/plain") == 0) n->has_plain = true;
}

static const struct zwp_primary_selection_offer_v1_listener prim_offer_listener = {
    .offer = prim_offer_mime,
};

static void pd_offer(void *data, struct zwp_primary_selection_device_v1 *dev,
                     struct zwp_primary_selection_offer_v1 *id) {
    (void)dev;
    kbit_wl_t *wl = data;
    if (!id) return;
    kbit_prim_offer_node_t *n = calloc(1, sizeof(*n));
    if (!n) {
        zwp_primary_selection_offer_v1_destroy(id);
        return;
    }
    n->offer = id;
    n->next = wl->prim_offers;
    wl->prim_offers = n;
    zwp_primary_selection_offer_v1_add_listener(id, &prim_offer_listener, n);
}

static void pd_selection(void *data, struct zwp_primary_selection_device_v1 *dev,
                         struct zwp_primary_selection_offer_v1 *id) {
    (void)dev;
    kbit_wl_t *wl = data;
    if (wl->prim_offer && wl->prim_offer->offer != id) {
        prim_offer_destroy(wl, wl->prim_offer);
    }
    wl->prim_offer = id ? prim_offer_find(wl, id) : NULL;
}

static const struct zwp_primary_selection_device_v1_listener pd_listener = {
    .data_offer = pd_offer,
    .selection = pd_selection,
};

static void clear_prim_source(kbit_wl_t *wl) {
    if (!wl) return;
    KBIT_D(wl->prim_source, zwp_primary_selection_source_v1_destroy);
    wl->prim_source = NULL;
    free(wl->prim_text);
    wl->prim_text = NULL;
    wl->prim_len = 0;
}

static void ps_send(void *data, struct zwp_primary_selection_source_v1 *src,
                    const char *mime, int32_t fd) {
    (void)src;
    kbit_wl_t *wl = data;
    if (wl && wl->prim_text && wl->prim_len > 0 && is_text_mime(mime)) {
        write_all_nosigpipe(fd, wl->prim_text, wl->prim_len);
    }
    close(fd);
}

static void ps_cancelled(void *data, struct zwp_primary_selection_source_v1 *src) {
    kbit_wl_t *wl = data;
    if (wl && wl->prim_source == src) {
        clear_prim_source(wl);
    } else if (src) {
        zwp_primary_selection_source_v1_destroy(src);
    }
}

static const struct zwp_primary_selection_source_v1_listener ps_listener = {
    .send = ps_send,
    .cancelled = ps_cancelled,
};

static void ensure_primary_device(kbit_wl_t *wl) {
    if (!wl->want_data_dev || wl->primary_dev || !wl->primary_mgr || !wl->seat) {
        return;
    }
    wl->primary_dev = zwp_primary_selection_device_manager_v1_get_device(
        wl->primary_mgr, wl->seat);
    if (wl->primary_dev) {
        zwp_primary_selection_device_v1_add_listener(
            wl->primary_dev, &pd_listener, wl);
    }
}

/* --- Text Input / IME (zwp_text_input_unstable_v3) --- */

static void ti_clear_pending(kbit_wl_t *wl) {
    if (!wl) return;
    free(wl->ti_pending_preedit);
    wl->ti_pending_preedit = NULL;
    wl->ti_pending_c0 = 0;
    wl->ti_pending_c1 = 0;
    wl->ti_has_preedit = false;
    free(wl->ti_pending_commit);
    wl->ti_pending_commit = NULL;
    wl->ti_has_commit = false;
}

static void ti_send_state(kbit_wl_t *wl, bool enable,
                          int x, int y, int w, int h) {
    if (!wl || !wl->text_input || !wl->ti_surface) return;

    if (enable) {
        bool has_rect = (w > 0 && h > 0);
        if (wl->ti_sent_enabled &&
            wl->ti_sent_has_rect == has_rect &&
            (!has_rect ||
             (wl->ti_sent_x == x && wl->ti_sent_y == y &&
              wl->ti_sent_w == w && wl->ti_sent_h == h))) {
            return;
        }
        if (!wl->ti_sent_enabled) {
            zwp_text_input_v3_enable(wl->text_input);
        }
        if (has_rect) {
            zwp_text_input_v3_set_cursor_rectangle(wl->text_input, x, y, w, h);
        }
        zwp_text_input_v3_commit(wl->text_input);
        wl->ti_commit_serial++;
        wl->ti_sent_enabled = true;
        wl->ti_sent_has_rect = has_rect;
        wl->ti_sent_x = x;
        wl->ti_sent_y = y;
        wl->ti_sent_w = w;
        wl->ti_sent_h = h;
        kbit_wl_flush(wl);
    } else {
        if (!wl->ti_sent_enabled) return;
        zwp_text_input_v3_disable(wl->text_input);
        zwp_text_input_v3_commit(wl->text_input);
        wl->ti_commit_serial++;
        wl->ti_sent_enabled = false;
        wl->ti_sent_has_rect = false;
        if (wl->ti_preedit_active) {
            wl->ti_preedit_active = false;
            if (wl->cbs.on_text_preedit) {
                wl->cbs.on_text_preedit(wl->ud, "", 0, 0);
            }
        }
        kbit_wl_flush(wl);
    }
}

static void ti_enter(void *data, struct zwp_text_input_v3 *ti,
                     struct wl_surface *surface) {
    (void)ti;
    kbit_wl_t *wl = data;
    wl->ti_surface = surface;
    wl->ti_sent_enabled = false;
    wl->ti_sent_has_rect = false;
    wl->ti_preedit_active = false;
    ti_clear_pending(wl);
    if (surface == wl->surface && wl->ti_want_enabled) {
        ti_send_state(wl, true, wl->ti_want_x, wl->ti_want_y,
                      wl->ti_want_w, wl->ti_want_h);
    }
}

static void ti_leave(void *data, struct zwp_text_input_v3 *ti,
                     struct wl_surface *surface) {
    (void)ti;
    kbit_wl_t *wl = data;
    if (wl->ti_surface && surface && wl->ti_surface != surface) return;
    wl->ti_surface = NULL;
    wl->ti_sent_enabled = false;
    wl->ti_sent_has_rect = false;
    ti_clear_pending(wl);
    if (wl->ti_preedit_active) {
        wl->ti_preedit_active = false;
        if (wl->cbs.on_text_preedit) {
            wl->cbs.on_text_preedit(wl->ud, "", 0, 0);
        }
    }
}

static void ti_preedit_string(void *data, struct zwp_text_input_v3 *ti,
                              const char *text, int32_t cursor_begin,
                              int32_t cursor_end) {
    (void)ti;
    kbit_wl_t *wl = data;
    free(wl->ti_pending_preedit);
    wl->ti_pending_preedit = strdup(text ? text : "");
    wl->ti_pending_c0 = cursor_begin;
    wl->ti_pending_c1 = cursor_end;
    wl->ti_has_preedit = true;
}

static void ti_commit_string(void *data, struct zwp_text_input_v3 *ti,
                             const char *text) {
    (void)ti;
    kbit_wl_t *wl = data;
    free(wl->ti_pending_commit);
    wl->ti_pending_commit = strdup(text ? text : "");
    wl->ti_has_commit = true;
}

static void ti_delete_surrounding_text(void *data, struct zwp_text_input_v3 *ti,
                                       uint32_t before_length,
                                       uint32_t after_length) {
    (void)data; (void)ti; (void)before_length; (void)after_length;
}

static void ti_done(void *data, struct zwp_text_input_v3 *ti, uint32_t serial) {
    (void)ti; (void)serial;
    kbit_wl_t *wl = data;

    /* Snapshot and clear double-buffered state before user callbacks */
    bool has_commit = wl->ti_has_commit;
    char *commit_str = wl->ti_pending_commit;
    bool has_preedit = wl->ti_has_preedit;
    char *preedit_str = wl->ti_pending_preedit;
    int32_t c0 = wl->ti_pending_c0;
    int32_t c1 = wl->ti_pending_c1;
    bool was_preedit = wl->ti_preedit_active;

    wl->ti_has_commit = false;
    wl->ti_pending_commit = NULL;
    wl->ti_has_preedit = false;
    wl->ti_pending_preedit = NULL;
    wl->ti_pending_c0 = 0;
    wl->ti_pending_c1 = 0;

    if (has_preedit) {
        const char *pe = preedit_str ? preedit_str : "";
        wl->ti_preedit_active = (pe[0] != '\0');
    } else if (was_preedit) {
        wl->ti_preedit_active = false;
    }

    if (has_commit && commit_str && commit_str[0] && wl->cbs.on_text_commit) {
        wl->cbs.on_text_commit(wl->ud, commit_str);
    }
    if (has_preedit) {
        if (wl->cbs.on_text_preedit) {
            wl->cbs.on_text_preedit(wl->ud, preedit_str ? preedit_str : "",
                                    (int)c0, (int)c1);
        }
    } else if (was_preedit) {
        if (wl->cbs.on_text_preedit) {
            wl->cbs.on_text_preedit(wl->ud, "", 0, 0);
        }
    }

    free(commit_str);
    free(preedit_str);
}

static const struct zwp_text_input_v3_listener ti_listener = {
    .enter = ti_enter,
    .leave = ti_leave,
    .preedit_string = ti_preedit_string,
    .commit_string = ti_commit_string,
    .delete_surrounding_text = ti_delete_surrounding_text,
    .done = ti_done,
};

static void ensure_text_input(kbit_wl_t *wl) {
    if (!wl || wl->text_input || !wl->ti_mgr || !wl->seat) return;
    wl->text_input = zwp_text_input_manager_v3_get_text_input(
        wl->ti_mgr, wl->seat);
    if (wl->text_input) {
        zwp_text_input_v3_add_listener(wl->text_input, &ti_listener, wl);
    }
}

/* --- Table-Driven Registry --- */

static void reg_global(void *data, struct wl_registry *reg, uint32_t id,
                       const char *iface, uint32_t ver) {
    kbit_wl_t *wl = data;
    static const struct {
        size_t off;
        const struct wl_interface *itf;
        uint32_t max_ver;
    } tbl[] = {
        { offsetof(kbit_wl_t, compositor),       &wl_compositor_interface,                 6 },
        { offsetof(kbit_wl_t, subcomp),          &wl_subcompositor_interface,              1 },
        { offsetof(kbit_wl_t, shm),              &wl_shm_interface,                        1 },
        { offsetof(kbit_wl_t, viewporter),       &wp_viewporter_interface,                 1 },
        { offsetof(kbit_wl_t, frac_mgr),         &wp_fractional_scale_manager_v1_interface, 1 },
        { offsetof(kbit_wl_t, deco_mgr),         &zxdg_decoration_manager_v1_interface,    1 },
        { offsetof(kbit_wl_t, cursor_shape_mgr), &wp_cursor_shape_manager_v1_interface,    1 },
        { offsetof(kbit_wl_t, exporter),         &zxdg_exporter_v2_interface,              1 },
    };

    for (size_t i = 0; i < sizeof(tbl) / sizeof(tbl[0]); i++) {
        if (strcmp(iface, tbl[i].itf->name) == 0) {
            void **slot = (void **)((char *)wl + tbl[i].off);
            if (!*slot) {
                uint32_t v = ver < tbl[i].max_ver ? ver : tbl[i].max_ver;
                *slot = wl_registry_bind(reg, id, tbl[i].itf, v);
            }
            return;
        }
    }

    if (strcmp(iface, xdg_wm_base_interface.name) == 0 && !wl->wm_base) {
        wl->wm_base = wl_registry_bind(reg, id, &xdg_wm_base_interface,
                                       ver < 2 ? ver : 2);
        xdg_wm_base_add_listener(wl->wm_base, &wm_listener, wl);
    } else if (strcmp(iface, wl_seat_interface.name) == 0 && !wl->seat) {
        wl->seat = wl_registry_bind(reg, id, &wl_seat_interface,
                                    ver < 5 ? ver : 5);
        wl_seat_add_listener(wl->seat, &seat_listener, wl);
        ensure_data_device(wl);
        ensure_primary_device(wl);
        ensure_text_input(wl);
    } else if (strcmp(iface, wl_data_device_manager_interface.name) == 0 &&
               wl->want_data_dev && !wl->data_dev_mgr) {
        wl->data_dev_mgr_ver = ver < 3 ? ver : 3;
        wl->data_dev_mgr = wl_registry_bind(
            reg, id, &wl_data_device_manager_interface, wl->data_dev_mgr_ver);
        ensure_data_device(wl);
    } else if (strcmp(iface, zwp_primary_selection_device_manager_v1_interface.name) == 0 &&
               wl->want_data_dev && !wl->primary_mgr) {
        wl->primary_mgr = wl_registry_bind(
            reg, id, &zwp_primary_selection_device_manager_v1_interface, 1);
        ensure_primary_device(wl);
    } else if (strcmp(iface, zwp_text_input_manager_v3_interface.name) == 0 &&
               !wl->ti_mgr) {
        wl->ti_mgr = wl_registry_bind(
            reg, id, &zwp_text_input_manager_v3_interface, 1);
        ensure_text_input(wl);
    }
}

static void reg_global_remove(void *data, struct wl_registry *reg, uint32_t id) {
    (void)data; (void)reg; (void)id;
}

static const struct wl_registry_listener reg_listener = {
    .global = reg_global,
    .global_remove = reg_global_remove,
};

/* --- Frame callback & surface helpers --- */

static void frame_done(void *data, struct wl_callback *cb, uint32_t time_ms) {
    (void)time_ms;
    kbit_wl_t *wl = data;
    if (wl->frame_cb == cb) wl->frame_cb = NULL;
    wl_callback_destroy(cb);
    wl->frame_pending = false;
}

static const struct wl_callback_listener frame_listener = {
    .done = frame_done,
};

static void arm_frame(kbit_wl_t *wl, struct wl_surface *target) {
    KBIT_D(wl->frame_cb, wl_callback_destroy);
    wl->frame_cb = wl_surface_frame(target);
    wl_callback_add_listener(wl->frame_cb, &frame_listener, wl);
    wl->frame_pending = true;
}

static void set_opaque(kbit_wl_t *wl, struct wl_surface *sf, int w, int h) {
    if (!sf) return;
    if (w <= 0 || h <= 0) {
        wl_surface_set_opaque_region(sf, NULL);
        return;
    }
    struct wl_region *r = wl_compositor_create_region(wl->compositor);
    if (!r) return;
    wl_region_add(r, 0, 0, w, h);
    wl_surface_set_opaque_region(sf, r);
    wl_region_destroy(r);
}

static void attach_parent(kbit_wl_t *wl, kbit_shm_buf_t *s) {
    s->busy = true;
    wl_surface_attach(wl->surface, s->buf, 0, 0);
    if (wl->parent_vp) {
        wp_viewport_set_source(wl->parent_vp,
                               wl_fixed_from_int(-1), wl_fixed_from_int(-1),
                               wl_fixed_from_int(-1), wl_fixed_from_int(-1));
        wp_viewport_set_destination(wl->parent_vp, wl->logical_w, wl->logical_h);
    } else {
        wl_surface_set_buffer_scale(wl->surface, wl->int_scale);
    }
    wl_surface_damage_buffer(wl->surface, 0, 0, s->w, s->h);
    set_opaque(wl, wl->surface, wl->logical_w, wl->logical_h);
}

static void sub_detach(kbit_sub_layer_t *l, bool free_slots) {
    if (!l->surf) return;
    l->active_slot = -1;
    if (l->attached) {
        wl_surface_attach(l->surf, NULL, 0, 0);
        wl_surface_commit(l->surf);
        l->attached = false;
    }
    if (free_slots) shm_free_pair(l->slots, false);
}

/* --- Public Lifecycle --- */

kbit_wl_t *kbit_wl_create(const kbit_wl_config_t *cfg,
                          const kbit_wl_callbacks_t *cbs, void *ud) {
    kbit_wl_t *wl = calloc(1, sizeof(*wl));
    if (!wl) return NULL;

    wl->parent_active_slot = -1;
    for (int i = 0; i < KBIT_WL_SUB_LAYERS; i++) wl->layers[i].active_slot = -1;

    wl->init_w = clamp_dim(cfg ? cfg->init_w : 0, 800);
    wl->init_h = clamp_dim(cfg ? cfg->init_h : 0, 600);
    wl->logical_w = wl->init_w;
    wl->logical_h = wl->init_h;
    wl->pending_w = wl->logical_w;
    wl->pending_h = wl->logical_h;
    wl->scale_120 = 120;
    wl->int_scale = 1;
    wl->ui_scale = 1;
    wl->repeat_rate = 25;
    wl->repeat_delay = 300;
    wl->sub_mode = cfg ? cfg->subsurface_mode : false;
    wl->enable_dnd = cfg ? cfg->enable_dnd : false;
    if (wl->sub_mode) {
        wl->want_data_dev = cfg && (cfg->enable_dnd || cfg->enable_clipboard);
    } else {
        wl->want_data_dev = true;
        if (!wl->enable_dnd && cbs && cbs->on_drop) wl->enable_dnd = true;
    }
    if (cbs) wl->cbs = *cbs;
    wl->ud = ud;

    wl->display = wl_display_connect(NULL);
    if (!wl->display) {
        free(wl);
        return NULL;
    }

    wl->xkb_ctx = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    wl->registry = wl_display_get_registry(wl->display);
    wl_registry_add_listener(wl->registry, &reg_listener, wl);
    wl_display_roundtrip(wl->display);

    if (!wl->compositor || !wl->shm || !wl->wm_base) {
        kbit_wl_destroy(wl);
        return NULL;
    }

    wl->surface = wl_compositor_create_surface(wl->compositor);
    if (!wl->surface) {
        kbit_wl_destroy(wl);
        return NULL;
    }
    wl_surface_add_listener(wl->surface, &surf_listener, wl);

    wl->xdg_surf = xdg_wm_base_get_xdg_surface(wl->wm_base, wl->surface);
    xdg_surface_add_listener(wl->xdg_surf, &xdg_surf_listener, wl);

    wl->toplevel = xdg_surface_get_toplevel(wl->xdg_surf);
    xdg_toplevel_add_listener(wl->toplevel, &tl_listener, wl);

    const char *app_id = (cfg && cfg->app_id && cfg->app_id[0]) ? cfg->app_id : "kbit";
    const char *title = (cfg && cfg->title && cfg->title[0]) ? cfg->title : app_id;
    xdg_toplevel_set_app_id(wl->toplevel, app_id);
    xdg_toplevel_set_title(wl->toplevel, title);
    if (cfg) {
        wl->min_w = cfg->min_w > 0 ? cfg->min_w : 0;
        wl->min_h = cfg->min_h > 0 ? cfg->min_h : 0;
    }
    if (wl->min_w > 0 || wl->min_h > 0) {
        xdg_toplevel_set_min_size(wl->toplevel, wl->min_w, wl->min_h);
    }
    if (wl->max_w > 0 || wl->max_h > 0) {
        xdg_toplevel_set_max_size(wl->toplevel, wl->max_w, wl->max_h);
    }

    if (wl->deco_mgr) {
        wl->uses_csd = false;
        wl->deco = zxdg_decoration_manager_v1_get_toplevel_decoration(
            wl->deco_mgr, wl->toplevel);
        zxdg_toplevel_decoration_v1_add_listener(wl->deco, &deco_listener, wl);
        zxdg_toplevel_decoration_v1_set_mode(
            wl->deco, ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE);
    } else {
        wl->uses_csd = true;
    }

    if (wl->viewporter) {
        wl->parent_vp = wp_viewporter_get_viewport(wl->viewporter, wl->surface);
        /* Strictly guard fractional scale on viewporter != NULL */
        if (wl->parent_vp && wl->frac_mgr) {
            wl->frac_scale = wp_fractional_scale_manager_v1_get_fractional_scale(
                wl->frac_mgr, wl->surface);
            wp_fractional_scale_v1_add_listener(wl->frac_scale, &frac_listener, wl);
        }
    }

    if (wl->sub_mode && wl->subcomp && wl->viewporter) {
        wl->empty_reg = wl_compositor_create_region(wl->compositor);
        bool ok = (wl->empty_reg != NULL);
        for (int i = 0; ok && i < KBIT_WL_SUB_LAYERS; i++) {
            kbit_sub_layer_t *l = &wl->layers[i];
            l->surf = wl_compositor_create_surface(wl->compositor);
            if (!l->surf) { ok = false; break; }
            wl_surface_set_input_region(l->surf, wl->empty_reg);
            l->sub = wl_subcompositor_get_subsurface(wl->subcomp, l->surf,
                                                     wl->surface);
            if (!l->sub) { ok = false; break; }
            wl_subsurface_set_sync(l->sub);
            if (i > 0) wl_subsurface_place_above(l->sub, wl->layers[i - 1].surf);
            l->vp = wp_viewporter_get_viewport(wl->viewporter, l->surf);
            if (!l->vp) { ok = false; break; }
        }
        wl->sub_ready = ok;
    }

    if (cfg && cfg->fullscreen) {
        xdg_toplevel_set_fullscreen(wl->toplevel, NULL);
    }

    recompute_dims(wl);
    wl_surface_commit(wl->surface);
    wl_display_roundtrip(wl->display);
    return wl;
}

void kbit_wl_destroy(kbit_wl_t *wl) {
    if (!wl) return;
    wl->destroying = true;
    if (wl->read_prepared && wl->display) {
        wl_display_cancel_read(wl->display);
        wl->read_prepared = false;
    }

    while (wl->popups) kbit_wl_popup_destroy(wl->popups);

    KBIT_D(wl->img_buf, wl_buffer_destroy);
    shm_free_pair(wl->parent_slots, true);
    for (int i = KBIT_WL_SUB_LAYERS - 1; i >= 0; i--) {
        shm_free_pair(wl->layers[i].slots, true);
        KBIT_D(wl->layers[i].vp, wp_viewport_destroy);
        KBIT_D(wl->layers[i].sub, wl_subsurface_destroy);
        KBIT_D(wl->layers[i].surf, wl_surface_destroy);
    }

    clear_sel_source(wl);
    while (wl->offers) offer_destroy(wl, wl->offers);
    clear_prim_source(wl);
    while (wl->prim_offers) prim_offer_destroy(wl, wl->prim_offers);

    KBIT_D(wl->empty_reg, wl_region_destroy);
    KBIT_D(wl->frame_cb, wl_callback_destroy);
    ti_clear_pending(wl);
    KBIT_D(wl->text_input, zwp_text_input_v3_destroy);
    KBIT_D(wl->ti_mgr, zwp_text_input_manager_v3_destroy);
    KBIT_D(wl->primary_dev, zwp_primary_selection_device_v1_destroy);
    KBIT_D(wl->primary_mgr, zwp_primary_selection_device_manager_v1_destroy);
    if (wl->data_dev) {
        if (wl_data_device_get_version(wl->data_dev) >= 2) {
            wl_data_device_release(wl->data_dev);
        } else {
            wl_data_device_destroy(wl->data_dev);
        }
    }
    KBIT_D(wl->data_dev_mgr, wl_data_device_manager_destroy);
    destroy_pointer(wl, false);
    destroy_keyboard(wl);
    KBIT_D(wl->cursor_shape_mgr, wp_cursor_shape_manager_v1_destroy);
    KBIT_D(wl->cursor_surf, wl_surface_destroy);
    KBIT_D(wl->cursor_theme, wl_cursor_theme_destroy);
    KBIT_D(wl->frac_scale, wp_fractional_scale_v1_destroy);
    KBIT_D(wl->parent_vp, wp_viewport_destroy);
    KBIT_D(wl->exported, zxdg_exported_v2_destroy);
    KBIT_D(wl->exporter, zxdg_exporter_v2_destroy);
    KBIT_D(wl->deco, zxdg_toplevel_decoration_v1_destroy);
    KBIT_D(wl->toplevel, xdg_toplevel_destroy);
    KBIT_D(wl->xdg_surf, xdg_surface_destroy);
    KBIT_D(wl->surface, wl_surface_destroy);
    if (wl->seat) {
        if (wl_seat_get_version(wl->seat) >= 5) wl_seat_release(wl->seat);
        else wl_seat_destroy(wl->seat);
    }
    KBIT_D(wl->frac_mgr, wp_fractional_scale_manager_v1_destroy);
    KBIT_D(wl->viewporter, wp_viewporter_destroy);
    KBIT_D(wl->deco_mgr, zxdg_decoration_manager_v1_destroy);
    KBIT_D(wl->wm_base, xdg_wm_base_destroy);
    KBIT_D(wl->shm, wl_shm_destroy);
    KBIT_D(wl->subcomp, wl_subcompositor_destroy);
    KBIT_D(wl->compositor, wl_compositor_destroy);
    KBIT_D(wl->registry, wl_registry_destroy);
    KBIT_D(wl->xkb_state, xkb_state_unref);
    KBIT_D(wl->xkb_keymap, xkb_keymap_unref);
    KBIT_D(wl->xkb_ctx, xkb_context_unref);
    KBIT_D(wl->display, wl_display_disconnect);
    free(wl);
}

/* --- Event Loop, Flush & Key Repeat --- */

int kbit_wl_fd(const kbit_wl_t *wl) {
    return (wl && wl->display) ? wl_display_get_fd(wl->display) : -1;
}

bool kbit_wl_is_configured(const kbit_wl_t *wl) {
    return wl ? wl->configured : false;
}

bool kbit_wl_can_draw(const kbit_wl_t *wl) {
    if (!wl || !wl->configured) return false;
    /* Never stall xdg_surface.configure behind frame_pending */
    if (wl->frame_pending && !wl->configure_pending) return false;
    bool parent_free = (!wl->parent_slots[0].busy || !wl->parent_slots[1].busy);
    if (wl->sub_mode) {
        bool layer0_free = (!wl->layers[0].slots[0].busy || !wl->layers[0].slots[1].busy);
        return parent_free && layer0_free;
    }
    if (!parent_free) {
        bool has_mismatch = (wl->parent_slots[0].w != wl->phys_w ||
                             wl->parent_slots[0].h != wl->phys_h ||
                             wl->parent_slots[1].w != wl->phys_w ||
                             wl->parent_slots[1].h != wl->phys_h);
        return wl->configure_pending && has_mismatch;
    }
    return true;
}

bool kbit_wl_needs_flush(const kbit_wl_t *wl) {
    return wl ? wl->needs_flush : false;
}

bool kbit_wl_flush(kbit_wl_t *wl) {
    if (!wl || !wl->display) return false;
    while (wl_display_flush(wl->display) < 0) {
        if (errno == EAGAIN) {
            wl->needs_flush = true;
            return true;
        }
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
    if (!kbit_wl_flush(wl)) {
        wl_display_cancel_read(wl->display);
        wl->read_prepared = false;
        return false;
    }
    return true;
}

bool kbit_wl_finish_read(kbit_wl_t *wl, bool readable, bool writable) {
    if (!wl || !wl->display) return false;
    if (wl->read_prepared) {
        wl->read_prepared = false;
        if (readable) {
            if (wl_display_read_events(wl->display) < 0) return false;
        } else {
            wl_display_cancel_read(wl->display);
        }
        if (wl_display_dispatch_pending(wl->display) < 0) return false;
    }
    if (writable && wl->needs_flush) {
        if (!kbit_wl_flush(wl)) return false;
    }
    return true;
}

int64_t kbit_wl_repeat_next_ms(const kbit_wl_t *wl) {
    if (!wl || !wl->repeating || wl->repeat_rate <= 0) return -1;
    return wl->repeat_next_ms;
}

int kbit_wl_repeat_timeout_ms(const kbit_wl_t *wl) {
    if (!wl || !wl->repeating || wl->repeat_rate <= 0) return -1;
    int64_t diff = wl->repeat_next_ms - now_mono_ms();
    if (diff <= 0) return 0;
    return diff > INT_MAX ? INT_MAX : (int)diff;
}

void kbit_wl_repeat_tick(kbit_wl_t *wl) {
    if (!wl || !wl->repeating || wl->repeat_rate <= 0) return;
    int64_t now_ms = now_mono_ms();
    if (now_ms < wl->repeat_next_ms) return;
    int step = 1000 / wl->repeat_rate;
    if (step < 1) step = 1;
    wl->repeat_next_ms = now_ms + step;
    dispatch_keycode(wl, wl->repeat_keycode);
}

/* --- Window Metadata, CSD, Cursor, Clipboard, Export --- */

void kbit_wl_get_size(const kbit_wl_t *wl, int *pw, int *ph,
                      int *scale_120, int *ui_scale) {
    if (!wl) return;
    if (pw) *pw = wl->phys_w;
    if (ph) *ph = wl->phys_h;
    if (scale_120) *scale_120 = wl->scale_120;
    if (ui_scale) *ui_scale = wl->ui_scale;
}

void kbit_wl_logical_size(const kbit_wl_t *wl, int *lw, int *lh) {
    if (!wl) return;
    if (lw) *lw = wl->logical_w;
    if (lh) *lh = wl->logical_h;
}

bool kbit_wl_uses_csd(const kbit_wl_t *wl) {
    return wl ? wl->uses_csd : false;
}

bool kbit_wl_is_fullscreen(const kbit_wl_t *wl) {
    return wl ? wl->fullscreen : false;
}

bool kbit_wl_is_maximized(const kbit_wl_t *wl) {
    return wl ? wl->maximized : false;
}

void kbit_wl_set_title(kbit_wl_t *wl, const char *title) {
    if (!wl || !wl->toplevel || !title) return;
    xdg_toplevel_set_title(wl->toplevel, title);
    kbit_wl_flush(wl);
}

void kbit_wl_set_min_size(kbit_wl_t *wl, int w, int h) {
    if (!wl) return;
    wl->min_w = w > 0 ? w : 0;
    wl->min_h = h > 0 ? h : 0;
    if (wl->toplevel) {
        xdg_toplevel_set_min_size(wl->toplevel, wl->min_w, wl->min_h);
        kbit_wl_flush(wl);
    }
}

void kbit_wl_set_max_size(kbit_wl_t *wl, int w, int h) {
    if (!wl) return;
    wl->max_w = w > 0 ? w : 0;
    wl->max_h = h > 0 ? h : 0;
    if (wl->toplevel) {
        xdg_toplevel_set_max_size(wl->toplevel, wl->max_w, wl->max_h);
        kbit_wl_flush(wl);
    }
}

void kbit_wl_text_input_enable(kbit_wl_t *wl, bool enable,
                               int x, int y, int w, int h) {
    if (!wl) return;
    wl->ti_want_enabled = enable;
    wl->ti_want_x = x;
    wl->ti_want_y = y;
    wl->ti_want_w = w;
    wl->ti_want_h = h;
    ti_send_state(wl, enable, x, y, w, h);
}

/* --- Optional native xdg_popup surface (single-buffer SHM) --- */

static void popup_recompute_dims(kbit_popup_t *p) {
    if (!p || !p->wl) return;
    kbit_wl_t *wl = p->wl;
    int lw = clamp_dim(p->logical_w, 1);
    int lh = clamp_dim(p->logical_h, 1);
    p->logical_w = lw;
    p->logical_h = lh;
    if (p->vp && wl->frac_scale) {
        int s120 = wl->scale_120;
        if (s120 < 60) s120 = 120;
        if (s120 > 1920) s120 = 1920;
        p->phys_w = clamp_dim((int)(((int64_t)lw * s120 + 60) / 120), 1);
        p->phys_h = clamp_dim((int)(((int64_t)lh * s120 + 60) / 120), 1);
    } else {
        int sc = wl->int_scale > 0 ? wl->int_scale : 1;
        p->phys_w = clamp_dim(lw * sc, 1);
        p->phys_h = clamp_dim(lh * sc, 1);
    }
}

static bool popup_commit_shm(kbit_popup_t *p) {
    if (!p || !p->wl || !p->surface || !p->xdg_surf || !p->popup ||
        p->dismissed || !p->configured || !p->shm.buf) {
        return false;
    }
    p->pending_present = false;
    p->shm.busy = true;
    p->attached = true;
    wl_surface_attach(p->surface, p->shm.buf, 0, 0);
    if (p->vp) {
        wp_viewport_set_source(p->vp,
                               wl_fixed_from_int(-1), wl_fixed_from_int(-1),
                               wl_fixed_from_int(-1), wl_fixed_from_int(-1));
        wp_viewport_set_destination(p->vp, p->logical_w, p->logical_h);
    } else {
        int sc = p->wl->int_scale > 0 ? p->wl->int_scale : 1;
        wl_surface_set_buffer_scale(p->surface, sc);
    }
    xdg_surface_set_window_geometry(p->xdg_surf, 0, 0,
                                    p->logical_w, p->logical_h);
    wl_surface_damage_buffer(p->surface, 0, 0, p->shm.w, p->shm.h);
    set_opaque(p->wl, p->surface, p->logical_w, p->logical_h);
    wl_surface_commit(p->surface);
    return kbit_wl_flush(p->wl);
}

static void popup_xdg_surf_configure(void *data, struct xdg_surface *sf,
                                     uint32_t serial) {
    kbit_popup_t *p = data;
    xdg_surface_ack_configure(sf, serial);
    if (p->pending_w > 0 && p->pending_h > 0) {
        p->logical_w = clamp_dim(p->pending_w, p->logical_w);
        p->logical_h = clamp_dim(p->pending_h, p->logical_h);
        popup_recompute_dims(p);
    }
    p->configured = true;
    if (p->pending_present && p->shm.buf && !p->dismissed) {
        (void)popup_commit_shm(p);
    }
}

static const struct xdg_surface_listener popup_xdg_surf_listener = {
    .configure = popup_xdg_surf_configure,
};

static void popup_configure(void *data, struct xdg_popup *popup,
                            int32_t x, int32_t y,
                            int32_t width, int32_t height) {
    (void)popup; (void)x; (void)y;
    kbit_popup_t *p = data;
    p->pending_w = width;
    p->pending_h = height;
}

static void popup_done(void *data, struct xdg_popup *popup) {
    (void)popup;
    kbit_popup_t *p = data;
    p->dismissed = true;
}

static const struct xdg_popup_listener popup_listener = {
    .configure = popup_configure,
    .popup_done = popup_done,
};

kbit_popup_t *kbit_wl_popup_create(kbit_wl_t *wl, int anchor_x, int anchor_y,
                                   int anchor_w, int anchor_h, int w, int h) {
    if (!wl || !wl->compositor || !wl->wm_base || !wl->shm || !wl->xdg_surf ||
        w <= 0 || h <= 0) {
        return NULL;
    }

    kbit_popup_t *p = calloc(1, sizeof(*p));
    if (!p) return NULL;
    p->wl = wl;
    p->logical_w = clamp_dim(w, 1);
    p->logical_h = clamp_dim(h, 1);
    p->anchor_x = anchor_x;
    p->anchor_y = anchor_y;
    p->anchor_w = anchor_w >= 0 ? anchor_w : 0;
    p->anchor_h = anchor_h >= 0 ? anchor_h : 0;

    p->surface = wl_compositor_create_surface(wl->compositor);
    if (!p->surface) {
        kbit_wl_popup_destroy(p);
        return NULL;
    }
    p->xdg_surf = xdg_wm_base_get_xdg_surface(wl->wm_base, p->surface);
    if (!p->xdg_surf) {
        kbit_wl_popup_destroy(p);
        return NULL;
    }
    xdg_surface_add_listener(p->xdg_surf, &popup_xdg_surf_listener, p);

    struct xdg_positioner *pos = xdg_wm_base_create_positioner(wl->wm_base);
    if (!pos) {
        kbit_wl_popup_destroy(p);
        return NULL;
    }
    xdg_positioner_set_size(pos, p->logical_w, p->logical_h);
    xdg_positioner_set_anchor_rect(pos, p->anchor_x, p->anchor_y,
                                   p->anchor_w, p->anchor_h);
    xdg_positioner_set_anchor(pos, XDG_POSITIONER_ANCHOR_BOTTOM_LEFT);
    xdg_positioner_set_gravity(pos, XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT);
    xdg_positioner_set_constraint_adjustment(
        pos,
        XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_X |
        XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_FLIP_Y |
        XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_X |
        XDG_POSITIONER_CONSTRAINT_ADJUSTMENT_SLIDE_Y);

    p->popup = xdg_surface_get_popup(p->xdg_surf, wl->xdg_surf, pos);
    xdg_positioner_destroy(pos);
    if (!p->popup) {
        kbit_wl_popup_destroy(p);
        return NULL;
    }
    xdg_popup_add_listener(p->popup, &popup_listener, p);

    if (wl->viewporter) {
        p->vp = wp_viewporter_get_viewport(wl->viewporter, p->surface);
    }
    popup_recompute_dims(p);
    xdg_surface_set_window_geometry(p->xdg_surf, 0, 0,
                                    p->logical_w, p->logical_h);

    /* Initial empty commit triggers compositor's xdg_surface.configure */
    wl_surface_commit(p->surface);
    p->next = wl->popups;
    wl->popups = p;
    kbit_wl_flush(wl);
    return p;
}

uint32_t *kbit_wl_popup_pixels(kbit_popup_t *p, int *w, int *h,
                               int *stride_px, int *ui_scale) {
    if (!p || !p->wl || p->dismissed) return NULL;
    popup_recompute_dims(p);
    if (!p->shm.buf || p->shm.w != p->phys_w || p->shm.h != p->phys_h) {
        if (!shm_alloc_slot(p->wl, &p->shm, p->phys_w, p->phys_h,
                            WL_SHM_FORMAT_XRGB8888)) {
            return NULL;
        }
    }
    if (w) *w = p->shm.w;
    if (h) *h = p->shm.h;
    if (stride_px) *stride_px = p->shm.w;
    if (ui_scale) *ui_scale = p->wl->ui_scale > 0 ? p->wl->ui_scale : 1;
    return p->shm.pixels;
}

bool kbit_wl_popup_present(kbit_popup_t *p) {
    if (!p || !p->wl || !p->surface || !p->xdg_surf || !p->popup ||
        p->dismissed || !p->shm.buf) {
        return false;
    }
    if (!p->configured) {
        /* Defer commit until initial xdg_surface.configure arrives */
        p->pending_present = true;
        return kbit_wl_flush(p->wl);
    }
    return popup_commit_shm(p);
}

bool kbit_wl_popup_resize(kbit_popup_t *p, int w, int h) {
    if (!p || !p->wl || !p->xdg_surf || p->dismissed || w <= 0 || h <= 0) {
        return false;
    }
    p->logical_w = clamp_dim(w, 1);
    p->logical_h = clamp_dim(h, 1);
    popup_recompute_dims(p);
    xdg_surface_set_window_geometry(p->xdg_surf, 0, 0,
                                    p->logical_w, p->logical_h);
    return shm_alloc_slot(p->wl, &p->shm, p->phys_w, p->phys_h,
                          WL_SHM_FORMAT_XRGB8888);
}

void kbit_wl_popup_destroy(kbit_popup_t *p) {
    if (!p) return;
    kbit_wl_t *wl = p->wl;
    if (wl) {
        for (kbit_popup_t **pp = &wl->popups; *pp; pp = &(*pp)->next) {
            if (*pp == p) {
                *pp = p->next;
                break;
            }
        }
    }
    shm_destroy(&p->shm);
    KBIT_D(p->vp, wp_viewport_destroy);
    KBIT_D(p->popup, xdg_popup_destroy);
    KBIT_D(p->xdg_surf, xdg_surface_destroy);
    KBIT_D(p->surface, wl_surface_destroy);
    if (wl && !wl->destroying) kbit_wl_flush(wl);
    free(p);
}

void kbit_wl_set_fullscreen(kbit_wl_t *wl, bool fs) {
    if (!wl || !wl->toplevel) return;
    if (fs) xdg_toplevel_set_fullscreen(wl->toplevel, NULL);
    else xdg_toplevel_unset_fullscreen(wl->toplevel);
    kbit_wl_flush(wl);
}

void kbit_wl_toggle_fullscreen(kbit_wl_t *wl) {
    if (!wl) return;
    kbit_wl_set_fullscreen(wl, !wl->fullscreen);
}

void kbit_wl_toggle_maximize(kbit_wl_t *wl) {
    if (!wl || !wl->toplevel) return;
    if (wl->maximized) xdg_toplevel_unset_maximized(wl->toplevel);
    else xdg_toplevel_set_maximized(wl->toplevel);
    kbit_wl_flush(wl);
}

void kbit_wl_minimize(kbit_wl_t *wl) {
    if (!wl || !wl->toplevel) return;
    xdg_toplevel_set_minimized(wl->toplevel);
    kbit_wl_flush(wl);
}

void kbit_wl_start_move(kbit_wl_t *wl) {
    if (!wl || !wl->toplevel || !wl->seat || wl->last_btn_serial == 0) return;
    xdg_toplevel_move(wl->toplevel, wl->seat, wl->last_btn_serial);
    kbit_wl_flush(wl);
}

void kbit_wl_start_resize(kbit_wl_t *wl, kbit_resize_edge_t edge) {
    if (!wl || !wl->toplevel || !wl->seat || wl->last_btn_serial == 0 ||
        edge == KBIT_EDGE_NONE) {
        return;
    }
    xdg_toplevel_resize(wl->toplevel, wl->seat, wl->last_btn_serial,
                        (uint32_t)edge);
    kbit_wl_flush(wl);
}

void kbit_wl_set_cursor(kbit_wl_t *wl, kbit_cursor_t cursor) {
    if (!wl) return;
    wl->want_cursor = cursor;
    if (!(wl->dragging && wl->cbs.on_pointer_drag)) {
        apply_cursor(wl, cursor, false);
    }
}

bool kbit_wl_clipboard_read(kbit_wl_t *wl, char *buf, size_t cap,
                            size_t *out_len) {
    if (!wl || !buf || cap < 2) {
        if (out_len) *out_len = 0;
        return false;
    }
    /* Avoid self-pipe deadlock if we currently own the clipboard selection */
    if (wl->sel_source && wl->sel_text) {
        size_t n = wl->sel_len < cap - 1 ? wl->sel_len : cap - 1;
        memcpy(buf, wl->sel_text, n);
        buf[n] = '\0';
        if (out_len) *out_len = n;
        return n > 0;
    }
    if (!wl->sel_offer) {
        if (out_len) *out_len = 0;
        return false;
    }
    const char *mime = NULL;
    if (wl->sel_offer->has_utf8) mime = "text/plain;charset=utf-8";
    else if (wl->sel_offer->has_plain) mime = "text/plain";
    else if (wl->sel_offer->has_uri_list) mime = "text/uri-list";
    if (!mime) {
        if (out_len) *out_len = 0;
        return false;
    }
    return read_offer_mime(wl, wl->sel_offer->offer, mime, buf, cap, out_len,
                           KBIT_WL_CLIP_TIMEOUT_MS);
}

bool kbit_wl_clipboard_write(kbit_wl_t *wl, const char *utf8) {
    if (!wl || !wl->data_dev_mgr || !wl->data_dev) return false;
    uint32_t serial = wl->last_input_serial ? wl->last_input_serial : wl->ptr_enter_serial;
    if (serial == 0) return false;

    clear_sel_source(wl);
    if (!utf8 || !*utf8) {
        wl_data_device_set_selection(wl->data_dev, NULL, serial);
        return kbit_wl_flush(wl);
    }

    size_t len = strlen(utf8);
    char *copy = malloc(len + 1);
    if (!copy) return false;
    memcpy(copy, utf8, len + 1);

    struct wl_data_source *src = wl_data_device_manager_create_data_source(wl->data_dev_mgr);
    if (!src) {
        free(copy);
        return false;
    }
    wl_data_source_offer(src, "text/plain;charset=utf-8");
    wl_data_source_offer(src, "text/plain");
    wl_data_source_offer(src, "UTF8_STRING");
    wl_data_source_offer(src, "STRING");
    wl_data_source_add_listener(src, &ds_listener, wl);

    wl->sel_source = src;
    wl->sel_text = copy;
    wl->sel_len = len;
    wl_data_device_set_selection(wl->data_dev, src, serial);
    return kbit_wl_flush(wl);
}

bool kbit_wl_primary_read(kbit_wl_t *wl, char *buf, size_t cap,
                          size_t *out_len) {
    if (!wl || !buf || cap < 2) {
        if (out_len) *out_len = 0;
        return false;
    }
    if (!wl->primary_dev) {
        if (out_len) *out_len = 0;
        return false;
    }
    /* Avoid self-pipe deadlock if we currently own the primary selection */
    if (wl->prim_source && wl->prim_text) {
        size_t n = wl->prim_len < cap - 1 ? wl->prim_len : cap - 1;
        memcpy(buf, wl->prim_text, n);
        buf[n] = '\0';
        if (out_len) *out_len = n;
        return n > 0;
    }
    if (!wl->prim_offer || !wl->prim_offer->offer) {
        if (out_len) *out_len = 0;
        return false;
    }
    const char *mime = NULL;
    if (wl->prim_offer->has_utf8) mime = "text/plain;charset=utf-8";
    else if (wl->prim_offer->has_plain) mime = "text/plain";
    else if (wl->prim_offer->has_uri_list) mime = "text/uri-list";
    if (!mime) {
        if (out_len) *out_len = 0;
        return false;
    }
    int pfd[2];
    if (pipe2(pfd, O_NONBLOCK | O_CLOEXEC) != 0) {
        if (out_len) *out_len = 0;
        return false;
    }
    zwp_primary_selection_offer_v1_receive(wl->prim_offer->offer, mime, pfd[1]);
    close(pfd[1]);
    wl_display_flush(wl->display);
    return read_pipe_bounded(pfd[0], buf, cap, out_len, KBIT_WL_CLIP_TIMEOUT_MS);
}

bool kbit_wl_primary_write(kbit_wl_t *wl, const char *utf8) {
    if (!wl || !wl->primary_mgr || !wl->primary_dev) return false;
    uint32_t serial = wl->last_input_serial ? wl->last_input_serial : wl->ptr_enter_serial;
    if (serial == 0) return false;

    clear_prim_source(wl);
    if (!utf8 || !*utf8) {
        zwp_primary_selection_device_v1_set_selection(wl->primary_dev, NULL, serial);
        return kbit_wl_flush(wl);
    }

    size_t len = strlen(utf8);
    char *copy = malloc(len + 1);
    if (!copy) return false;
    memcpy(copy, utf8, len + 1);

    struct zwp_primary_selection_source_v1 *src =
        zwp_primary_selection_device_manager_v1_create_source(wl->primary_mgr);
    if (!src) {
        free(copy);
        return false;
    }
    zwp_primary_selection_source_v1_offer(src, "text/plain;charset=utf-8");
    zwp_primary_selection_source_v1_offer(src, "text/plain");
    zwp_primary_selection_source_v1_offer(src, "UTF8_STRING");
    zwp_primary_selection_source_v1_offer(src, "STRING");
    zwp_primary_selection_source_v1_add_listener(src, &ps_listener, wl);

    wl->prim_source = src;
    wl->prim_text = copy;
    wl->prim_len = len;
    zwp_primary_selection_device_v1_set_selection(wl->primary_dev, src, serial);
    return kbit_wl_flush(wl);
}

static void exp_handle(void *data, struct zxdg_exported_v2 *exp, const char *h) {
    (void)exp;
    kbit_wl_t *wl = data;
    if (h && *h) snprintf(wl->export_handle, sizeof(wl->export_handle), "%s", h);
}

static const struct zxdg_exported_v2_listener exp_listener = {
    .handle = exp_handle,
};

void kbit_wl_unexport_toplevel(kbit_wl_t *wl) {
    if (!wl || !wl->exported) return;
    zxdg_exported_v2_destroy(wl->exported);
    wl->exported = NULL;
    wl->export_handle[0] = '\0';
    wl->needs_flush = true;
}

bool kbit_wl_export_toplevel(kbit_wl_t *wl, char *out, size_t out_sz) {
    if (!wl || !wl->exporter || !wl->surface || !out || out_sz < 16) return false;
    kbit_wl_unexport_toplevel(wl);

    struct wl_event_queue *q = wl_display_create_queue(wl->display);
    if (!q) return false;
    struct zxdg_exporter_v2 *wrap = wl_proxy_create_wrapper(wl->exporter);
    if (!wrap) {
        wl_event_queue_destroy(q);
        return false;
    }
    wl_proxy_set_queue((struct wl_proxy *)wrap, q);
    wl->exported = zxdg_exporter_v2_export_toplevel(wrap, wl->surface);
    wl_proxy_wrapper_destroy(wrap);
    if (!wl->exported) {
        wl_event_queue_destroy(q);
        return false;
    }
    zxdg_exported_v2_add_listener(wl->exported, &exp_listener, wl);
    wl_display_roundtrip_queue(wl->display, q);
    wl_proxy_set_queue((struct wl_proxy *)wl->exported, NULL);
    wl_event_queue_destroy(q);

    if (!wl->export_handle[0]) {
        kbit_wl_unexport_toplevel(wl);
        return false;
    }
    int n = snprintf(out, out_sz, "wayland:%s", wl->export_handle);
    if (n < 0 || (size_t)n >= out_sz) {
        kbit_wl_unexport_toplevel(wl);
        return false;
    }
    return true;
}

/* --- Mode 1: Standard UI Canvas --- */

uint32_t *kbit_wl_begin_frame(kbit_wl_t *wl, int *pw, int *ph,
                              int *stride_px, int *ui_scale) {
    if (!wl || !wl->configured || !wl->shm) return NULL;
    kbit_shm_buf_t *s = shm_pick(wl, wl->parent_slots, wl->phys_w, wl->phys_h,
                                 WL_SHM_FORMAT_XRGB8888, true);
    if (!s) return NULL;
    wl->parent_active_slot = (int)(s - wl->parent_slots);
    if (pw) *pw = s->w;
    if (ph) *ph = s->h;
    if (stride_px) *stride_px = s->w;
    if (ui_scale) *ui_scale = wl->ui_scale;
    return s->pixels;
}

bool kbit_wl_end_frame(kbit_wl_t *wl) {
    if (!wl || wl->parent_active_slot < 0 ||
        wl->parent_active_slot >= KBIT_WL_SHM_SLOTS) {
        return false;
    }
    kbit_shm_buf_t *s = &wl->parent_slots[wl->parent_active_slot];
    wl->parent_active_slot = -1;
    if (!s->buf) return false;

    wl->configure_pending = false;
    attach_parent(wl, s);
    arm_frame(wl, wl->surface);
    wl_surface_commit(wl->surface);
    return kbit_wl_flush(wl);
}

/* --- Mode 2: Zero-CPU-Rasterize Subsurface + Viewporter + Overlay --- */

bool kbit_wl_has_subsurface(const kbit_wl_t *wl) {
    return wl && wl->sub_ready;
}

uint32_t *kbit_wl_sub_begin_cpu(kbit_wl_t *wl, int *pw, int *ph,
                                int *stride_px) {
    if (!wl || !wl->configured || !wl->shm) return NULL;
    kbit_shm_buf_t *s = shm_pick(wl, wl->parent_slots, wl->phys_w, wl->phys_h,
                                 WL_SHM_FORMAT_XRGB8888, false);
    if (!s) return NULL;
    wl->parent_active_slot = (int)(s - wl->parent_slots);
    if (pw) *pw = s->w;
    if (ph) *ph = s->h;
    if (stride_px) *stride_px = s->w;
    return s->pixels;
}

bool kbit_wl_sub_end_cpu(kbit_wl_t *wl) {
    if (!wl || wl->parent_active_slot < 0 ||
        wl->parent_active_slot >= KBIT_WL_SHM_SLOTS) {
        return false;
    }
    kbit_shm_buf_t *s = &wl->parent_slots[wl->parent_active_slot];
    wl->parent_active_slot = -1;
    if (!s->buf) return false;

    sub_detach(&wl->layers[0], false);
    sub_detach(&wl->layers[1], true);
    sub_detach(&wl->layers[2], true);

    wl->bg_valid = false;
    wl->configure_pending = false;
    attach_parent(wl, s);
    arm_frame(wl, wl->surface);
    wl_surface_commit(wl->surface);
    return kbit_wl_flush(wl);
}

bool kbit_wl_sub_set_bg(kbit_wl_t *wl, bool checks, uint32_t bg_rgb) {
    if (!wl || !wl->configured || !wl->sub_ready ||
        wl->logical_w <= 0 || wl->logical_h <= 0) {
        return false;
    }
    if (wl->bg_valid && wl->last_bg_checks == checks &&
        wl->last_bg_lw == wl->logical_w && wl->last_bg_lh == wl->logical_h &&
        (checks || wl->last_bg_rgb == bg_rgb)) {
        return true;
    }

    /* Immediately reclaim CPU fallback or old checkerboard buffer */
    if (!wl->bg_valid || wl->last_bg_checks) {
        shm_free_pair(wl->parent_slots, false);
    }

    int bw = checks ? wl->logical_w : 1;
    int bh = checks ? wl->logical_h : 1;
    kbit_shm_buf_t *bs = shm_pick(wl, wl->parent_slots, bw, bh,
                                  WL_SHM_FORMAT_XRGB8888, false);
    if (!bs) return false;

    if (!checks) {
        bs->pixels[0] = 0xFF000000u | (bg_rgb & 0xFFFFFFu);
    } else {
        for (int y = 0; y < bh; y++) {
            uint32_t *row = bs->pixels + (size_t)y * (size_t)bw;
            for (int x = 0; x < bw; x++) {
                row[x] = (((x >> 4) ^ (y >> 4)) & 1) ? 0xFFC0C0C0u : 0xFF808080u;
            }
        }
    }

    attach_parent(wl, bs);
    wl->bg_valid = true;
    wl->last_bg_checks = checks;
    wl->last_bg_rgb = bg_rgb;
    wl->last_bg_lw = wl->logical_w;
    wl->last_bg_lh = wl->logical_h;
    return true;
}

bool kbit_wl_sub_overlay_attached(const kbit_wl_t *wl, int idx) {
    if (!wl || !wl->sub_ready || idx < 0 || idx >= KBIT_WL_SUB_LAYERS - 1) {
        return false;
    }
    return wl->layers[idx + 1].attached;
}

uint32_t *kbit_wl_sub_begin_overlay(kbit_wl_t *wl, int idx, int pw, int ph,
                                    int *stride_px) {
    if (!wl || !wl->sub_ready || idx < 0 || idx >= KBIT_WL_SUB_LAYERS - 1 ||
        pw <= 0 || ph <= 0) {
        return NULL;
    }
    kbit_sub_layer_t *l = &wl->layers[idx + 1];
    if (!l->surf) return NULL;
    for (int i = 0; i < KBIT_WL_SHM_SLOTS; i++) {
        if (l->slots[i].buf && (l->slots[i].w != pw || l->slots[i].h != ph)) {
            if (l->slots[i].busy) l->slots[i].destroy_on_release = true;
            else shm_destroy(&l->slots[i]);
        }
    }
    kbit_shm_buf_t *s = shm_pick(wl, l->slots, pw, ph,
                                 WL_SHM_FORMAT_ARGB8888, false);
    if (!s) return NULL;
    memset(s->pixels, 0, s->bytes);
    l->active_slot = (int)(s - l->slots);
    if (stride_px) *stride_px = s->w;
    return s->pixels;
}

bool kbit_wl_sub_commit_overlay(kbit_wl_t *wl, int idx,
                                int log_x, int log_y, int log_w, int log_h) {
    if (!wl || !wl->sub_ready || idx < 0 || idx >= KBIT_WL_SUB_LAYERS - 1) {
        return false;
    }
    kbit_sub_layer_t *l = &wl->layers[idx + 1];
    if (l->active_slot < 0 || l->active_slot >= KBIT_WL_SHM_SLOTS) return false;
    kbit_shm_buf_t *s = &l->slots[l->active_slot];
    l->active_slot = -1;
    if (!s->buf || log_w <= 0 || log_h <= 0) return false;

    s->busy = true;
    l->attached = true;
    wl_surface_attach(l->surf, s->buf, 0, 0);
    wp_viewport_set_destination(l->vp, log_w, log_h);
    wl_subsurface_set_position(l->sub, log_x, log_y);
    wl_surface_damage_buffer(l->surf, 0, 0, s->w, s->h);
    wl_surface_commit(l->surf);
    return true;
}

void kbit_wl_sub_hide_overlay(kbit_wl_t *wl, int idx) {
    if (!wl || !wl->sub_ready || idx < 0 || idx >= KBIT_WL_SUB_LAYERS - 1) {
        return;
    }
    sub_detach(&wl->layers[idx + 1], true);
}

bool kbit_wl_sub_present(kbit_wl_t *wl, const kbit_wl_content_t *content) {
    if (!wl || !wl->configured || !wl->sub_ready) return false;
    wl->configure_pending = false;

    kbit_sub_layer_t *il = &wl->layers[0];
    if (!content || !content->visible || content->gen == 0) {
        bool release = (!content || content->gen == 0);
        sub_detach(il, release);
        if (release) {
            KBIT_D(wl->img_buf, wl_buffer_destroy);
            wl->img_buf = NULL;
            wl->bound_img_gen = 0;
        }
        /* Content subsurface detached: arm frame on parent_surf. */
        arm_frame(wl, wl->surface);
        wl_surface_commit(wl->surface);
        return kbit_wl_flush(wl);
    }

    if (content->buf_w <= 0 || content->buf_h <= 0 ||
        content->dst_w <= 0 || content->dst_h <= 0) {
        return false;
    }

    uint32_t wl_fmt = (content->fmt == KBIT_PIX_ARGB8888)
        ? WL_SHM_FORMAT_ARGB8888 : WL_SHM_FORMAT_XRGB8888;
    struct wl_buffer *old_b = NULL;

    if (content->gen != wl->bound_img_gen) {
        struct wl_buffer *nb = NULL;
        if (content->shm_fd >= 0 && content->bytes > 0) {
            shm_free_pair(il->slots, false);
            nb = shm_wrap_fd(wl, content->shm_fd, content->bytes,
                             content->buf_w, content->buf_h, wl_fmt);
            if (!nb) return false;
            old_b = wl->img_buf;
            wl->img_buf = nb;
        } else if (content->pixels) {
            kbit_shm_buf_t *s = shm_pick(wl, il->slots,
                                         content->buf_w, content->buf_h,
                                         wl_fmt, false);
            if (!s) return false;
            old_b = wl->img_buf;
            wl->img_buf = NULL;
            wl->anim_cur = (s == &il->slots[1]) ? 1 : 0;
            memcpy(s->pixels, content->pixels,
                   (size_t)content->buf_w * (size_t)content->buf_h * 4u);
            s->busy = true;
            nb = s->buf;
        } else {
            return false;
        }
        wl->bound_img_gen = content->gen;
        il->attached = true;
        wl_surface_attach(il->surf, nb, 0, 0);
        wl_surface_damage_buffer(il->surf, 0, 0, content->buf_w, content->buf_h);
    } else if (!il->attached) {
        struct wl_buffer *ab = wl->img_buf ? wl->img_buf
                                           : il->slots[wl->anim_cur].buf;
        if (!ab) return false;
        if (!wl->img_buf) {
            il->slots[wl->anim_cur].busy = true;
            wl_surface_damage_buffer(il->surf, 0, 0,
                                     content->buf_w, content->buf_h);
        }
        il->attached = true;
        wl_surface_attach(il->surf, ab, 0, 0);
    }

    int tr = (content->wl_transform >= 0 && content->wl_transform <= 7)
        ? content->wl_transform : 0;
    wl_fixed_t mx = wl_fixed_from_int((tr & 1) ? content->buf_h : content->buf_w);
    wl_fixed_t my = wl_fixed_from_int((tr & 1) ? content->buf_w : content->buf_h);
    wl_fixed_t fx0 = clamp_fx(content->src_x, 0, mx - 1);
    wl_fixed_t fy0 = clamp_fx(content->src_y, 0, my - 1);
    wl_fixed_t fx1 = clamp_fx(content->src_x + content->src_w, fx0 + 1, mx);
    wl_fixed_t fy1 = clamp_fx(content->src_y + content->src_h, fy0 + 1, my);

    wl_surface_set_buffer_transform(il->surf, tr);
    wp_viewport_set_source(il->vp, fx0, fy0, fx1 - fx0, fy1 - fy0);
    wp_viewport_set_destination(il->vp, content->dst_w, content->dst_h);
    wl_subsurface_set_position(il->sub, content->dst_x, content->dst_y);
    set_opaque(wl, il->surf,
               content->fmt == KBIT_PIX_XRGB8888 ? content->dst_w : 0,
               content->fmt == KBIT_PIX_XRGB8888 ? content->dst_h : 0);
    wl_surface_damage(il->surf, 0, 0, content->dst_w, content->dst_h);

    /* Occlusion-safe (Umbriel): arm frame on visible content subsurface. */
    arm_frame(wl, il->surf);
    wl_surface_commit(il->surf);
    wl_surface_commit(wl->surface);
    KBIT_D(old_b, wl_buffer_destroy);
    return kbit_wl_flush(wl);
}
