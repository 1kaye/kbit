#ifndef KBIT_H
#define KBIT_H

#include "kbit_wl.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

#define KBIT_VERSION_MAJOR 0
#define KBIT_VERSION_MINOR 5
#define KBIT_VERSION_PATCH 0
#define KBIT_VERSION_STR   "0.5.0"

const char *kbit_version_string(void);

/* ---- Common keysyms (compatible with xkbcommon without leaking XKB headers) ---- */
#define KBIT_KEY_SPACE        0x0020u
#define KBIT_KEY_BACKSPACE    0xFF08u
#define KBIT_KEY_TAB          0xFF09u
#define KBIT_KEY_RETURN       0xFF0Du
#define KBIT_KEY_ESCAPE       0xFF1Bu
#define KBIT_KEY_HOME         0xFF50u
#define KBIT_KEY_LEFT         0xFF51u
#define KBIT_KEY_UP           0xFF52u
#define KBIT_KEY_RIGHT        0xFF53u
#define KBIT_KEY_DOWN         0xFF54u
#define KBIT_KEY_PAGE_UP      0xFF55u
#define KBIT_KEY_PAGE_DOWN    0xFF56u
#define KBIT_KEY_END          0xFF57u
#define KBIT_KEY_KP_ENTER     0xFF8Du
#define KBIT_KEY_ISO_LEFT_TAB 0xFE20u
#define KBIT_KEY_DELETE       0xFFFFu

/* Monotonic clock in milliseconds. */
int64_t kbit_now_ms(void);

/* ============================================================================
 * 1. Font (8x16 monospace bitmap + UTF-8 + UI glyphs + translucent bar)
 * ============================================================================ */
#define KBIT_FONT_W         8
#define KBIT_FONT_H         16
#define KBIT_FONT_SCALE_MIN 1
#define KBIT_FONT_SCALE_MAX 16

enum {
    KBIT_TEXT_NORMAL    = 0,
    KBIT_TEXT_BOLD      = 1u << 0,
    KBIT_TEXT_ITALIC    = 1u << 1,
    KBIT_TEXT_UNDERLINE = 1u << 2,
    KBIT_TEXT_STRIKE    = 1u << 3
};

typedef struct kbit_font_backend {
    int  (*line_h)(void *ud, int scale);
    int  (*glyph_w)(void *ud, uint32_t cp, int scale);
    void (*draw_glyph)(void *ud, uint32_t *buf, int bw, int bh, int stride,
                       int x, int y, uint32_t cp, uint32_t fg, int scale,
                       uint32_t style);
    bool  is_mono;
    void *ud;
} kbit_font_backend_t;

void                       kbit_font_set_backend(const kbit_font_backend_t *backend);
const kbit_font_backend_t *kbit_font_get_backend(void);
int                        kbit_font_clamp_scale(int scale);
const uint8_t *kbit_font_glyph(uint32_t cp);
uint32_t       kbit_utf8_next(const char **p);
int            kbit_font_char_count(const char *s);
int            kbit_font_text_width(const char *s, int scale);
int            kbit_font_x_for_byte(const char *s, int byte_pos, int scale);
int            kbit_font_byte_for_x(const char *s, int target_x, int scale);
bool           kbit_font_wrap_next(const char *s, size_t len, int max_w, int scale,
                                   size_t *offset_io, size_t *line_len_out);
void           kbit_font_draw_glyph(uint32_t *buf, int bw, int bh, int stride,
                                    int x, int y, uint32_t cp, uint32_t fg, int scale);
int            kbit_font_draw_text(uint32_t *buf, int bw, int bh, int stride,
                                   int x, int y, const char *s, uint32_t fg, int scale);
int            kbit_font_draw_text_clipped(uint32_t *buf, int bw, int bh, int stride,
                                           int x, int y, int max_w, const char *s,
                                           uint32_t fg, int scale);
int            kbit_font_draw_text_styled(uint32_t *buf, int bw, int bh, int stride,
                                          int x, int y, const char *s, uint32_t fg,
                                          int scale, uint32_t style);
void           kbit_font_draw_bar(uint32_t *buf, int bw, int bh, int y_top, int scale,
                                  const char *text, int cursor_pos, uint32_t fg_rgb,
                                  uint8_t fg_alpha, uint32_t bg_rgb, uint8_t bg_alpha);

/* ============================================================================
 * 2. 2D Software Canvas & Theme (pure-black kimv/kdown default aesthetic)
 * ============================================================================ */
typedef struct {
    int x, y, w, h;
} kbit_rect_t;

typedef struct {
    uint32_t   *px;
    int         w, h, stride, scale;
    kbit_rect_t clip;
} kbit_canvas_t;

typedef struct {
    uint32_t bg, bar_bg, sub_bg, panel_bg;
    uint32_t hairline, row_sep, row_sel, row_hover, hover_bg, accent;
    uint32_t pill_bg, pill_hover, pill_bdr, pill_act_bg, pill_act_fg;
    uint32_t btn_dis_bg, btn_dis_fg;
    uint32_t text_pri, text_sec, text_dim;
    uint32_t track_bg, prog_run, prog_done, prog_err, prog_queue;
    uint32_t scroll_trk, scroll_thm;
    uint32_t input_bg, input_bdr, input_focus;
    uint32_t green, green_bg, green_bdr;
    uint32_t amber, amber_bg, amber_bdr;
    uint32_t red, red_bg, red_bdr;
} kbit_theme_t;

