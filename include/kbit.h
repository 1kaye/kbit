#ifndef KBIT_H
#define KBIT_H

#include "kbit_wl.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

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

int            kbit_font_clamp_scale(int scale);
const uint8_t *kbit_font_glyph(uint32_t cp);
uint32_t       kbit_utf8_next(const char **p);
int            kbit_font_char_count(const char *s);
int            kbit_font_text_width(const char *s, int scale);
void           kbit_font_draw_glyph(uint32_t *buf, int bw, int bh, int stride,
                                    int x, int y, uint32_t cp, uint32_t fg, int scale);
int            kbit_font_draw_text(uint32_t *buf, int bw, int bh, int stride,
                                   int x, int y, const char *s, uint32_t fg, int scale);
int            kbit_font_draw_text_clipped(uint32_t *buf, int bw, int bh, int stride,
                                           int x, int y, int max_w, const char *s,
                                           uint32_t fg, int scale);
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
void kbit_draw_progress(kbit_canvas_t *c, kbit_rect_t r, float frac,
                        uint32_t track_rgb, uint32_t fill_rgb);
void kbit_draw_scrollbar(kbit_canvas_t *c, kbit_rect_t track,
                         int total_px, int view_px, int scroll_px,
                         uint32_t trk_rgb, uint32_t thm_rgb);

/* ============================================================================
 * 3. Immediate-Mode Micro-UI (zero Wayland headers, zero malloc per frame)
 * ============================================================================ */
#define KBIT_UI_MAX_NODES 256
#define KBIT_UI_MAX_STACK 24
#define KBIT_UI_ID_MAX    64
#define KBIT_UI_LABEL_MAX 96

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
    KBIT_W_MODAL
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
    bool     mouse_in;
    bool     mouse_down;
    bool     mouse_pressed;
    bool     mouse_released;
    double   scroll_delta;
    uint32_t key_sym;
    uint32_t key_mods;
    char     key_utf8[32];
    bool     has_key;

    /* Persistent interaction state */
    char          focus_id[KBIT_UI_ID_MAX];
    char          active_id[KBIT_UI_ID_MAX];
    int           caret_pos;
    bool          text_select_all;
    kbit_cursor_t cursor;
    bool          wants_redraw;

    /* Optional clipboard hooks (auto-wired by kbit_loop_set_ui, or mock in tests) */
    kbit_clip_read_cb  clip_read_cb;
    kbit_clip_write_cb clip_write_cb;
    void              *clip_user;

    /* Modal layer state */
    int    modal_depth;
    bool   modal_active;
    bool   prev_modal_active;
    bool   modal_input_stashed;
    bool   stash_mouse_pressed;
    bool   stash_has_key;
    double stash_scroll_delta;

    /* Toast */
    char    toast_msg[160];
    int64_t toast_until_ms;

    /* Layout stack & per-frame node table */
    kbit_layout_t stack[KBIT_UI_MAX_STACK];
    int           stack_depth;
    kbit_node_t   nodes[KBIT_UI_MAX_NODES];
    int           node_count;
    int           auto_id_seq;
} kbit_ui_t;

void               kbit_ui_init(kbit_ui_t *ui);
void               kbit_ui_set_theme(kbit_ui_t *ui, const kbit_theme_t *theme);
void               kbit_ui_set_clipboard(kbit_ui_t *ui, kbit_clip_read_cb read_cb,
                                         kbit_clip_write_cb write_cb, void *user);
