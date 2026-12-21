CC         ?= gcc
AR         ?= ar
PREFIX     ?= /usr/local
BINDIR     ?= $(PREFIX)/bin
LIBDIR     ?= $(PREFIX)/lib
INCLUDEDIR ?= $(PREFIX)/include
DATADIR    ?= $(PREFIX)/share
KBIT_DOCDIR ?= $(DATADIR)/kbit
PKGCONFDIR ?= $(LIBDIR)/pkgconfig

KBIT_VERSION := $(shell sed -n 's/^#define KBIT_VERSION_STR[[:space:]]*"\([^"]*\)".*/\1/p' include/kbit.h)

WL_PROTO   := $(shell pkg-config --variable=pkgdatadir wayland-protocols)
PKGS       := wayland-client wayland-cursor xkbcommon
PKG_CFLAGS := $(shell pkg-config --cflags $(PKGS))
PKG_LIBS   := $(shell pkg-config --libs $(PKGS)) -lm

CFLAGS     ?= -O3 -pipe
BASE_FLAGS := -std=c11 -D_GNU_SOURCE -Wall -Wextra -ffunction-sections -fdata-sections -Iinclude -Ibuild/proto
ALL_CFLAGS := $(BASE_FLAGS) $(PKG_CFLAGS) $(CFLAGS)
ASAN_FLAGS := -std=c11 -D_GNU_SOURCE -Wall -Wextra -O1 -g -fsanitize=address,undefined -fno-omit-frame-pointer -Iinclude -Ibuild/proto
LDFLAGS    ?=
APP_LDFLAGS := -Wl,--gc-sections $(LDFLAGS)

PROTO_DIR := build/proto
PROTOS := \
	$(PROTO_DIR)/xdg-shell-client-protocol.c \
	$(PROTO_DIR)/xdg-decoration-unstable-v1-client-protocol.c \
	$(PROTO_DIR)/viewporter-client-protocol.c \
	$(PROTO_DIR)/fractional-scale-v1-client-protocol.c \
	$(PROTO_DIR)/tablet-unstable-v2-client-protocol.c \
	$(PROTO_DIR)/cursor-shape-v1-client-protocol.c \
	$(PROTO_DIR)/xdg-foreign-unstable-v2-client-protocol.c \
	$(PROTO_DIR)/primary-selection-unstable-v1-client-protocol.c \
	$(PROTO_DIR)/text-input-unstable-v3-client-protocol.c

PROTO_HDRS := $(PROTOS:.c=.h)

CORE_SRCS := \
	src/kbit_font.c \
	src/kbit_draw.c \
	src/kbit_ui_core.c \
	src/kbit_ui_layout.c \
	src/kbit_ui_widgets.c \
	src/kbit_ui_text.c \
	src/kbit_ui_scroll.c \
	src/kbit_ui_overlay.c \
	src/kbit_proc.c \
	src/kbit_picker.c \
	src/kbit_ipc.c \
	src/kbit_toml.c \
	src/kbit_test.c

LIB_SRCS := $(CORE_SRCS) src/kbit_loop.c src/kbit_wl.c

OBJ_DIR   := build/obj
CORE_OBJS := $(CORE_SRCS:%.c=$(OBJ_DIR)/%.o)
LIB_OBJS  := $(LIB_SRCS:%.c=$(OBJ_DIR)/%.o) $(PROTOS:%.c=$(OBJ_DIR)/%.o)

.PHONY: all examples test proptest test-asan bench install uninstall clean

all: libkbit.a kbit.pc examples

$(PROTO_DIR)/xdg-shell-client-protocol.h: $(WL_PROTO)/stable/xdg-shell/xdg-shell.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/xdg-shell-client-protocol.c: $(WL_PROTO)/stable/xdg-shell/xdg-shell.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/xdg-decoration-unstable-v1-client-protocol.h: $(WL_PROTO)/unstable/xdg-decoration/xdg-decoration-unstable-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/xdg-decoration-unstable-v1-client-protocol.c: $(WL_PROTO)/unstable/xdg-decoration/xdg-decoration-unstable-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/viewporter-client-protocol.h: $(WL_PROTO)/stable/viewporter/viewporter.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/viewporter-client-protocol.c: $(WL_PROTO)/stable/viewporter/viewporter.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/fractional-scale-v1-client-protocol.h: $(WL_PROTO)/staging/fractional-scale/fractional-scale-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/fractional-scale-v1-client-protocol.c: $(WL_PROTO)/staging/fractional-scale/fractional-scale-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/tablet-unstable-v2-client-protocol.h: $(WL_PROTO)/unstable/tablet/tablet-unstable-v2.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/tablet-unstable-v2-client-protocol.c: $(WL_PROTO)/unstable/tablet/tablet-unstable-v2.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/cursor-shape-v1-client-protocol.h: $(WL_PROTO)/staging/cursor-shape/cursor-shape-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/cursor-shape-v1-client-protocol.c: $(WL_PROTO)/staging/cursor-shape/cursor-shape-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/xdg-foreign-unstable-v2-client-protocol.h: $(WL_PROTO)/unstable/xdg-foreign/xdg-foreign-unstable-v2.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/xdg-foreign-unstable-v2-client-protocol.c: $(WL_PROTO)/unstable/xdg-foreign/xdg-foreign-unstable-v2.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/primary-selection-unstable-v1-client-protocol.h: $(WL_PROTO)/unstable/primary-selection/primary-selection-unstable-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/primary-selection-unstable-v1-client-protocol.c: $(WL_PROTO)/unstable/primary-selection/primary-selection-unstable-v1.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(PROTO_DIR)/text-input-unstable-v3-client-protocol.h: $(WL_PROTO)/unstable/text-input/text-input-unstable-v3.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner client-header $< $@