kbit_theme_t  kbit_theme_default(void);
kbit_canvas_t kbit_canvas_make(uint32_t *px, int w, int h, int stride, int scale);
kbit_rect_t   kbit_canvas_clip(kbit_canvas_t *c, kbit_rect_t r);
void          kbit_canvas_unclip(kbit_canvas_t *c, kbit_rect_t prev);
bool          kbit_rect_contains(kbit_rect_t r, int x, int y);
kbit_rect_t   kbit_rect_intersect(kbit_rect_t a, kbit_rect_t b);

void kbit_draw_clear(kbit_canvas_t *c, uint32_t rgb);
void kbit_draw_rect(kbit_canvas_t *c, kbit_rect_t r, uint32_t rgb);
void kbit_draw_rect_outline(kbit_canvas_t *c, kbit_rect_t r, uint32_t rgb, int thick);
void kbit_draw_hline(kbit_canvas_t *c, int x, int y, int w, uint32_t rgb, int thick);
void kbit_draw_vline(kbit_canvas_t *c, int x, int y, int h, uint32_t rgb, int thick);
void kbit_draw_circle(kbit_canvas_t *c, int cx, int cy, int radius, uint32_t rgb);
int  kbit_draw_text(kbit_canvas_t *c, int x, int y, const char *s, uint32_t rgb);
int  kbit_draw_text_clipped(kbit_canvas_t *c, int x, int y, int max_w,
                            const char *s, uint32_t rgb);
void kbit_draw_text_selected(kbit_canvas_t *c, int x, int y, const char *s,
                             int sel_start, int sel_end,
                             uint32_t fg, uint32_t sel_bg, uint32_t sel_fg);
void kbit_draw_progress(kbit_canvas_t *c, kbit_rect_t r, float frac,
                        uint32_t track_rgb, uint32_t fill_rgb);
void kbit_draw_scrollbar(kbit_canvas_t *c, kbit_rect_t track,
                         int total_px, int view_px, int scroll_px,
                         uint32_t trk_rgb, uint32_t thm_rgb);
void kbit_draw_scrollbar_h(kbit_canvas_t *c, kbit_rect_t track,
                           int total_px, int view_px, int scroll_px,
                           uint32_t trk_rgb, uint32_t thm_rgb);
typedef enum {
    KBIT_IMG_XRGB8888 = 0,
    KBIT_IMG_ARGB8888 = 1,
    KBIT_IMG_RGBA8888 = 2
} kbit_img_fmt_t;

typedef struct {
    const uint32_t *px;
    int             w, h, stride; /* stride in pixels */
    kbit_img_fmt_t  fmt;
} kbit_image_t;

typedef enum {
    KBIT_EASE_LINEAR = 0,
    KBIT_EASE_OUT_QUAD,
    KBIT_EASE_IN_OUT_QUAD,
    KBIT_EASE_OUT_CUBIC
} kbit_ease_t;

typedef struct {
    float   val, from, to;
    int64_t start_ms;
    int     duration_ms;
    bool    active;
} kbit_anim_t;

void kbit_draw_focus_ring(kbit_canvas_t *c, kbit_rect_t r, uint32_t color);
int  kbit_draw_text_styled(kbit_canvas_t *c, int x, int y, const char *s,
                           uint32_t rgb, uint32_t style);
int  kbit_draw_text_styled_clipped(kbit_canvas_t *c, int x, int y, int max_w,
                                   const char *s, uint32_t rgb, uint32_t style);
void kbit_draw_image(kbit_canvas_t *c, int x, int y,
                     const kbit_image_t *img, uint8_t alpha);
void kbit_draw_image_scaled(kbit_canvas_t *c, kbit_rect_t dst,
                            const kbit_image_t *img, bool bilinear, uint8_t alpha);

/* ============================================================================
 * 3. Immediate-Mode Micro-UI (zero Wayland headers, zero malloc per frame)
 * ============================================================================ */
#ifndef KBIT_UI_MAX_NODES
#define KBIT_UI_MAX_NODES 384
#endif
#define KBIT_UI_MAX_STACK         24
#define KBIT_UI_OVERLAY_STACK_MAX 4
#define KBIT_UI_ID_MAX            64
#define KBIT_UI_LABEL_MAX         96

typedef enum {
    KBIT_W_CONTAINER = 0,
    KBIT_W_LABEL,
    KBIT_W_BADGE,
    KBIT_W_BUTTON,
    KBIT_W_TOGGLE,
    KBIT_W_CHECKBOX,
    KBIT_W_RADIO,
    KBIT_W_TAB,
    KBIT_W_PILL,
    KBIT_W_SLIDER,
    KBIT_W_PROGRESS,
    KBIT_W_TEXT_INPUT,
    KBIT_W_SCROLL_LIST,
    KBIT_W_LIST_ITEM,
    KBIT_W_DIVIDER,
    KBIT_W_TOAST,
    KBIT_W_CUSTOM,
    KBIT_W_KV_ROW,
    KBIT_W_SELECT,
    KBIT_W_MODAL,
    KBIT_W_POPOVER,
    KBIT_W_MENU,
    KBIT_W_DROPDOWN,
    KBIT_W_TOOLTIP,
    KBIT_W_TEXT_VIEW,
    KBIT_W_TABLE,
    KBIT_W_CANVAS,
    KBIT_W_STEPPER,
    KBIT_W_CHIP,
    KBIT_W_ACCORDION,
    KBIT_W_SPLIT_HANDLE,
    KBIT_W_SCROLL_AREA,
    KBIT_W_TEXT_AREA,
    KBIT_W_DND_TARGET
} kbit_widget_kind_t;