void               kbit_ui_begin(kbit_ui_t *ui, kbit_canvas_t canvas, int64_t now_ms);
void               kbit_ui_end(kbit_ui_t *ui);
void               kbit_ui_mouse_move(kbit_ui_t *ui, int x, int y);
void               kbit_ui_mouse_button(kbit_ui_t *ui, int x, int y, uint32_t btn, bool pressed);
void               kbit_ui_mouse_leave(kbit_ui_t *ui);
void               kbit_ui_scroll(kbit_ui_t *ui, double delta_y);
void               kbit_ui_key(kbit_ui_t *ui, uint32_t keysym, uint32_t mods, const char *utf8);
void               kbit_ui_set_focus(kbit_ui_t *ui, const char *id);
const char        *kbit_ui_focused_id(const kbit_ui_t *ui);
void               kbit_ui_clear_focus(kbit_ui_t *ui);
kbit_cursor_t      kbit_ui_cursor(const kbit_ui_t *ui);
bool               kbit_ui_wants_redraw(const kbit_ui_t *ui);
int64_t            kbit_ui_next_timer_ms(const kbit_ui_t *ui);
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
void        kbit_split_next(kbit_ui_t *ui);
void        kbit_split_end(kbit_ui_t *ui);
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
bool              kbit_badge(kbit_ui_t *ui, const char *id, const char *text,
                             uint32_t fg, uint32_t bg, uint32_t bdr, bool clickable);
bool              kbit_button(kbit_ui_t *ui, const char *id, const char *label,
                              kbit_btn_style_t style);
bool              kbit_toggle(kbit_ui_t *ui, const char *id, const char *label, bool *val);
bool              kbit_checkbox(kbit_ui_t *ui, const char *id, const char *label, bool *val);
bool              kbit_radio(kbit_ui_t *ui, const char *id, const char *label,
                             int *val, int option_val);
bool              kbit_tabs(kbit_ui_t *ui, const char *id, const char *const *labels,
                            int count, int *active_idx);
bool              kbit_pills(kbit_ui_t *ui, const char *id, const char *const *labels,
                             int count, int *active_idx);
bool              kbit_select(kbit_ui_t *ui, const char *id, const char *label,
                              const char *const *options, int count, int *idx);
bool              kbit_kv_row(kbit_ui_t *ui, const char *id, const char *key,
                              const char *val, uint32_t val_color, bool clickable);
void              kbit_modal_begin(kbit_ui_t *ui, const char *id, const char *title,
                                   int w_log, int h_log);
void              kbit_modal_end(kbit_ui_t *ui);
bool              kbit_slider_f(kbit_ui_t *ui, const char *id, const char *label,
                                float *val, float min_v, float max_v, int width_log);
bool              kbit_slider_i(kbit_ui_t *ui, const char *id, const char *label,
                                int *val, int min_v, int max_v, int width_log);
void              kbit_progress(kbit_ui_t *ui, const char *id, float frac, int height_log,
                                uint32_t fill_rgb, const char *label);
bool              kbit_text_input(kbit_ui_t *ui, const char *id, char *buf, size_t cap,
                                  const char *placeholder, int width_log, bool *out_submitted);
void              kbit_scroll_list_begin(kbit_ui_t *ui, const char *id,
                                         kbit_scroll_state_t *st, int item_count,
                                         int item_h_log, int h_px);
bool              kbit_scroll_list_item(kbit_ui_t *ui, kbit_scroll_state_t *st, int idx,
                                        const char *id, const char *label,
                                        kbit_rect_t *out_rect, bool *out_clicked,
                                        bool *out_hovered);
void              kbit_scroll_list_end(kbit_ui_t *ui, kbit_scroll_state_t *st);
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
bool               kbit_test_drag(kbit_test_t *t, const char *id, float to_frac_x,
                                  float to_frac_y, kbit_draw_cb fn, void *user);
void               kbit_test_drag_xy(kbit_test_t *t, int x0, int y0, int x1, int y1,
                                     int steps, kbit_draw_cb fn, void *user);
void               kbit_test_key(kbit_test_t *t, uint32_t keysym, uint32_t mods,
                                 kbit_draw_cb fn, void *user);
void               kbit_test_type(kbit_test_t *t, const char *utf8, kbit_draw_cb fn, void *user);
bool               kbit_test_scroll(kbit_test_t *t, const char *id_or_null, double delta_y,
                                    kbit_draw_cb fn, void *user);
int                kbit_test_lint(const kbit_ui_t *ui, kbit_lint_issue_t *out, int max_issues);
bool               kbit_png_write(const char *path, const uint32_t *xrgb,
                                  int w, int h, int stride_px);

#endif /* KBIT_H */
