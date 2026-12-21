#!/usr/bin/env bash
# kbit-new - Scaffold a standalone pure-C11 kbit Wayland app in 1 second.
# Usage: kbit-new <app-name> [target-dir]
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "Usage: kbit-new <app-name> [target-dir]" >&2
    exit 2
fi

APP_NAME="$1"
TARGET_DIR="${2:-./$APP_NAME}"

if [[ ! "$APP_NAME" =~ ^[a-z][a-z0-9_-]{0,47}$ ]]; then
    echo "Error: app-name must match ^[a-z][a-z0-9_-]{0,47}\$ (got '$APP_NAME')" >&2
    exit 2
fi

if [[ ( -e "$TARGET_DIR" || -L "$TARGET_DIR" ) && ! -d "$TARGET_DIR" ]]; then
    echo "Error: target '$TARGET_DIR' already exists and is not a directory" >&2
    exit 1
fi

if [[ -d "$TARGET_DIR" ]]; then
    EXISTING_ENTRIES="$(ls -A "$TARGET_DIR")"
    while IFS= read -r entry; do
        if [[ -n "$entry" && "$entry" != ".git" ]]; then
            echo "Error: target directory '$TARGET_DIR' already exists and is not empty" >&2
            exit 1
        fi
    done <<< "$EXISTING_ENTRIES"
fi