typedef enum {
    KBIT_BTN_NORMAL = 0,
    KBIT_BTN_PRIMARY,
    KBIT_BTN_ACTIVE,
    KBIT_BTN_DANGER,
    KBIT_BTN_DISABLED,
    KBIT_BTN_GHOST
} kbit_btn_style_t;

typedef enum {
    KBIT_CSD_NONE = 0,
    KBIT_CSD_MOVE,
    KBIT_CSD_MAXIMIZE,
    KBIT_CSD_MINIMIZE,
    KBIT_CSD_CLOSE
} kbit_csd_action_t;

typedef struct {
    char               id[KBIT_UI_ID_MAX];
    char               label[KBIT_UI_LABEL_MAX];
    char               value[64];
    kbit_widget_kind_t kind;
    kbit_rect_t        rect;
    kbit_rect_t        clip;
    int                parent_idx;
    bool               interactive;
    bool               hovered;
    bool               focused;
    bool               active;
    bool               disabled;
    bool               clipped_label;
    int                layer;
} kbit_node_t;

typedef struct {
    kbit_rect_t bounds;
    kbit_rect_t clip;
    kbit_rect_t prev_clip;
    int         cur_x, cur_y;
    int         gap, pad;
    int         dir; /* 0 = vbox, 1 = hbox */
    int         node_idx;
    bool        is_split;
    kbit_rect_t split_second;
} kbit_layout_t;

typedef struct {
    int         scroll_px;
    int         selected_idx;
    int         item_count;
    int         item_h;
    int         view_h;
    int         visible_first;
    int         visible_last;
    kbit_rect_t list_rect;
    kbit_rect_t prev_clip;
    int         list_node_idx;
} kbit_scroll_state_t;

typedef bool (*kbit_clip_read_cb)(void *user, char *buf, size_t cap, size_t *out_len);
typedef bool (*kbit_clip_write_cb)(void *user, const char *utf8);

typedef struct {
    kbit_canvas_t canvas;
    kbit_theme_t  theme;
    int64_t       now_ms;

    /* Pointer & keyboard frame input */
    int      mouse_x, mouse_y;
    int      mouse_prev_x, mouse_prev_y;
    bool     mouse_in;
    bool     mouse_down;
    bool     mouse_pressed;
    bool     mouse_released;
    uint32_t mouse_down_mask;
    uint32_t mouse_pressed_mask;
    uint32_t mouse_released_mask;
    int      drag_start_x, drag_start_y;
    uint32_t drag_button;
    int      click_count;
    int64_t  last_click_ms;
    int      last_click_x, last_click_y;
    uint32_t last_click_btn;
    double   scroll_delta;
    double   scroll_delta_x;
    uint32_t key_sym;
    uint32_t key_mods;
    char     key_utf8[32];
    bool     has_key;
    bool     key_consumed;

    /* Persistent interaction state */
    char          focus_id[KBIT_UI_ID_MAX];
    char          active_id[KBIT_UI_ID_MAX];
    int           caret_pos;
    bool          text_select_all;
    char          sel_id[KBIT_UI_ID_MAX];
    int           sel_anchor;
    int           sel_head;
    int           text_scroll_x;
    bool          text_dragging;
    bool          text_focus_select_all;
    kbit_cursor_t cursor;
    bool          wants_redraw;
    bool          dirty_hint;

    /* Optional clipboard & primary-selection hooks (auto-wired by kbit_loop_set_ui) */
    kbit_clip_read_cb  clip_read_cb;
    kbit_clip_write_cb clip_write_cb;
    void              *clip_user;
    kbit_clip_read_cb  primary_read_cb;
    kbit_clip_write_cb primary_write_cb;
    void              *primary_user;

    /* Scrollbar / split / table drag state */
    char  scroll_drag_id[KBIT_UI_ID_MAX];
    int   scroll_drag_offset;
    int   scroll_drag_start_off;
    char  resize_id[KBIT_UI_ID_MAX];
    float resize_start_val;
    int   resize_start_px;

    /* Modal & non-modal overlay layer state */
    int    modal_depth;
    bool   modal_active;
    bool   prev_modal_active;
    bool   modal_input_stashed;
    bool   stash_mouse_pressed;
    bool   stash_has_key;
    double stash_scroll_delta;
    double stash_scroll_delta_x;
    int    overlay_depth;
    char   overlay_id[KBIT_UI_ID_MAX];
    int    overlay_x, overlay_y, overlay_w, overlay_h;
    bool   overlay_hit_block;
    bool   prev_overlay_active;

    /* Tooltip state */
    char    tooltip_id[KBIT_UI_ID_MAX];
    int64_t tooltip_hover_ms;
    int     tooltip_x, tooltip_y;

    /* Toast */
    char    toast_msg[160];
    int64_t toast_until_ms;

    /* Layout stack & per-frame node table */
    kbit_layout_t stack[KBIT_UI_MAX_STACK];
    int           stack_depth;
    kbit_node_t   nodes[KBIT_UI_MAX_NODES];
    int           node_count;
    int           node_overflow_count;
    int           auto_id_seq;

    /* v0.4 animation / timer wakeup hint (-1 = none) */
    int           next_timer_ms;

    /* v0.4 IME preedit state */
    char          ime_preedit[128];
    int           ime_preedit_c0;
    int           ime_preedit_c1;
    bool          ime_want_active;
    kbit_rect_t   ime_rect;

    /* v0.4 internal drag-and-drop & external file drop state */
    char          dnd_type[32];
    const void   *dnd_data;
    size_t        dnd_size;
    char          dnd_label[64];
    char          dnd_src_id[KBIT_UI_ID_MAX];
    bool          dnd_active;
    bool          dnd_dropped;
    char          drop_files[1024];
    int           drop_x, drop_y;
    bool          has_drop_files;

    /* v0.4 nested overlay stack (overlay_id/x/y/w/h remain synced with top) */
    kbit_rect_t   overlay_stack[KBIT_UI_OVERLAY_STACK_MAX];
    char          overlay_stack_id[KBIT_UI_OVERLAY_STACK_MAX][KBIT_UI_ID_MAX];

    /* v0.4 keyboard table focus tracking */
    char          table_focus_id[KBIT_UI_ID_MAX];

    /* v0.5 layout/overlay/state invariants */
    int           stack_overflow_depth;
    uint32_t      ui_gen;
    uint32_t      stash_mouse_pressed_mask;
    uint32_t      stash_mouse_released_mask;
    kbit_rect_t   prev_overlay_rects[KBIT_UI_OVERLAY_STACK_MAX];
    int           prev_overlay_count;
} kbit_ui_t;