$(PROTO_DIR)/text-input-unstable-v3-client-protocol.c: $(WL_PROTO)/unstable/text-input/text-input-unstable-v3.xml
	@mkdir -p $(PROTO_DIR)
	wayland-scanner private-code $< $@

$(OBJ_DIR)/%.o: %.c $(PROTO_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(ALL_CFLAGS) -c $< -o $@

libkbit.a: $(LIB_OBJS)
	rm -f $@
	$(AR) rcs $@ $(LIB_OBJS)

kbit.pc: kbit.pc.in include/kbit.h
	sed -e 's|@PREFIX@|$(PREFIX)|g' -e 's|@VERSION@|$(KBIT_VERSION)|g' $< > $@

examples: examples/counter examples/demo

examples/counter: examples/counter.c libkbit.a
	$(CC) $(ALL_CFLAGS) examples/counter.c libkbit.a $(APP_LDFLAGS) $(PKG_LIBS) -o $@

examples/demo: examples/demo.c libkbit.a
	$(CC) $(ALL_CFLAGS) examples/demo.c libkbit.a $(APP_LDFLAGS) $(PKG_LIBS) -o $@

build/test_kbit: tests/test_kbit.c $(CORE_OBJS)
	@mkdir -p build
	$(CC) $(ALL_CFLAGS) tests/test_kbit.c $(CORE_OBJS) $(APP_LDFLAGS) -lm -o $@

build/test_props: tests/test_props.c $(CORE_OBJS)
	@mkdir -p build
	$(CC) $(ALL_CFLAGS) tests/test_props.c $(CORE_OBJS) $(APP_LDFLAGS) -lm -o $@

build/bench_kbit: tests/bench_kbit.c $(CORE_OBJS)
	@mkdir -p build
	$(CC) $(ALL_CFLAGS) tests/bench_kbit.c $(CORE_OBJS) $(APP_LDFLAGS) -lm -o $@

bench: build/bench_kbit
	./build/bench_kbit

test: build/test_kbit build/test_props
	./build/test_kbit
	./build/test_props

proptest: build/test_props
	./build/test_props

test-asan:
	@mkdir -p build
	$(CC) $(ASAN_FLAGS) tests/test_kbit.c $(CORE_SRCS) -lm -o build/test_kbit_asan
	$(CC) $(ASAN_FLAGS) tests/test_props.c $(CORE_SRCS) -lm -o build/test_props_asan
	./build/test_kbit_asan
	./build/test_props_asan

install: libkbit.a kbit.pc
	install -Dm644 libkbit.a $(DESTDIR)$(LIBDIR)/libkbit.a
	install -Dm644 include/kbit.h $(DESTDIR)$(INCLUDEDIR)/kbit.h
	install -Dm644 include/kbit_wl.h $(DESTDIR)$(INCLUDEDIR)/kbit_wl.h
	install -Dm644 kbit.pc $(DESTDIR)$(PKGCONFDIR)/kbit.pc
	install -Dm755 tools/kbit-new.sh $(DESTDIR)$(BINDIR)/kbit-new
	install -Dm755 tools/kbit-verify.sh $(DESTDIR)$(BINDIR)/kbit-verify
	@[ ! -f tools/kbit-info.sh ] || install -Dm755 tools/kbit-info.sh $(DESTDIR)$(BINDIR)/kbit-info
	@[ ! -f AGENT.md ] || install -Dm644 AGENT.md $(DESTDIR)$(KBIT_DOCDIR)/AGENT.md
	@[ ! -f INVARIANTS.md ] || install -Dm644 INVARIANTS.md $(DESTDIR)$(KBIT_DOCDIR)/INVARIANTS.md
	@if [ -z "$(DESTDIR)" ] && [ -d /usr/lib/pkgconfig ] && [ "$(PKGCONFDIR)" != "/usr/lib/pkgconfig" ]; then \
		ln -sf "$(PKGCONFDIR)/kbit.pc" /usr/lib/pkgconfig/kbit.pc; \
	fi

uninstall:
	rm -f $(DESTDIR)$(LIBDIR)/libkbit.a \
	      $(DESTDIR)$(INCLUDEDIR)/kbit.h \
	      $(DESTDIR)$(INCLUDEDIR)/kbit_wl.h \
	      $(DESTDIR)$(PKGCONFDIR)/kbit.pc \
	      $(DESTDIR)$(BINDIR)/kbit-new \
	      $(DESTDIR)$(BINDIR)/kbit-verify \
	      $(DESTDIR)$(BINDIR)/kbit-info \
	      $(DESTDIR)$(KBIT_DOCDIR)/AGENT.md \
	      $(DESTDIR)$(KBIT_DOCDIR)/INVARIANTS.md
	-rmdir --ignore-fail-on-non-empty $(DESTDIR)$(KBIT_DOCDIR) 2>/dev/null || true
	@if [ -z "$(DESTDIR)" ] && [ -L /usr/lib/pkgconfig/kbit.pc ]; then \
		rm -f /usr/lib/pkgconfig/kbit.pc; \
	fi

clean:
	rm -rf build libkbit.a kbit.pc examples/counter examples/demo
