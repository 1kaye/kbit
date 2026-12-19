#include "kbit_ui_internal.h"

#include <string.h>

/* Modal dialogs, popovers, context menus, dropdowns, and tooltips. */

void kbit_modal_begin(kbit_ui_t *ui, const char *id, const char *title,
                      int w_log, int h_log) {
    if (!ui || ui->stack_depth >= KBIT_UI_MAX_STACK) return;
    ui->modal_active = true;
    ui->modal_depth++;
    if (ui->modal_input_stashed) {
        ui->mouse_pressed = ui->stash_mouse_pressed;
        ui->has_key = ui->stash_has_key;
        ui->scroll_delta = ui->stash_scroll_delta;
        ui->modal_input_stashed = false;
    }

    /* Dim backdrop by 50% (zero-malloc integer shift) */
    if (ui->canvas.px && ui->canvas.w > 0 && ui->canvas.h > 0 && ui->canvas.stride > 0) {
        for (int y = 0; y < ui->canvas.h; y++) {
            uint32_t *row = ui->canvas.px + (size_t)y * (size_t)ui->canvas.stride;
            for (int x = 0; x < ui->canvas.w; x++) {
                row[x] = 0xFF000000u | ((row[x] >> 1) & 0x007F7F7Fu);
            }
        }
    }

    int sc = ui->canvas.scale;
    int mw = kbit_ui_sc_px(ui, w_log > 0 ? w_log : 380);
    int mh = kbit_ui_sc_px(ui, h_log > 0 ? h_log : 220);
    int max_w = ui->canvas.w - kbit_ui_sc_px(ui, 24);
    int max_h = ui->canvas.h - kbit_ui_sc_px(ui, 24);
    if (max_w > 0 && mw > max_w) mw = max_w;
    if (max_h > 0 && mh > max_h) mh = max_h;
    if (mw < 1) mw = 1;
    if (mh < 1) mh = 1;
    kbit_rect_t r = { (ui->canvas.w - mw) / 2, (ui->canvas.h - mh) / 2, mw, mh };
    if (r.x < 0) r.x = 0;
    if (r.y < 0) r.y = 0;

    kbit_rect_t prev_clip = ui->canvas.clip;
    ui->canvas.clip = (kbit_rect_t){ 0, 0, ui->canvas.w, ui->canvas.h };

    kbit_draw_rect(&ui->canvas, r, ui->theme.panel_bg);
    kbit_draw_rect_outline(&ui->canvas, r, ui->theme.accent, sc);

    int nidx = kbit_ui_add_node(ui, id, title ? title : "", KBIT_W_MODAL, r, false);
    if (nidx >= 0) {
        ui->nodes[nidx].parent_idx = -1;
        ui->nodes[nidx].layer = ui->modal_depth;
    }

    int pad = kbit_ui_sc_px(ui, 12);
    int gap = kbit_ui_sc_px(ui, 10);
    int content_top = r.y + pad;
    if (title && *title) {
        int hdr_h = KBIT_FONT_H * sc + kbit_ui_sc_px(ui, 12);
        kbit_rect_t hdr = { r.x + sc, r.y + sc, r.w - sc * 2, hdr_h };
        kbit_draw_rect(&ui->canvas, hdr, ui->theme.bar_bg);
        kbit_draw_hline(&ui->canvas, r.x + sc, r.y + sc + hdr_h, r.w - sc * 2,
                        ui->theme.hairline, sc);
        int ty = hdr.y + (hdr.h - KBIT_FONT_H * sc) / 2;
        kbit_draw_text_clipped(&ui->canvas, r.x + pad, ty, r.w - pad * 2,
                               title, ui->theme.accent);
        content_top = r.y + sc + hdr_h + gap;
    }

    (void)kbit_canvas_clip(&ui->canvas, r);
    kbit_layout_t *lay = &ui->stack[ui->stack_depth++];
    memset(lay, 0, sizeof(*lay));
    lay->bounds = r;
    lay->clip = ui->canvas.clip;
    lay->prev_clip = prev_clip;
    lay->pad = pad;
    lay->gap = gap;
    lay->cur_x = r.x + pad;
    lay->cur_y = content_top;
    lay->dir = 0;
    lay->node_idx = nidx;
}

void kbit_modal_end(kbit_ui_t *ui) {
    if (!ui) return;
    kbit_ui_pop_box(ui);
    if (ui->modal_depth > 0) ui->modal_depth--;
}