typedef struct {
    kbit_rect_t rect;
    int         local_mx, local_my;
    int         drag_dx, drag_dy;
    bool        hovered, pressed, dragging, clicked, right_clicked, double_clicked;
    double      scroll_x, scroll_y;
} kbit_canvas_state_t;

typedef struct {
    kbit_rect_t bounds;
    kbit_rect_t prev_clip;
    int         cols;
    int         gap;
    int         row_h;
    int         cur_col;
    int         cur_row;
} kbit_grid_t;

typedef struct {
    const char *placeholder;
    const char *prefix;
    const char *locked_suffix;
    bool        select_all_on_focus;
    bool        password;
    bool        read_only;
    bool        auto_focus;
    bool       *out_submitted;
} kbit_text_input_opts_t;

typedef struct {
    const char *label;
    float       width;      /* >1: logical px, (0..1]: fraction, 0: flex */
    float       min_width;  /* logical px */
    bool        resizable;
    bool        sortable;
} kbit_table_col_t;

typedef struct {
    int  sort_col;
    bool sort_desc;
} kbit_table_sort_t;

#define KBIT_TABLE_MAX_COLS 16
typedef struct {
    kbit_rect_t       rect;
    kbit_rect_t       prev_clip;
    kbit_rect_t       row_rect;
    kbit_table_col_t *cols;
    int               ncols;
    int               col_x[KBIT_TABLE_MAX_COLS];
    int               col_w[KBIT_TABLE_MAX_COLS];
    int               header_h;
    int               row_y;
    int               cur_row;
    int               scroll_px;
    int               content_h;
    int              *scroll_ptr;
    int              *scroll_x_ptr;
    int               scroll_x;
    int               node_idx;
    bool              resizing;
    bool              sort_changed;
} kbit_table_t;

typedef struct {
    int         scroll_x, scroll_y;
    int         content_w, content_h;
    int         max_y;
    kbit_rect_t rect;
    kbit_rect_t view_rect;
    kbit_rect_t prev_clip;
    bool        show_vbar, show_hbar;
    int         start_node;
    int         saved_cx, saved_cy;
    bool        pushed;
} kbit_scroll_area_t;

typedef struct {
    const char *placeholder;
    bool        read_only;
    bool        auto_focus;
    bool        word_wrap;
} kbit_text_area_opts_t;

void               kbit_ui_init(kbit_ui_t *ui);
void               kbit_ui_set_theme(kbit_ui_t *ui, const kbit_theme_t *theme);
void               kbit_ui_set_clipboard(kbit_ui_t *ui, kbit_clip_read_cb read_cb,
                                         kbit_clip_write_cb write_cb, void *user);
void               kbit_ui_set_primary_cb(kbit_ui_t *ui, kbit_clip_read_cb read_cb,
                                          kbit_clip_write_cb write_cb, void *user);
void               kbit_ui_set_time(kbit_ui_t *ui, int64_t now_ms);
void               kbit_ui_begin(kbit_ui_t *ui, kbit_canvas_t canvas, int64_t now_ms);
void               kbit_ui_end(kbit_ui_t *ui);
bool               kbit_ui_mouse_move(kbit_ui_t *ui, int x, int y);
void               kbit_ui_mouse_button(kbit_ui_t *ui, int x, int y, uint32_t btn, bool pressed);
void               kbit_ui_mouse_button_time(kbit_ui_t *ui, int x, int y, uint32_t btn,
                                             bool pressed, uint32_t time_ms);
