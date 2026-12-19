#ifndef KBIT_UI_INTERNAL_H
#define KBIT_UI_INTERNAL_H

#include "kbit.h"

/* Shared internal helpers for modular src/kbit_ui_*.c units.
 * Not installed publicly; zero Wayland headers, zero malloc per frame. */

static inline int kbit_ui_sc_px(const kbit_ui_t *ui, int logical) {
    return logical * ui->canvas.scale;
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

/* Defined in src/kbit_ui_core.c */
void           kbit_ui_copy_str(char *dst, size_t cap, const char *src);
void           kbit_ui_make_id(kbit_ui_t *ui, const char *id, char *out, size_t cap);
kbit_layout_t *kbit_ui_cur_layout(kbit_ui_t *ui);
void           kbit_ui_set_focus_id(kbit_ui_t *ui, const char *id);
int            kbit_ui_add_node(kbit_ui_t *ui, const char *id, const char *label,
                                kbit_widget_kind_t kind, kbit_rect_t r, bool interactive);
bool           kbit_ui_hit_visible(const kbit_ui_t *ui, kbit_rect_t r);
bool           kbit_ui_hit_visible_layer(const kbit_ui_t *ui, kbit_rect_t r, int layer);
void           kbit_ui_cycle_focus(kbit_ui_t *ui, bool reverse);
void           kbit_dnd_draw_ghost(kbit_ui_t *ui);

/* Defined in src/kbit_ui_layout.c */
void kbit_ui_push_box(kbit_ui_t *ui, const char *id, int w, int h,
                      int pad_log, int gap_log, int dir, bool draw_bg,
                      uint32_t bg, bool draw_bdr, uint32_t bdr);
void kbit_ui_pop_box(kbit_ui_t *ui);

/* Defined in src/kbit_ui_text.c */
int  kbit_ui_utf8_prev_byte(const char *s, int pos);
int  kbit_ui_utf8_next_byte(const char *s, int len, int pos);
int  kbit_ui_utf8_prev_word(const char *s, int pos);
int  kbit_ui_utf8_next_word(const char *s, int len, int pos);
void kbit_ui_set_ime_rect(kbit_ui_t *ui, kbit_rect_t r);

/* Defined in src/kbit_ui_overlay.c
 * Note: For arbitrary deferred popovers without coupling kbit_draw.c to
 * kbit_ui_t, kbit_ui_overlay.c may redirect ui->canvas.px into a static BSS
 * scratch buffer between begin/end and blit it in kbit_overlay_draw_deferred. */
void kbit_overlay_begin_frame(kbit_ui_t *ui);
void kbit_overlay_draw_deferred(kbit_ui_t *ui);
void kbit_overlay_push_layer(kbit_ui_t *ui, const char *id, kbit_rect_t r);
void kbit_overlay_pop_layer(kbit_ui_t *ui);

#endif /* KBIT_UI_INTERNAL_H */
