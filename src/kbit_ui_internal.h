#ifndef KBIT_UI_INTERNAL_H
#define KBIT_UI_INTERNAL_H

#include "kbit.h"

#include <limits.h>

/* Shared internal helpers for modular src/kbit_ui_*.c and src/kbit_font.c units.
 * Not installed publicly; zero Wayland headers, zero malloc per frame. */

static inline int kbit_ui_sc_px(const kbit_ui_t *ui, int logical) {
    int64_t v = (int64_t)logical * (int64_t)ui->canvas.scale;
    if (v > (int64_t)(INT_MAX / 2)) return INT_MAX / 2;
    if (v < (int64_t)(INT_MIN / 2)) return INT_MIN / 2;
    return (int)v;
}

static inline uint32_t kbit_ui_fnv1a(const char *s) {
    uint32_t h = 2166136261u;
    if (s) {
        for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
            h ^= (uint32_t)*p;
            h *= 16777619u;
        }
    }
    return h;
}

static inline bool kbit_ui_is_enter_key(uint32_t sym) {
    return sym == KBIT_KEY_RETURN || sym == KBIT_KEY_KP_ENTER;
}

static inline uint32_t kbit_ui_btn_bit(uint32_t btn) {
    if (btn == KBIT_BTN_LEFT)   return 1u << 0;
    if (btn == KBIT_BTN_RIGHT)  return 1u << 1;
    if (btn == KBIT_BTN_MIDDLE) return 1u << 2;
    return 0u;
}

/* Defined in src/kbit_font.c */
int kbit_font_width_n(const char *s, size_t len, int scale);
int kbit_font_x_for_byte_n(const char *s, size_t len, int byte_pos, int scale);
int kbit_font_byte_for_x_n(const char *s, size_t len, int target_x, int scale);

/* Defined in src/kbit_ui_core.c */
typedef struct {
    int  node_idx;
    bool hovered;
    bool focused;
    bool clicked;
    bool activated;
} kbit_ui_act_t;

void           kbit_ui_copy_str(char *dst, size_t cap, const char *src);
void           kbit_ui_make_id(kbit_ui_t *ui, const char *id, char *out, size_t cap);
kbit_layout_t *kbit_ui_cur_layout(kbit_ui_t *ui);
void           kbit_ui_set_focus_id(kbit_ui_t *ui, const char *id);
bool           kbit_ui_is_focused(const kbit_ui_t *ui, const char *id);
int            kbit_ui_add_node(kbit_ui_t *ui, const char *id, const char *label,
                                kbit_widget_kind_t kind, kbit_rect_t r, bool interactive);
bool           kbit_ui_hit_visible(const kbit_ui_t *ui, kbit_rect_t r);
bool           kbit_ui_hit_visible_layer(const kbit_ui_t *ui, kbit_rect_t r, int layer);
kbit_ui_act_t  kbit_ui_interact(kbit_ui_t *ui, const char *id, const char *label,
                                kbit_widget_kind_t kind, kbit_rect_t r,
                                bool enabled, bool key_activate, bool set_cursor);
void           kbit_ui_cycle_focus(kbit_ui_t *ui, bool reverse);
void           kbit_ui_draw_shadow_box(kbit_canvas_t *c, kbit_rect_t r,
                                       uint32_t bg, uint32_t bdr);
void           kbit_dnd_draw_ghost(kbit_ui_t *ui);

/* Defined in src/kbit_ui_layout.c */
kbit_layout_t *kbit_ui_push_layout(kbit_ui_t *ui, kbit_rect_t r, int pad, int gap,
                                   int dir, int node_idx);
void           kbit_ui_pop_layout(kbit_ui_t *ui);
void           kbit_ui_alloc_labeled_ctrl(kbit_ui_t *ui, const char *label,
                                          int ctrl_w, int ctrl_h,
                                          kbit_rect_t *out_row, kbit_rect_t *out_ctrl);
void           kbit_ui_push_box(kbit_ui_t *ui, const char *id, int w, int h,
                                int pad_log, int gap_log, int dir, bool draw_bg,
                                uint32_t bg, bool draw_bdr, uint32_t bdr);
void           kbit_ui_pop_box(kbit_ui_t *ui);

/* Defined in src/kbit_ui_text.c */
int  kbit_ui_utf8_prev_byte(const char *s, int pos);
int  kbit_ui_utf8_next_byte(const char *s, int len, int pos);
int  kbit_ui_utf8_prev_word(const char *s, int pos);
int  kbit_ui_utf8_next_word(const char *s, int len, int pos);
void kbit_ui_set_ime_rect(kbit_ui_t *ui, kbit_rect_t r);
void kbit_ui_text_reset(const kbit_ui_t *ui);

/* Defined in src/kbit_ui_scroll.c */
typedef struct {
    int         sb_thick;
    kbit_rect_t view;
    kbit_rect_t vtrack;
    kbit_rect_t htrack;
    bool        show_v;
    bool        show_h;
} kbit_ui_sb_layout_t;

kbit_ui_sb_layout_t kbit_ui_sb_rects(kbit_rect_t outer, int scale,
                                     bool need_v, bool need_h);
bool                kbit_ui_scrollbar_interact(kbit_ui_t *ui, const char *sb_id,
                                               kbit_rect_t track, bool horiz,
                                               int64_t total_px, int64_t view_px,
                                               int64_t *scroll_io, int layer);
void                kbit_ui_scrollbar_draw(kbit_ui_t *ui, const char *sb_id,
                                           kbit_rect_t track, bool horiz,
                                           int64_t total_px, int64_t view_px,
                                           int64_t scroll_px, int layer);
bool                kbit_ui_apply_wheel(kbit_ui_t *ui, kbit_rect_t area, bool horiz,
                                        double step_px, int64_t max_scroll,
                                        int64_t *scroll_io, int layer);
bool                kbit_ui_list_nav(kbit_ui_t *ui, int count, int page,
                                     int *sel_io, bool *out_activated);

/* Defined in src/kbit_ui_overlay.c
 * Note: For arbitrary deferred popovers without coupling kbit_draw.c to
 * kbit_ui_t, kbit_ui_overlay.c may redirect ui->canvas.px into a static BSS
 * scratch buffer between begin/end and blit it in kbit_overlay_draw_deferred. */
void kbit_overlay_begin_frame(kbit_ui_t *ui);
void kbit_overlay_draw_deferred(kbit_ui_t *ui);
void kbit_overlay_push_layer(kbit_ui_t *ui, const char *id, kbit_rect_t r);
void kbit_overlay_pop_layer(kbit_ui_t *ui);
void kbit_overlay_reset(const kbit_ui_t *ui);

#endif /* KBIT_UI_INTERNAL_H */