void               kbit_ui_mouse_leave(kbit_ui_t *ui);
void               kbit_ui_scroll(kbit_ui_t *ui, double delta_y);
void               kbit_ui_scroll_xy(kbit_ui_t *ui, double delta_x, double delta_y);
void               kbit_ui_key(kbit_ui_t *ui, uint32_t keysym, uint32_t mods, const char *utf8);
bool               kbit_ui_shortcut(kbit_ui_t *ui, uint32_t keysym, uint32_t mods);
bool               kbit_ui_mouse_down(const kbit_ui_t *ui, uint32_t btn);
bool               kbit_ui_mouse_pressed(const kbit_ui_t *ui, uint32_t btn);
bool               kbit_ui_mouse_released(const kbit_ui_t *ui, uint32_t btn);
int                kbit_ui_click_count(const kbit_ui_t *ui);
int                kbit_ui_drag_dx(const kbit_ui_t *ui);
int                kbit_ui_drag_dy(const kbit_ui_t *ui);
void               kbit_ui_set_focus(kbit_ui_t *ui, const char *id);
const char        *kbit_ui_focused_id(const kbit_ui_t *ui);
void               kbit_ui_clear_focus(kbit_ui_t *ui);
kbit_cursor_t      kbit_ui_cursor(const kbit_ui_t *ui);
bool               kbit_ui_wants_redraw(const kbit_ui_t *ui);
int64_t            kbit_ui_next_timer_ms(const kbit_ui_t *ui);
bool               kbit_ui_overflowed(const kbit_ui_t *ui);
int                kbit_ui_overflow_count(const kbit_ui_t *ui);
void               kbit_ui_ime_preedit(kbit_ui_t *ui, const char *utf8, int c0, int c1);
void               kbit_ui_ime_commit(kbit_ui_t *ui, const char *utf8);
void               kbit_ui_drop_files(kbit_ui_t *ui, int x, int y, const char *uri_or_paths);
bool               kbit_ui_take_drop(kbit_ui_t *ui, kbit_rect_t r, char *out, size_t cap);
float              kbit_anim_step(kbit_ui_t *ui, kbit_anim_t *a, float target,
                                  int duration_ms, kbit_ease_t ease);
void               kbit_anim_set(kbit_anim_t *a, float val);
const kbit_node_t *kbit_ui_nodes(const kbit_ui_t *ui, int *out_count);
const kbit_node_t *kbit_ui_find_node(const kbit_ui_t *ui, const char *id);

/* Layout containers (w <= 0 or h <= 0 fills remaining space in parent) */
void        kbit_vbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap);
void        kbit_vbox_end(kbit_ui_t *ui);
void        kbit_hbox_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap);
void        kbit_hbox_end(kbit_ui_t *ui);
void        kbit_topbar_begin(kbit_ui_t *ui, const char *id, int h_log);
void        kbit_topbar_end(kbit_ui_t *ui);
void        kbit_statusbar_begin(kbit_ui_t *ui, const char *id, int h_log);
void        kbit_statusbar_end(kbit_ui_t *ui);
void        kbit_body_begin(kbit_ui_t *ui, const char *id, int reserve_bottom_log,
                            int pad_log, int gap_log);
void        kbit_body_end(kbit_ui_t *ui);
void        kbit_row_begin(kbit_ui_t *ui, const char *id, int h_log, int gap_log);
void        kbit_row_end(kbit_ui_t *ui);
void        kbit_panel_begin(kbit_ui_t *ui, const char *id, int w, int h, int pad, int gap,
                             uint32_t bg, uint32_t bdr);
void        kbit_panel_end(kbit_ui_t *ui);
void        kbit_split_begin(kbit_ui_t *ui, const char *id, bool vertical, float ratio, int gap);
bool        kbit_split_begin_drag(kbit_ui_t *ui, const char *id, bool vertical,
                                  float *ratio, float min_frac, float max_frac, int gap);
void        kbit_split_next(kbit_ui_t *ui);
void        kbit_split_end(kbit_ui_t *ui);
void        kbit_grid_begin(kbit_ui_t *ui, const char *id, kbit_grid_t *g,
                            int cols, int gap_log, int row_h_log);
kbit_rect_t kbit_grid_cell(kbit_ui_t *ui, kbit_grid_t *g, int colspan);
void        kbit_grid_end(kbit_ui_t *ui, kbit_grid_t *g);
bool        kbit_canvas_begin(kbit_ui_t *ui, const char *id, int w, int h,
                              kbit_canvas_state_t *out);
void        kbit_canvas_end(kbit_ui_t *ui);
void        kbit_spacer(kbit_ui_t *ui, int size_log);
void        kbit_spacer_flex(kbit_ui_t *ui, int reserve_tail_px);
void        kbit_divider(kbit_ui_t *ui);
int         kbit_measure_button_w(const kbit_ui_t *ui, const char *label);
int         kbit_measure_badge_w(const kbit_ui_t *ui, const char *text);
kbit_rect_t kbit_alloc_rect(kbit_ui_t *ui, int w, int h);
int         kbit_register_custom(kbit_ui_t *ui, const char *id, const char *label,
                                 kbit_rect_t r, bool interactive,
                                 bool *out_clicked, bool *out_hovered);

/* Widgets */
void              kbit_label(kbit_ui_t *ui, const char *id, const char *text, uint32_t color);
void              kbit_label_centered(kbit_ui_t *ui, const char *id, const char *text,
                                      uint32_t color);
bool              kbit_label_selectable(kbit_ui_t *ui, const char *id, const char *text,
                                        uint32_t color);
bool              kbit_text_view(kbit_ui_t *ui, const char *id, const char *text,
                                 int h_px, int *scroll_px);
bool              kbit_text_area(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                                 int h_px, int *scroll_px,
                                 const kbit_text_area_opts_t *opts);
bool              kbit_badge(kbit_ui_t *ui, const char *id, const char *text,
                             uint32_t fg, uint32_t bg, uint32_t bdr, bool clickable);
bool              kbit_button(kbit_ui_t *ui, const char *id, const char *label,
                              kbit_btn_style_t style);