mkdir -p "$TARGET_DIR/src" "$TARGET_DIR/tests" "$TARGET_DIR/assets"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
KBIT_VER="$(pkg-config --modversion kbit 2>/dev/null || true)"
if [[ -z "$KBIT_VER" && -f "$SCRIPT_DIR/../include/kbit.h" ]]; then
    KBIT_VER="$(sed -n 's/^#define KBIT_VERSION_STR[[:space:]]*"\([^"]*\)".*/\1/p' "$SCRIPT_DIR/../include/kbit.h" | head -n1)"
fi
KBIT_VER="${KBIT_VER:-0.5.0}"

cat > "$TARGET_DIR/AGENTS.md" <<EOF
# AGENTS.md — ${APP_NAME} (\`kbit\` Wayland App)

This project is a pure-C11, single-threaded (\`Threads=1\`), ultra-low-RAM native Wayland desktop application built on **kbit** (scaffolded with \`kbit ${KBIT_VER}\`).

## Discovery & Documentation
- \`kbit-info --json\` — machine-readable manifest (limits, widgets, paths, constraints)
- \`kbit-info --api\` — complete widget, layout, systems, and testing API reference
- \`kbit-info --invariants\` — formal safety and performance invariants
- \`kbit-info --doctor .\` — project hygiene and invariant audit
- \`pkg-config --variable=agent_doc kbit\` — path to installed \`AGENT.md\`

## Architecture
- \`src/app.h\`, \`src/app.c\` — **Wayland-free** application state and immediate-mode UI (\`app_draw\`). Tested headlessly with zero Wayland headers or display server.
- \`src/main.c\` — thin Wayland + \`kbit_loop_t\` shell (\`kbit_wl_create\`, callbacks, CSD handling).
- \`tests/test_${APP_NAME}.c\` — deterministic headless UI, HiDPI lint, and PNG snapshot tests.

## Build, Test & Verify
\`\`\`bash
make CFLAGS="-O3 -pipe -Werror"
make test && make test-asan
kbit-verify . ./${APP_NAME}
KBIT_INSPECT=1 ./${APP_NAME}   # live Unix socket: INFO, TREE, LINT, CLICK, SNAP, QUIT
\`\`\`

## Non-Negotiable Invariants
1. **Pure C11, \`Threads=1\`**: never add \`-pthread\`/\`-lpthread\` or link OpenGL, EGL, Mesa, GTK, Qt, Cairo, Pango, GLib, ICU, C++, or \`libsystemd\`.
2. **Dead-code stripping**: keep \`-ffunction-sections -fdata-sections\` and \`-Wl,--gc-sections\` in \`Makefile\`.
3. **Zero \`malloc\` per frame** inside \`app_draw()\`, and **0 idle CPU ticks** over 500 ms idle.
4. **Headless isolation**: never include \`<wayland-*.h>\` or \`<xkbcommon*.h>\` in \`src/\` or \`tests/\`.
5. **Clean layout**: every view must pass \`kbit_test_lint(ui, ...) == 0\` and \`!kbit_ui_overflowed(ui)\` at both 1x and 2x scale.
EOF

cat > "$TARGET_DIR/.gitignore" <<EOF
build/
${APP_NAME}
*.o
*.a
EOF

cat > "$TARGET_DIR/Makefile" <<EOF
CC         ?= gcc
PREFIX     ?= /usr/local
BINDIR     ?= \$(PREFIX)/bin
DATADIR    ?= \$(PREFIX)/share
KBIT_DIR   ?= ../kbit

HAVE_KBIT_PC := \$(shell pkg-config --exists kbit 2>/dev/null && echo yes)
ifeq (\$(HAVE_KBIT_PC),yes)
KBIT_CFLAGS    := \$(shell pkg-config --cflags kbit)
KBIT_LIBS      := \$(shell pkg-config --libs kbit)
KBIT_TEST_LIBS := \$(shell pkg-config --libs-only-L kbit) -lkbit -lm
else
KBIT_CFLAGS    := -I\$(KBIT_DIR)/include
KBIT_LIBS      := \$(KBIT_DIR)/libkbit.a \$(shell pkg-config --libs wayland-client wayland-cursor xkbcommon) -lm
KBIT_TEST_LIBS := \$(KBIT_DIR)/libkbit.a -lm
endif

CFLAGS      ?= -O3 -pipe
BASE_FLAGS  := -std=c11 -D_GNU_SOURCE -Wall -Wextra -ffunction-sections -fdata-sections -Isrc \$(KBIT_CFLAGS)
ALL_CFLAGS  := \$(BASE_FLAGS) \$(CFLAGS)
ASAN_FLAGS  := -std=c11 -D_GNU_SOURCE -Wall -Wextra -O1 -g -fsanitize=address,undefined -fno-omit-frame-pointer -Isrc \$(KBIT_CFLAGS)
LDFLAGS     ?=
APP_LDFLAGS := -Wl,--gc-sections \$(LDFLAGS)

APP  := ${APP_NAME}
SRCS := src/app.c src/main.c
OBJS := \$(SRCS:src/%.c=build/%.o)

.PHONY: all test test-asan install uninstall clean

all: \$(APP)

build/%.o: src/%.c src/app.h
	@mkdir -p build
	\$(CC) \$(ALL_CFLAGS) -c \$< -o \$@

\$(APP): \$(OBJS)
	\$(CC) \$(ALL_CFLAGS) \$(OBJS) \$(APP_LDFLAGS) \$(KBIT_LIBS) -o \$@

build/test_\$(APP): tests/test_\$(APP).c src/app.c src/app.h
	@mkdir -p build
	\$(CC) \$(ALL_CFLAGS) tests/test_\$(APP).c src/app.c \$(APP_LDFLAGS) \$(KBIT_TEST_LIBS) -o \$@

test: build/test_\$(APP)
	./build/test_\$(APP)

test-asan: tests/test_\$(APP).c src/app.c src/app.h
	@mkdir -p build
	\$(CC) \$(ASAN_FLAGS) tests/test_\$(APP).c src/app.c \$(KBIT_TEST_LIBS) -o build/test_\$(APP)_asan
	./build/test_\$(APP)_asan

install: \$(APP)
	install -Dm755 \$(APP) \$(DESTDIR)\$(BINDIR)/\$(APP)
	install -Dm644 assets/\$(APP).desktop \$(DESTDIR)\$(DATADIR)/applications/\$(APP).desktop
	install -Dm644 assets/\$(APP).svg \$(DESTDIR)\$(DATADIR)/icons/hicolor/scalable/apps/\$(APP).svg

uninstall:
	rm -f \$(DESTDIR)\$(BINDIR)/\$(APP) \\
	      \$(DESTDIR)\$(DATADIR)/applications/\$(APP).desktop \\
	      \$(DESTDIR)\$(DATADIR)/icons/hicolor/scalable/apps/\$(APP).svg

clean:
	rm -rf build \$(APP)
EOF

cat > "$TARGET_DIR/src/app.h" <<EOF
#ifndef APP_H
#define APP_H

#include "kbit.h"

#include <stdbool.h>

typedef struct {
    int  count;
    bool active;
    char note[128];
} app_state_t;

void app_state_init(app_state_t *st);
void app_draw(kbit_ui_t *ui, void *ud);

#endif /* APP_H */
EOF

cat > "$TARGET_DIR/src/app.c" <<EOF
#include "app.h"

#include <stdio.h>
#include <string.h>

void app_state_init(app_state_t *st) {
    if (!st) return;
    memset(st, 0, sizeof(*st));
    st->active = true;
}

void app_draw(kbit_ui_t *ui, void *ud) {
    app_state_t *st = ud;

    kbit_topbar_begin(ui, "topbar", 34);
    kbit_label(ui, "brand", "${APP_NAME}", ui->theme.accent);
    kbit_spacer_flex(ui, kbit_measure_badge_w(ui, st->active ? "READY" : "PAUSED"));
    kbit_badge(ui, "status_badge", st->active ? "READY" : "PAUSED",
               st->active ? ui->theme.green : ui->theme.amber,
               st->active ? ui->theme.green_bg : ui->theme.amber_bg,
               st->active ? ui->theme.green_bdr : ui->theme.amber_bdr, false);
    kbit_topbar_end(ui);

    kbit_body_begin(ui, "body", 26, 14, 10);
    char count_buf[64];
    snprintf(count_buf, sizeof(count_buf), "Counter: %d", st->count);
    kbit_kv_row(ui, "kv_count", "State", count_buf, ui->theme.text_pri, false);

    kbit_row_begin(ui, "actions", 30, 8);
    if (kbit_button(ui, "btn_inc", "+ Increment", KBIT_BTN_PRIMARY)) {
        st->count++;
    }
    if (kbit_button(ui, "btn_reset", "Reset", KBIT_BTN_NORMAL)) {
        st->count = 0;
        st->note[0] = '\0';
        kbit_toast_show(ui, "State reset", 2000, ui->now_ms);
    }
    kbit_row_end(ui);

    kbit_toggle(ui, "tog_active", "Active mode", &st->active);

    bool submitted = false;
    kbit_text_input(ui, "txt_note", st->note, sizeof(st->note),
                    "Type a note and press Enter...", 0, &submitted);
    if (submitted) {
        kbit_toast_show(ui, st->note[0] ? st->note : "Empty note", 2000, ui->now_ms);
    }
    kbit_body_end(ui);

    kbit_statusbar_begin(ui, "statusbar", 26);
    kbit_label(ui, "hint", "Tab: focus  Enter/Space: activate  Ctrl+Q: quit", ui->theme.text_sec);
    kbit_statusbar_end(ui);
}
EOF

cat > "$TARGET_DIR/src/main.c" <<EOF
#include "app.h"

#include <stdio.h>
#include <string.h>

typedef struct {
    kbit_wl_t   *wl;
    kbit_ui_t    ui;
    kbit_loop_t  loop;
    app_state_t  state;
} runtime_t;

static void on_key(void *ud, uint32_t sym, uint32_t utf32, uint32_t mods, const char *utf8) {
    (void)utf32;
    runtime_t *rt = ud;
    if ((mods & KBIT_MOD_CTRL) && (sym == 'q' || sym == 'Q')) {
        kbit_loop_quit(&rt->loop);
        return;
    }
    if (sym == KBIT_KEY_ESCAPE && !kbit_ui_focused_id(&rt->ui)[0]) {
        kbit_loop_quit(&rt->loop);
        return;
    }
    kbit_ui_key(&rt->ui, sym, mods, utf8);
    kbit_loop_mark_dirty(&rt->loop);
}

static void on_move(void *ud, int x, int y) {
    runtime_t *rt = ud;
    if (kbit_ui_mouse_move(&rt->ui, x, y)) {
        kbit_loop_mark_dirty(&rt->loop);
    }
}

static void on_button_time(void *ud, int x, int y, uint32_t btn, bool pressed, uint32_t time_ms) {
    runtime_t *rt = ud;
    kbit_ui_mouse_button_time(&rt->ui, x, y, btn, pressed, time_ms);
    kbit_loop_mark_dirty(&rt->loop);
}

static void on_leave(void *ud) {
    runtime_t *rt = ud;
    kbit_ui_mouse_leave(&rt->ui);
    kbit_loop_mark_dirty(&rt->loop);
}

static void on_scroll_xy(void *ud, double delta_x, double delta_y, double px, double py) {
    (void)px; (void)py;
    runtime_t *rt = ud;
    kbit_ui_scroll_xy(&rt->ui, delta_x, delta_y);
    kbit_loop_mark_dirty(&rt->loop);
}

static void on_resize(void *ud, int pw, int ph, int s120, int sc) {
    (void)pw; (void)ph; (void)s120; (void)sc;
    kbit_loop_mark_dirty(&((runtime_t *)ud)->loop);
}

static void on_close(void *ud) {
    kbit_loop_quit(&((runtime_t *)ud)->loop);
}

static void draw_frame(kbit_ui_t *ui, void *ud) {
    runtime_t *rt = ud;
    kbit_ui_handle_csd(ui, rt->wl, &rt->loop, "${APP_NAME}");
    app_draw(ui, &rt->state);
}

int main(void) {
    runtime_t rt;
    memset(&rt, 0, sizeof(rt));
    app_state_init(&rt.state);
    kbit_ui_init(&rt.ui);

    kbit_wl_config_t cfg = {
        .app_id = "${APP_NAME}",
        .title = "${APP_NAME}",
        .init_w = 640,
        .init_h = 360,
        .min_w = 420,
        .min_h = 260,
    };
    kbit_wl_callbacks_t cbs = {
        .on_key = on_key,
        .on_pointer_move = on_move,
        .on_pointer_button_time = on_button_time,
        .on_pointer_leave = on_leave,
        .on_scroll_xy = on_scroll_xy,
        .on_resize = on_resize,
        .on_close = on_close,
    };

    rt.wl = kbit_wl_create(&cfg, &cbs, &rt);
    if (!rt.wl) {
        fprintf(stderr, "${APP_NAME}: failed to connect to Wayland display\\n");
        return 1;
    }

    kbit_loop_init(&rt.loop, rt.wl);
    kbit_loop_set_ui(&rt.loop, &rt.ui, draw_frame, &rt);
    kbit_loop_run(&rt.loop);
    kbit_loop_free(&rt.loop);
    kbit_wl_destroy(rt.wl);
    return 0;
}
EOF

cat > "$TARGET_DIR/tests/test_${APP_NAME}.c" <<EOF
#include "app.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static void assert_clean_lint(const kbit_ui_t *ui) {
    assert(!kbit_ui_overflowed(ui));
    kbit_lint_issue_t issues[16];
    int n = kbit_test_lint(ui, issues, 16);
    for (int i = 0; i < n && i < 16; i++) {
        fprintf(stderr, "Lint issue: kind=%d a=%s b=%s (%s)\\n",
                issues[i].kind, issues[i].id_a, issues[i].id_b, issues[i].detail);
    }
    assert(n == 0);
}

int main(void) {
    kbit_test_t t;
    assert(kbit_test_init(&t, 640, 360, 1));

    app_state_t st;
    app_state_init(&st);

    /* Initial frame + layout lint at 1x */
    kbit_test_frame(&t, app_draw, &st);
    assert_clean_lint(&t.ui);

    /* Drive widgets by stable ID */
    assert(kbit_test_click(&t, "btn_inc", app_draw, &st));
    assert(st.count == 1);
    assert(kbit_test_click(&t, "tog_active", app_draw, &st));
    assert(st.active == false);
    assert(kbit_test_click(&t, "txt_note", app_draw, &st));
    kbit_test_type(&t, "hello kbit", app_draw, &st);
    assert(strcmp(st.note, "hello kbit") == 0);

    /* Responsive 2x HiDPI lint check */
    assert(kbit_test_resize(&t, 1280, 720, 2));
    kbit_test_frame(&t, app_draw, &st);
    assert_clean_lint(&t.ui);

    /* Zero-dep PNG snapshot sanity check */
    char snap[128];
    snprintf(snap, sizeof(snap), "/tmp/${APP_NAME}-test-%d.png", (int)getpid());
    assert(kbit_png_write(snap, t.px, t.w, t.h, t.w));
    assert(unlink(snap) == 0);

    kbit_test_free(&t);
    printf("[PASS] ${APP_NAME} headless UI & HiDPI lint tests passed.\\n");
    return 0;
}
EOF

cat > "$TARGET_DIR/assets/${APP_NAME}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=${APP_NAME}
Comment=Lightweight native Wayland application built with kbit
Exec=${APP_NAME}
Icon=${APP_NAME}
Terminal=false
Categories=Utility;
StartupWMClass=${APP_NAME}
EOF

cat > "$TARGET_DIR/assets/${APP_NAME}.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#141414"/>
      <stop offset="100%" stop-color="#000000"/>
    </linearGradient>
  </defs>
  <rect x="2" y="2" width="60" height="60" rx="12" fill="url(#bg)" stroke="#2E2E2E" stroke-width="2"/>
  <rect x="14" y="16" width="36" height="8" rx="2" fill="#E6E6E6"/>
  <rect x="14" y="30" width="22" height="6" rx="2" fill="#6EC87A"/>
  <rect x="14" y="42" width="30" height="6" rx="2" fill="#787878"/>
</svg>
EOF

echo "Scaffolded kbit app '${APP_NAME}' in ${TARGET_DIR}"
echo "Next steps:"
echo "  cd ${TARGET_DIR}"
echo "  make CFLAGS=\"-O3 -pipe -Werror\""
echo "  make test && make test-asan"
echo "  kbit-verify . ./${APP_NAME}"
