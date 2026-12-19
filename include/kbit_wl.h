#ifndef KBIT_WL_H
#define KBIT_WL_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Linux input button codes (matching <linux/input-event-codes.h>) */
#ifndef KBIT_BTN_LEFT
#define KBIT_BTN_LEFT   0x110u
#define KBIT_BTN_RIGHT  0x111u
#define KBIT_BTN_MIDDLE 0x112u
#endif

/* Keyboard modifier bitmask */
#ifndef KBIT_MOD_SHIFT
#define KBIT_MOD_SHIFT  (1u << 0)
#define KBIT_MOD_CTRL   (1u << 1)
#define KBIT_MOD_ALT    (1u << 2)
#define KBIT_MOD_LOGO   (1u << 3)
#endif

typedef enum {
    KBIT_CURSOR_DEFAULT = 0,
    KBIT_CURSOR_POINTER,
    KBIT_CURSOR_TEXT,
    KBIT_CURSOR_GRABBING,
    KBIT_CURSOR_EW_RESIZE,
    KBIT_CURSOR_NS_RESIZE,
    KBIT_CURSOR_NWSE_RESIZE,
    KBIT_CURSOR_NESW_RESIZE,
    KBIT_CURSOR_GRAB,
    KBIT_CURSOR_COL_RESIZE,
    KBIT_CURSOR_ROW_RESIZE,
    KBIT_CURSOR_CROSSHAIR,
    KBIT_CURSOR_NOT_ALLOWED
} kbit_cursor_t;

typedef enum {
    KBIT_EDGE_NONE         = 0,
    KBIT_EDGE_TOP          = 1,
    KBIT_EDGE_BOTTOM       = 2,
    KBIT_EDGE_LEFT         = 4,
    KBIT_EDGE_TOP_LEFT     = 5,
    KBIT_EDGE_BOTTOM_LEFT  = 6,
    KBIT_EDGE_RIGHT        = 8,
    KBIT_EDGE_TOP_RIGHT    = 9,
    KBIT_EDGE_BOTTOM_RIGHT = 10
} kbit_resize_edge_t;

typedef enum {
    KBIT_PIX_XRGB8888 = 0,
    KBIT_PIX_ARGB8888 = 1
} kbit_pixfmt_t;

typedef struct kbit_wl kbit_wl_t;
typedef struct kbit_popup kbit_popup_t;

typedef struct {
    const char *app_id;
    const char *title;
    int init_w;
    int init_h;
    int min_w;
    int min_h;
    bool fullscreen;
    bool enable_dnd;
    bool enable_clipboard;
    bool subsurface_mode;
} kbit_wl_config_t;

typedef struct {
    void (*on_key)(void *ud, uint32_t keysym, uint32_t utf32,
                   uint32_t mods, const char *utf8);
    void (*on_pointer_move)(void *ud, int px, int py);
    void (*on_pointer_button)(void *ud, int px, int py,
                              uint32_t button, bool pressed);
    void (*on_pointer_button_time)(void *ud, int px, int py,
                                   uint32_t button, bool pressed, uint32_t time_ms);
    void (*on_pointer_leave)(void *ud);
    void (*on_pointer_drag)(void *ud, double dx_phys, double dy_phys);
    void (*on_scroll)(void *ud, double delta_y, double px, double py);
    void (*on_scroll_xy)(void *ud, double delta_x, double delta_y,
                         double px, double py);
    void (*on_resize)(void *ud, int phys_w, int phys_h,
                      int scale_120, int ui_scale);
    void (*on_drop)(void *ud, const char *data, size_t len);
    void (*on_close)(void *ud);
    /* Optional v0.4 text-input-unstable-v3 (IME) callbacks */
    void (*on_text_commit)(void *ud, const char *utf8);
    void (*on_text_preedit)(void *ud, const char *utf8,
                            int cursor_begin, int cursor_end);
} kbit_wl_callbacks_t;

typedef struct {
    uint64_t gen;           /* monotonic generation ID; 0 = detach & release */
    int shm_fd;             /* >= 0 for zero-copy memfd; -1 to copy pixels */
    const uint32_t *pixels; /* used only when shm_fd < 0 (e.g. animations) */
    size_t bytes;           /* backing byte size for shm_fd */
    int buf_w;
    int buf_h;
    kbit_pixfmt_t fmt;
    int wl_transform;       /* 0..7 matching WL_OUTPUT_TRANSFORM_* */
    double src_x;
    double src_y;
    double src_w;
    double src_h;
    int dst_x;
    int dst_y;
    int dst_w;
    int dst_h;
    bool visible;           /* false => detach subsurface without freeing img_buf */
} kbit_wl_content_t;

/* Lifecycle */
kbit_wl_t *kbit_wl_create(const kbit_wl_config_t *cfg,
                          const kbit_wl_callbacks_t *cbs, void *ud);
void kbit_wl_destroy(kbit_wl_t *wl);