bool              kbit_toggle(kbit_ui_t *ui, const char *id, const char *label, bool *val);
bool              kbit_checkbox(kbit_ui_t *ui, const char *id, const char *label, bool *val);
bool              kbit_radio(kbit_ui_t *ui, const char *id, const char *label,
                             int *val, int option_val);
bool              kbit_stepper_i(kbit_ui_t *ui, const char *id, const char *label,
                                 int *val, int min_v, int max_v, int step);
bool              kbit_chip(kbit_ui_t *ui, const char *id, const char *label,
                            bool selected, bool removable, bool *removed_out);
bool              kbit_accordion_begin(kbit_ui_t *ui, const char *id,
                                       const char *title, bool *open);
void              kbit_accordion_end(kbit_ui_t *ui);
bool              kbit_tabs(kbit_ui_t *ui, const char *id, const char *const *labels,
                            int count, int *active_idx);
bool              kbit_pills(kbit_ui_t *ui, const char *id, const char *const *labels,
                             int count, int *active_idx);
bool              kbit_select(kbit_ui_t *ui, const char *id, const char *label,
                              const char *const *options, int count, int *idx);
bool              kbit_dropdown(kbit_ui_t *ui, const char *id, const char *label,
                                const char *const *options, int count, int *idx, bool *open);
bool              kbit_kv_row(kbit_ui_t *ui, const char *id, const char *key,
                              const char *val, uint32_t val_color, bool clickable);
void              kbit_modal_begin(kbit_ui_t *ui, const char *id, const char *title,
                                   int w_log, int h_log);
void              kbit_modal_end(kbit_ui_t *ui);
bool              kbit_popover_begin(kbit_ui_t *ui, const char *id, kbit_rect_t anchor,
                                     int w_log, int h_log, bool *open);
void              kbit_popover_end(kbit_ui_t *ui);
bool              kbit_context_menu_begin(kbit_ui_t *ui, const char *id, bool *open,
                                          int *ax, int *ay, int w_log);
bool              kbit_context_menu_item(kbit_ui_t *ui, const char *label,
                                         const char *shortcut, bool disabled);
void              kbit_context_menu_sep(kbit_ui_t *ui);
void              kbit_context_menu_end(kbit_ui_t *ui);
void              kbit_tooltip(kbit_ui_t *ui, kbit_rect_t target, const char *text);
bool              kbit_slider_f(kbit_ui_t *ui, const char *id, const char *label,
                                float *val, float min_v, float max_v, int width_log);
bool              kbit_slider_i(kbit_ui_t *ui, const char *id, const char *label,
                                int *val, int min_v, int max_v, int width_log);
void              kbit_progress(kbit_ui_t *ui, const char *id, float frac, int height_log,
                                uint32_t fill_rgb, const char *label);
bool              kbit_text_input(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                                  const char *placeholder, int width_log, bool *out_submitted);
bool              kbit_text_input_ex(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                                     int width_log, const kbit_text_input_opts_t *opts);
void              kbit_scroll_list_begin(kbit_ui_t *ui, const char *id,
                                         kbit_scroll_state_t *st, int item_count,
                                         int item_h_log, int h_px);
void              kbit_scroll_section(kbit_ui_t *ui, const char *title);
bool              kbit_scroll_list_item(kbit_ui_t *ui, kbit_scroll_state_t *st, int idx,
                                        const char *id, const char *label,
                                        kbit_rect_t *out_rect, bool *out_clicked,
                                        bool *out_hovered);
void              kbit_scroll_list_end(kbit_ui_t *ui, kbit_scroll_state_t *st);
bool              kbit_scroll_area_begin(kbit_ui_t *ui, const char *id,
                                         kbit_scroll_area_t *st, int w_px, int h_px,
                                         int content_w, int content_h);
void              kbit_scroll_area_end(kbit_ui_t *ui, kbit_scroll_area_t *st);
bool              kbit_dnd_source(kbit_ui_t *ui, const char *id, kbit_rect_t r,
                                  const char *type, const void *data, size_t size,
                                  const char *label);
bool              kbit_dnd_target(kbit_ui_t *ui, const char *id, kbit_rect_t r,
                                  const char *accept_type, const void **out_data,
                                  size_t *out_size, bool *out_hovered);
bool              kbit_table_begin(kbit_ui_t *ui, const char *id, kbit_table_t *st,
                                   kbit_table_col_t *cols, int ncols, int *scroll_px,
                                   int content_h, kbit_table_sort_t *sort_io, int h_px);
bool              kbit_table_row_begin(kbit_ui_t *ui, kbit_table_t *st, int row_idx,
                                       int row_h_log, bool selected, bool *clicked_out);
kbit_rect_t       kbit_table_cell(kbit_ui_t *ui, const kbit_table_t *st, int col_idx);
void              kbit_table_row_end(kbit_ui_t *ui, kbit_table_t *st);
void              kbit_table_end(kbit_ui_t *ui, kbit_table_t *st);
bool              kbit_table_nav(kbit_ui_t *ui, kbit_table_t *st, int row_count,
                                 int row_h_px, int *sel_row_io, bool *out_activated);
void              kbit_table_set_scroll_x(kbit_table_t *st, int *scroll_x_ptr);
void              kbit_toast_show(kbit_ui_t *ui, const char *msg, int64_t duration_ms,
                                  int64_t now_ms);
void              kbit_toast_draw(kbit_ui_t *ui);
kbit_csd_action_t kbit_csd_titlebar(kbit_ui_t *ui, const char *title, bool maximized);

/* ============================================================================
 * 4. Single-Threaded Event Loop + Optional KBIT_INSPECT=1 Debug Socket
 * ============================================================================ */
#define KBIT_LOOP_MAX_FDS    192
#define KBIT_LOOP_MAX_TIMERS 32

typedef void (*kbit_fd_cb)(int fd, short revents, void *user);
typedef void (*kbit_timer_cb)(int timer_id, void *user);
typedef void (*kbit_sigchld_cb)(void *user);
typedef void (*kbit_draw_cb)(kbit_ui_t *ui, void *user);

typedef struct {
    int        fd;
    short      events;
    kbit_fd_cb cb;
    void      *user;
} kbit_watch_fd_t;

typedef struct {
    int           id;
    int64_t       due_ms;
    int64_t       interval_ms;
    kbit_timer_cb cb;
    void         *user;
    bool          active;
} kbit_timer_t;

typedef struct {
    kbit_wl_t      *wl;
    kbit_ui_t      *ui;
    kbit_draw_cb    draw_cb;
    void           *draw_user;
    kbit_sigchld_cb sigchld_cb;
    void           *sigchld_user;

    kbit_watch_fd_t fds[KBIT_LOOP_MAX_FDS];
    int             fd_count;
    kbit_timer_t    timers[KBIT_LOOP_MAX_TIMERS];
    int             next_timer_id;

    bool dirty;
    bool running;
    int  inspect_fd;
    char inspect_path[128];

    int64_t  last_frame_us;
    uint64_t frame_count;
} kbit_loop_t;

void kbit_loop_init(kbit_loop_t *loop, kbit_wl_t *wl);
void kbit_loop_free(kbit_loop_t *loop);
bool kbit_loop_watch_fd(kbit_loop_t *loop, int fd, short events, kbit_fd_cb cb, void *user);
void kbit_loop_unwatch_fd(kbit_loop_t *loop, int fd);
void kbit_loop_clear_fds(kbit_loop_t *loop);
int  kbit_loop_add_timer(kbit_loop_t *loop, int64_t delay_ms, int64_t interval_ms,
                         kbit_timer_cb cb, void *user);
void kbit_loop_cancel_timer(kbit_loop_t *loop, int timer_id);
void kbit_loop_set_sigchld(kbit_loop_t *loop, kbit_sigchld_cb cb, void *user);
void kbit_loop_set_ui(kbit_loop_t *loop, kbit_ui_t *ui, kbit_draw_cb draw_cb, void *draw_user);
void kbit_ui_handle_csd(kbit_ui_t *ui, kbit_wl_t *wl, kbit_loop_t *loop, const char *title);
void kbit_loop_mark_dirty(kbit_loop_t *loop);
void kbit_loop_quit(kbit_loop_t *loop);
bool kbit_loop_running(const kbit_loop_t *loop);
int  kbit_loop_step(kbit_loop_t *loop, int max_timeout_ms);
int  kbit_loop_run(kbit_loop_t *loop);

/* ============================================================================
 * 5. Subprocess Management (setsid, PR_SET_PDEATHSIG, process-group kill)
 * ============================================================================ */
typedef struct {
    pid_t pid;
    int   pipe_fd;
    bool  exited;
    int   exit_status;
} kbit_proc_t;

void    kbit_proc_init(kbit_proc_t *p);
bool    kbit_proc_spawn(kbit_proc_t *p, char *const argv[], bool merge_stderr, const char *cwd);
ssize_t kbit_proc_read(kbit_proc_t *p, char *buf, size_t cap);
bool    kbit_proc_poll_exit(kbit_proc_t *p);
void    kbit_proc_kill(kbit_proc_t *p, int grace_ms);

/* ============================================================================
 * 6. Non-Blocking XDG Desktop Portal File & Directory Picker (child-only dlopen)
 * ============================================================================ */
typedef struct {
    const char *title;
    const char *initial_dir;
    const char *parent_win;
    bool        directory;
    bool        multiple;
    bool        modal;
    bool        image_filter;
} kbit_picker_opts_t;

typedef struct {
    int    pipe_fd;
    pid_t  pid;
    char  *buf;
    size_t len;
    size_t cap;
    bool   multi;
} kbit_picker_t;

void kbit_picker_init(kbit_picker_t *pk);
bool kbit_picker_open(kbit_picker_t *pk, const kbit_picker_opts_t *opts);
bool kbit_picker_open_dir(kbit_picker_t *pk, const char *initial_dir, const char *parent_win);
bool kbit_picker_open_files(kbit_picker_t *pk, const char *initial_dir,
                            const char *parent_win, bool multi, bool modal);
bool kbit_picker_poll(kbit_picker_t *pk, char *out, size_t cap);
void kbit_picker_cancel(kbit_picker_t *pk);
bool kbit_picker_decode_uri(const char *uri, char *out, size_t cap);

/* ============================================================================
 * 7. Non-Blocking Single-Instance Unix Socket IPC (mode 0600)
 * ============================================================================ */
#define KBIT_IPC_MAX_CLIENTS 4
#define KBIT_IPC_BUF_SIZE    16384

typedef struct {
    int    fd;
    char   buf[KBIT_IPC_BUF_SIZE];
    size_t len;
} kbit_ipc_client_t;

typedef struct {
    int               listen_fd;
    char              sock_path[512];
    kbit_ipc_client_t clients[KBIT_IPC_MAX_CLIENTS];
} kbit_ipc_server_t;

typedef void (*kbit_ipc_line_cb)(const char *line, void *user);