/* Event loop, flush & key repeat integration */
int kbit_wl_fd(const kbit_wl_t *wl);
bool kbit_wl_is_configured(const kbit_wl_t *wl);
bool kbit_wl_can_draw(const kbit_wl_t *wl);
bool kbit_wl_needs_flush(const kbit_wl_t *wl);
bool kbit_wl_flush(kbit_wl_t *wl);
bool kbit_wl_prepare_read(kbit_wl_t *wl);
bool kbit_wl_finish_read(kbit_wl_t *wl, bool readable, bool writable);
int64_t kbit_wl_repeat_next_ms(const kbit_wl_t *wl);
int kbit_wl_repeat_timeout_ms(const kbit_wl_t *wl);
void kbit_wl_repeat_tick(kbit_wl_t *wl);

/* Geometry, window controls, CSD, cursor, clipboard, xdg-foreign */
void kbit_wl_get_size(const kbit_wl_t *wl, int *pw, int *ph,
                      int *scale_120, int *ui_scale);
void kbit_wl_logical_size(const kbit_wl_t *wl, int *lw, int *lh);
bool kbit_wl_uses_csd(const kbit_wl_t *wl);
bool kbit_wl_is_fullscreen(const kbit_wl_t *wl);
bool kbit_wl_is_maximized(const kbit_wl_t *wl);
void kbit_wl_set_title(kbit_wl_t *wl, const char *title);
void kbit_wl_set_min_size(kbit_wl_t *wl, int w, int h);
void kbit_wl_set_max_size(kbit_wl_t *wl, int w, int h);
void kbit_wl_set_fullscreen(kbit_wl_t *wl, bool fs);
void kbit_wl_toggle_fullscreen(kbit_wl_t *wl);
void kbit_wl_toggle_maximize(kbit_wl_t *wl);
void kbit_wl_minimize(kbit_wl_t *wl);
void kbit_wl_start_move(kbit_wl_t *wl);
void kbit_wl_start_resize(kbit_wl_t *wl, kbit_resize_edge_t edge);
void kbit_wl_set_cursor(kbit_wl_t *wl, kbit_cursor_t cursor);
bool kbit_wl_clipboard_read(kbit_wl_t *wl, char *buf, size_t cap,
                            size_t *out_len);
bool kbit_wl_clipboard_write(kbit_wl_t *wl, const char *utf8);
bool kbit_wl_primary_read(kbit_wl_t *wl, char *buf, size_t cap,
                          size_t *out_len);
bool kbit_wl_primary_write(kbit_wl_t *wl, const char *utf8);
bool kbit_wl_export_toplevel(kbit_wl_t *wl, char *out, size_t out_sz);
void kbit_wl_unexport_toplevel(kbit_wl_t *wl);

/* Optional v0.4 IME (text-input-unstable-v3) control */
void kbit_wl_text_input_enable(kbit_wl_t *wl, bool enable,
                               int x, int y, int w, int h);

/* Optional v0.4 native xdg_popup surface (single-buffer SHM matching kbit_wl) */
kbit_popup_t *kbit_wl_popup_create(kbit_wl_t *wl, int anchor_x, int anchor_y,
                                   int anchor_w, int anchor_h, int w, int h);
uint32_t     *kbit_wl_popup_pixels(kbit_popup_t *p, int *w, int *h,
                                   int *stride_px, int *ui_scale);
bool          kbit_wl_popup_present(kbit_popup_t *p);
bool          kbit_wl_popup_resize(kbit_popup_t *p, int w, int h);
void          kbit_wl_popup_destroy(kbit_popup_t *p);

/* Mode 1: Standard UI Canvas (2-slot memfd XRGB8888 SHM ring) */
uint32_t *kbit_wl_begin_frame(kbit_wl_t *wl, int *pw, int *ph,
                              int *stride_px, int *ui_scale);
bool kbit_wl_end_frame(kbit_wl_t *wl);

/* Mode 2: Zero-CPU-Rasterize Subsurface + Viewporter + Overlay stack */
bool kbit_wl_has_subsurface(const kbit_wl_t *wl);
uint32_t *kbit_wl_sub_begin_cpu(kbit_wl_t *wl, int *pw, int *ph,
                                int *stride_px);
bool kbit_wl_sub_end_cpu(kbit_wl_t *wl);
bool kbit_wl_sub_set_bg(kbit_wl_t *wl, bool checks, uint32_t bg_rgb);
bool kbit_wl_sub_overlay_attached(const kbit_wl_t *wl, int idx);
uint32_t *kbit_wl_sub_begin_overlay(kbit_wl_t *wl, int idx, int pw, int ph,
                                    int *stride_px);
bool kbit_wl_sub_commit_overlay(kbit_wl_t *wl, int idx,
                                int log_x, int log_y, int log_w, int log_h);
void kbit_wl_sub_hide_overlay(kbit_wl_t *wl, int idx);
bool kbit_wl_sub_present(kbit_wl_t *wl, const kbit_wl_content_t *content);

#endif /* KBIT_WL_H */