bool kbit_ipc_socket_path(const char *app_name, bool per_pid, char *buf, size_t cap);
void kbit_ipc_server_reset(kbit_ipc_server_t *srv);
bool kbit_ipc_server_init(kbit_ipc_server_t *srv, const char *sock_path);
void kbit_ipc_server_close(kbit_ipc_server_t *srv);
void kbit_ipc_server_accept(kbit_ipc_server_t *srv);
void kbit_ipc_server_read_client(kbit_ipc_server_t *srv, int slot,
                                 kbit_ipc_line_cb cb, void *user);
bool kbit_ipc_send_line(const char *sock_path, const char *line, size_t len);

/* ============================================================================
 * 8. Streaming Flat TOML Parser/Writer & Config Helpers
 * ============================================================================ */
typedef void (*kbit_toml_kv_cb)(const char *section, const char *key,
                                const char *val, void *user);

bool kbit_toml_parse_str(const char *data, size_t len, kbit_toml_kv_cb cb, void *user);
bool kbit_toml_parse_file(const char *path, kbit_toml_kv_cb cb, void *user);
bool kbit_toml_bootstrap(const char *user_path, const char *system_path,
                         const char *fallback_content);
bool kbit_toml_escape(const char *in, char *out, size_t cap);
bool kbit_config_path(const char *app_name, const char *filename, char *out, size_t cap);
void kbit_expand_tilde(const char *in, char *out, size_t cap);
bool kbit_mkdir_p(const char *dir);
bool kbit_parse_bool(const char *s, bool *out);
bool kbit_parse_int(const char *s, int *out, int min_v, int max_v);
bool kbit_parse_double(const char *s, double *out, double min_v, double max_v);
bool kbit_parse_hex_rgb(const char *s, uint32_t *out);
bool kbit_parse_hex_byte(const char *s, uint8_t *out);

/* ============================================================================
 * 9. Headless UI Test Harness, Automatic Layout Linter & Zero-Dep PNG Writer
 * ============================================================================ */
typedef enum {
    KBIT_LINT_OOB = 1,
    KBIT_LINT_OVERLAP,
    KBIT_LINT_ZERO_SIZE,
    KBIT_LINT_DUP_ID,
    KBIT_LINT_CLIPPED_LABEL
} kbit_lint_kind_t;

typedef struct {
    kbit_lint_kind_t kind;
    char             id_a[KBIT_UI_ID_MAX];
    char             id_b[KBIT_UI_ID_MAX];
    char             detail[128];
} kbit_lint_issue_t;

typedef struct {
    uint32_t *px;
    int       w, h, scale;
    int64_t   now_ms;
    kbit_ui_t ui;
} kbit_test_t;

bool               kbit_test_init(kbit_test_t *t, int w, int h, int scale);
bool               kbit_test_resize(kbit_test_t *t, int w, int h, int scale);
void               kbit_test_free(kbit_test_t *t);
void               kbit_test_frame(kbit_test_t *t, kbit_draw_cb fn, void *user);
const kbit_node_t *kbit_test_find(const kbit_test_t *t, const char *id);
size_t             kbit_test_tree_json(const kbit_ui_t *ui, char *buf, size_t cap);
bool               kbit_test_click(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *user);
void               kbit_test_click_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user);
void               kbit_test_move(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user);
void               kbit_test_mouse_down(kbit_test_t *t, int x, int y, uint32_t btn,
                                        kbit_draw_cb fn, void *user);
void               kbit_test_mouse_up(kbit_test_t *t, int x, int y, uint32_t btn,
                                      kbit_draw_cb fn, void *user);
bool               kbit_test_rclick(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *user);
void               kbit_test_rclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user);
void               kbit_test_mclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user);
bool               kbit_test_dblclick(kbit_test_t *t, const char *id, kbit_draw_cb fn, void *user);
void               kbit_test_dblclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user);
void               kbit_test_tripleclick_xy(kbit_test_t *t, int x, int y, kbit_draw_cb fn, void *user);
bool               kbit_test_drag(kbit_test_t *t, const char *id, float to_frac_x,
                                  float to_frac_y, kbit_draw_cb fn, void *user);
void               kbit_test_drag_xy(kbit_test_t *t, int x0, int y0, int x1, int y1,
                                     int steps, kbit_draw_cb fn, void *user);
void               kbit_test_key(kbit_test_t *t, uint32_t keysym, uint32_t mods,
                                 kbit_draw_cb fn, void *user);
void               kbit_test_type(kbit_test_t *t, const char *utf8, kbit_draw_cb fn, void *user);
bool               kbit_test_scroll(kbit_test_t *t, const char *id_or_null, double delta_y,
                                    kbit_draw_cb fn, void *user);
bool               kbit_test_hscroll(kbit_test_t *t, const char *id_or_null, double dx,
                                     double dy, kbit_draw_cb fn, void *user);
void               kbit_test_advance_ms(kbit_test_t *t, int64_t delta_ms);
void               kbit_test_drop_files(kbit_ui_t *ui, int x, int y, const char *paths);
void               kbit_test_ime_preedit(kbit_ui_t *ui, const char *utf8, int c0, int c1);
void               kbit_test_ime_commit(kbit_ui_t *ui, const char *utf8);
int                kbit_test_lint(const kbit_ui_t *ui, kbit_lint_issue_t *out, int max_issues);
int                kbit_test_capabilities_json(char *buf, size_t cap);
bool               kbit_png_write(const char *path, const uint32_t *xrgb,
                                  int w, int h, int stride_px);

#endif /* KBIT_H */
