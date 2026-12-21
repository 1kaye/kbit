#!/usr/bin/env bash
# kbit-info - Self-discovery, JSON manifest, docs, and project diagnostics for kbit.
# Pure bash/awk/sed (zero Python/jq dependencies).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCRIPT_PARENT="$(cd "$SCRIPT_DIR/.." && pwd)"

IS_CHECKOUT=0
if [[ -f "$SCRIPT_PARENT/include/kbit.h" && -f "$SCRIPT_PARENT/src/kbit_wl.c" ]]; then
    IS_CHECKOUT=1
fi

PC_OK=0
PC_VER=""
PC_PREFIX=""
PC_INCLUDEDIR=""
PC_LIBDIR=""
PC_DOCDIR=""
PC_AGENT_DOC=""
PC_INV_DOC=""
PC_TOOLS_DIR=""
PC_CFLAGS=""
PC_LIBS=""
PC_FILE=""

if command -v pkg-config >/dev/null 2>&1 && pkg-config --exists kbit 2>/dev/null; then
    PC_OK=1
    PC_VER="$(pkg-config --modversion kbit 2>/dev/null || true)"
    PC_PREFIX="$(pkg-config --variable=prefix kbit 2>/dev/null || true)"
    PC_INCLUDEDIR="$(pkg-config --variable=includedir kbit 2>/dev/null || true)"
    PC_LIBDIR="$(pkg-config --variable=libdir kbit 2>/dev/null || true)"
    PC_DOCDIR="$(pkg-config --variable=docdir kbit 2>/dev/null || true)"
    PC_AGENT_DOC="$(pkg-config --variable=agent_doc kbit 2>/dev/null || true)"
    PC_INV_DOC="$(pkg-config --variable=invariants_doc kbit 2>/dev/null || true)"
    PC_TOOLS_DIR="$(pkg-config --variable=tools_dir kbit 2>/dev/null || true)"
    PC_CFLAGS="$(pkg-config --cflags kbit 2>/dev/null | sed 's/[[:space:]]*$//' || true)"
    PC_LIBS="$(pkg-config --libs kbit 2>/dev/null | sed 's/[[:space:]]*$//' || true)"
    PC_FILE="$(pkg-config --path kbit 2>/dev/null || true)"
fi

if [[ "$IS_CHECKOUT" -eq 1 ]]; then
    PREFIX="$SCRIPT_PARENT"
    INCLUDEDIR="$SCRIPT_PARENT/include"
    LIBDIR="$SCRIPT_PARENT"
    DOCDIR="$SCRIPT_PARENT"
    AGENT_DOC="$SCRIPT_PARENT/AGENT.md"
    INVARIANTS_DOC="$SCRIPT_PARENT/INVARIANTS.md"
    TOOLS_DIR="$SCRIPT_PARENT/tools"
    [[ -f "$SCRIPT_PARENT/kbit.pc" ]] && PC_FILE="$SCRIPT_PARENT/kbit.pc"
elif [[ "$PC_OK" -eq 1 ]]; then
    PREFIX="${PC_PREFIX:-$SCRIPT_PARENT}"
    INCLUDEDIR="${PC_INCLUDEDIR:-$PREFIX/include}"
    LIBDIR="${PC_LIBDIR:-$PREFIX/lib}"
    DOCDIR="${PC_DOCDIR:-$PREFIX/share/kbit}"
    AGENT_DOC="${PC_AGENT_DOC:-$DOCDIR/AGENT.md}"
    INVARIANTS_DOC="${PC_INV_DOC:-$DOCDIR/INVARIANTS.md}"
    TOOLS_DIR="${PC_TOOLS_DIR:-$PREFIX/bin}"
else
    PREFIX="$SCRIPT_PARENT"
    INCLUDEDIR="$PREFIX/include"
    LIBDIR="$PREFIX/lib"
    DOCDIR="$PREFIX/share/kbit"
    AGENT_DOC="$DOCDIR/AGENT.md"
    INVARIANTS_DOC="$DOCDIR/INVARIANTS.md"
    TOOLS_DIR="$SCRIPT_DIR"
fi

HEADER="$INCLUDEDIR/kbit.h"
parse_macro_int() {
    local file="$1" name="$2" def="$3" val=""
    if [[ -f "$file" ]]; then
        val="$(awk -v m="$name" '$1=="#define" && $2==m { gsub(/[^0-9]/, "", $3); print $3; exit }' "$file")"
    fi
    echo "${val:-$def}"
}

parse_version_str() {
    local file="$1" val=""
    if [[ -f "$file" ]]; then
        val="$(sed -n 's/^#define KBIT_VERSION_STR[[:space:]]*"\([^"]*\)".*/\1/p' "$file" | head -n1)"
    fi
    echo "$val"
}

VERSION="$(parse_version_str "$HEADER")"
[[ -n "$VERSION" ]] || VERSION="${PC_VER:-0.5.0}"
VER_MAJOR="$(parse_macro_int "$HEADER" KBIT_VERSION_MAJOR "${VERSION%%.*}")"
VER_MINOR="$(parse_macro_int "$HEADER" KBIT_VERSION_MINOR "$(echo "$VERSION" | cut -d. -f2)")"
VER_PATCH="$(parse_macro_int "$HEADER" KBIT_VERSION_PATCH "$(echo "$VERSION" | cut -d. -f3)")"

json_esc() {
    printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\t/\\t/g' | tr -d '\r\n'
}

usage() {
    cat <<'EOF'
Usage: kbit-info <command> [dir]
Commands:
  --version, -V     Print resolved kbit version
  --detect [dir]    Detect kbit usage, role, link mode & window mode (exit 0/1)
  --json            Print machine-readable kbit manifest (RFC 8259 JSON)
  --api             Print kbit API cheat sheet & testing guide
  --doc             Print full AGENT.md documentation
  --invariants      Print formal invariants (INVARIANTS.md or Section 1)
  --doctor [dir]    Run project health & invariant audit (exit 0/1)
  --help, -h        Show this help
EOF
}

run_detect() {
    local dir="${1:-.}"
    if [[ ! -d "$dir" ]]; then
        echo "detected=false"
        echo "error=not_a_directory"
        return 1
    fi
    dir="$(cd "$dir" && pwd)"

    local role="app"
    if [[ -f "$dir/include/kbit.h" && -f "$dir/src/kbit_wl.c" ]]; then
        role="framework"
    fi

    local mk=""
    [[ -f "$dir/Makefile" ]] && mk="$dir/Makefile"
    [[ -z "$mk" && -f "$dir/GNUmakefile" ]] && mk="$dir/GNUmakefile"

    local uses_pc=0 uses_kdir=0 uses_lib=0
    if [[ -n "$mk" ]]; then
        local mk_nc
        mk_nc="$(sed 's/#.*//' "$mk")"
        echo "$mk_nc" | grep -Eq 'pkg-config.*kbit' && uses_pc=1
        echo "$mk_nc" | grep -Eq 'KBIT_DIR' && uses_kdir=1
        echo "$mk_nc" | grep -Eq '(libkbit\.a|-lkbit)' && uses_lib=1
    fi

    local link_mode="none"
    if [[ "$uses_pc" -eq 1 && "$uses_kdir" -eq 1 ]]; then link_mode="both"
    elif [[ "$uses_pc" -eq 1 ]]; then link_mode="pkg-config"
    elif [[ "$uses_kdir" -eq 1 || "$uses_lib" -eq 1 ]]; then link_mode="kbit-dir"
    fi

    local cfiles
    cfiles="$(find "$dir" -maxdepth 3 \( -name build -o -name .git \) -prune -o \
              \( -name '*.c' -o -name '*.h' \) -type f -print 2>/dev/null || true)"

    local has_kbit_h=0 has_wl_h=0 has_sub=0 has_mode1=0 has_kbit_sym=0
    if [[ -n "$cfiles" ]]; then
        local f
        while IFS= read -r f; do
            [[ -n "$f" ]] || continue
            grep -Eq '#include[[:space:]]*["<]kbit\.h[">]' "$f" 2>/dev/null && has_kbit_h=1
            grep -Eq '#include[[:space:]]*["<]kbit_wl\.h[">]' "$f" 2>/dev/null && has_wl_h=1
            grep -Eq 'kbit_wl_sub_' "$f" 2>/dev/null && has_sub=1
            grep -Eq '(kbit_ui_|kbit_wl_begin_frame|kbit_loop_set_ui)' "$f" 2>/dev/null && has_mode1=1
            grep -Eq '\bkbit_[a-z0-9_]+' "$f" 2>/dev/null && has_kbit_sym=1
        done <<< "$cfiles"
    fi

    local headers=""
    [[ "$has_kbit_h" -eq 1 ]] && headers="kbit.h"
    if [[ "$has_wl_h" -eq 1 ]]; then
        headers="${headers:+$headers,}kbit_wl.h"
    fi

    local window_mode="unknown"
    if [[ "$has_sub" -eq 1 && "$has_mode1" -eq 1 ]]; then
        window_mode="hybrid"
    elif [[ "$has_sub" -eq 1 ]]; then
        window_mode="mode2-subsurface"
    elif [[ "$has_mode1" -eq 1 ]]; then
        if [[ -n "$cfiles" ]] && echo "$cfiles" | xargs -r grep -Eq 'kbit_wl_create' 2>/dev/null; then
            window_mode="mode1-canvas"
        else
            window_mode="headless-only"
        fi
    fi

    local has_agents_md="false" has_kbit_project="false"
    [[ -f "$dir/AGENTS.md" || ( "$role" == "framework" && -f "$dir/AGENT.md" ) ]] && has_agents_md="true"
    [[ -f "$dir/.kbit-project" ]] && has_kbit_project="true"

    local detected=0
    if [[ "$role" == "framework" || "$link_mode" != "none" || -n "$headers" || \
          "$has_kbit_project" == "true" || "$has_kbit_sym" -eq 1 ]]; then
        detected=1
    fi

    local verify_cmd="kbit-verify . ./$(basename "$dir")"
    if [[ "$role" == "framework" ]]; then
        verify_cmd="./tools/kbit-verify.sh . ./examples/demo"
    fi

    if [[ "$detected" -eq 1 ]]; then
        echo "detected=true"
        echo "role=$role"
        echo "link_mode=$link_mode"
        echo "window_mode=$window_mode"
        echo "headers=${headers:-none}"
        echo "has_agents_md=$has_agents_md"
        echo "has_kbit_project=$has_kbit_project"
        echo "kbit_version=$VERSION"
        echo "agent_doc=$AGENT_DOC"
        echo "invariants_doc=$INVARIANTS_DOC"
        echo "verify_cmd=$verify_cmd"
        return 0
    else
        echo "detected=false"
        return 1
    fi
}

run_json() {
    local max_nodes max_stack ov_max fds_max tmr_max tbl_cols ipc_cli
    max_nodes="$(parse_macro_int "$HEADER" KBIT_UI_MAX_NODES 384)"
    max_stack="$(parse_macro_int "$HEADER" KBIT_UI_MAX_STACK 24)"
    ov_max="$(parse_macro_int "$HEADER" KBIT_UI_OVERLAY_STACK_MAX 4)"
    fds_max="$(parse_macro_int "$HEADER" KBIT_LOOP_MAX_FDS 192)"
    tmr_max="$(parse_macro_int "$HEADER" KBIT_LOOP_MAX_TIMERS 32)"
    tbl_cols="$(parse_macro_int "$HEADER" KBIT_TABLE_MAX_COLS 16)"
    ipc_cli="$(parse_macro_int "$HEADER" KBIT_IPC_MAX_CLIENTS 4)"

    local widgets_json=""
    if [[ -f "$HEADER" ]]; then
        widgets_json="$(awk '
            /typedef enum \{/ { in_e = 1; buf = ""; next }
            in_e {
                if (/\} kbit_widget_kind_t;/) { print buf; in_e = 0; exit }
                if (match($0, /KBIT_W_[A-Z0-9_]+/)) {
                    w = substr($0, RSTART, RLENGTH)
                    buf = (buf == "" ? "\"" w "\"" : buf ",\"" w "\"")
                }
            }
        ' "$HEADER")"
    fi

    local cflags_out="${PC_CFLAGS:--I$INCLUDEDIR}"
    local libs_out="${PC_LIBS:--L$LIBDIR -lkbit -lm}"

    cat <<EOF
{
  "name": "kbit",
  "version": "$(json_esc "$VERSION")",
  "version_major": $VER_MAJOR,
  "version_minor": $VER_MINOR,
  "version_patch": $VER_PATCH,
  "paths": {
    "prefix": "$(json_esc "$PREFIX")",
    "includedir": "$(json_esc "$INCLUDEDIR")",
    "libdir": "$(json_esc "$LIBDIR")",
    "docdir": "$(json_esc "$DOCDIR")",
    "agent_doc": "$(json_esc "$AGENT_DOC")",
    "invariants_doc": "$(json_esc "$INVARIANTS_DOC")",
    "tools_dir": "$(json_esc "$TOOLS_DIR")",
    "pkgconfig": "$(json_esc "$PC_FILE")"
  },
  "constraints": {
    "language": "C11",
    "threads": 1,
    "malloc_per_frame": false,
    "idle_cpu_ticks_500ms": 0,
    "required_cflags": ["-ffunction-sections", "-fdata-sections"],
    "required_ldflags": ["-Wl,--gc-sections"],
    "allowed_libs": ["wayland-client", "wayland-cursor", "xkbcommon", "m", "c"],
    "forbidden_libs": ["libGL", "libEGL", "libMesa", "libcairo", "libpango", "libglib", "libicu", "libstdc++", "libsystemd", "libpthread"]
  },
  "limits": {
    "ui_max_nodes": $max_nodes,
    "ui_max_stack": $max_stack,
    "overlay_stack_max": $ov_max,
    "loop_max_fds": $fds_max,
    "loop_max_timers": $tmr_max,
    "table_max_cols": $tbl_cols,
    "ipc_max_clients": $ipc_cli
  },
  "modules": {
    "core_headless": ["kbit_font", "kbit_draw", "kbit_ui_core", "kbit_ui_layout", "kbit_ui_widgets", "kbit_ui_text", "kbit_ui_scroll", "kbit_ui_overlay", "kbit_proc", "kbit_picker", "kbit_ipc", "kbit_toml", "kbit_test"],
    "wayland": ["kbit_wl", "kbit_loop"]
  },
  "widgets": [$widgets_json],
  "commands": {
    "scaffold": "kbit-new",
    "verify": "kbit-verify",
    "detect": "kbit-info --detect",
    "doctor": "kbit-info --doctor",
    "inspect_env": "KBIT_INSPECT=1",
    "inspect_cmds": ["INFO", "TREE", "LINT", "CLICK", "MOVE", "DRAG", "DBLCLICK", "RCLICK", "SCROLL", "HSCROLL", "KEY", "TYPE", "SNAP", "QUIT"]
  },
  "pkg_config": {
    "cflags": "$(json_esc "$cflags_out")",
    "libs": "$(json_esc "$libs_out")"
  }
}
EOF
}

run_api() {
    if [[ ! -f "$AGENT_DOC" ]]; then
        echo "Error: AGENT.md not found at '$AGENT_DOC'" >&2
        return 1
    fi
    if grep -q '^## 3\.' "$AGENT_DOC"; then
        awk '/^## 3\./ { p = 1 } p { print }' "$AGENT_DOC"
    else
        cat "$AGENT_DOC"
    fi
}

run_doc() {
    if [[ ! -f "$AGENT_DOC" ]]; then
        echo "Error: AGENT.md not found at '$AGENT_DOC'" >&2
        return 1
    fi
    cat "$AGENT_DOC"
}

run_invariants() {
    if [[ -f "$INVARIANTS_DOC" ]]; then
        cat "$INVARIANTS_DOC"
    elif [[ -f "$AGENT_DOC" ]]; then
        awk '/^## 1\./ { p = 1 } /^## 2\./ { p = 0 } p { print }' "$AGENT_DOC"
    else
        echo "Error: INVARIANTS.md and AGENT.md not found" >&2
        return 1
    fi
}

run_doctor() {
    local dir="${1:-.}"
    if [[ ! -d "$dir" ]]; then
        echo "[FAIL] Target '$dir' is not a directory"
        return 1
    fi
    dir="$(cd "$dir" && pwd)"

    local fails=0
    local det_out=""
    if det_out="$(run_detect "$dir")"; then
        echo "[PASS] kbit usage detected ($(echo "$det_out" | awk -F= '/^(role|link_mode|window_mode)=/{printf "%s=%s ", $1, $2}' | sed 's/ $//'))"
    else
        echo "[FAIL] kbit usage not detected in $dir"
        fails=$((fails + 1))
    fi

    local role
    role="$(echo "$det_out" | awk -F= '/^role=/{print $2}')"

    local mk=""
    [[ -f "$dir/Makefile" ]] && mk="$dir/Makefile"
    [[ -z "$mk" && -f "$dir/GNUmakefile" ]] && mk="$dir/GNUmakefile"

    if [[ -n "$mk" ]]; then
        local mk_nc
        mk_nc="$(sed 's/#.*//' "$mk")"
        if echo "$mk_nc" | grep -q -- '-Wl,--gc-sections'; then
            echo "[PASS] Makefile enables -Wl,--gc-sections"
        else
            echo "[FAIL] Makefile missing -Wl,--gc-sections"
            fails=$((fails + 1))
        fi

        if echo "$mk_nc" | grep -q -- '-ffunction-sections' && echo "$mk_nc" | grep -q -- '-fdata-sections'; then
            echo "[PASS] Makefile enables -ffunction-sections -fdata-sections"
        else
            echo "[WARN] Makefile missing -ffunction-sections and/or -fdata-sections"
        fi

        if echo "$mk_nc" | grep -Eiq '(^|[[:space:]])(-pthread|-lpthread|-lGL\b|-lEGL\b|-lcairo\b|-lpango|-lglib|-lgtk|-lQt|-lsystemd|\bgtk[234]\b|\bqt[56]\b|\bcairo\b|\bpango\b|\bglib-2\.0\b|\bsdl[23]\b)'; then
            echo "[FAIL] Makefile references -pthread or forbidden heavyweight toolkit flags"
            fails=$((fails + 1))
        else
            echo "[PASS] Makefile free of -pthread and forbidden toolkit flags"
        fi
    else
        echo "[WARN] No Makefile or GNUmakefile found in $dir"
    fi

    # 4. Header isolation
    local hdr_bad=0
    if [[ -d "$dir/src" ]]; then
        local sf
        while IFS= read -r sf; do
            [[ -n "$sf" ]] || continue
            if [[ "$role" == "framework" && "$(basename "$sf")" == "kbit_wl.c" ]]; then
                continue
            fi
            if grep -Eq '^[[:space:]]*#[[:space:]]*include[[:space:]]*<(wayland-|xkbcommon)' "$sf" 2>/dev/null; then
                echo "[FAIL] Forbidden Wayland/XKB system header in $sf"
                hdr_bad=1
            fi
        done < <(find "$dir/src" -maxdepth 3 \( -name '*.c' -o -name '*.h' \) -type f -print 2>/dev/null)
    fi
    if [[ -d "$dir/tests" ]]; then
        local tf
        while IFS= read -r tf; do
            [[ -n "$tf" ]] || continue
            if grep -Eq '^[[:space:]]*#[[:space:]]*include[[:space:]]*<(wayland-|xkbcommon)' "$tf" 2>/dev/null; then
                echo "[FAIL] Forbidden Wayland/XKB system header in test $tf"
                hdr_bad=1
            fi
            if grep -Eq '\bkbit_wl_create\s*\(' "$tf" 2>/dev/null; then
                echo "[FAIL] Headless test calls kbit_wl_create() in $tf"
                hdr_bad=1
            fi
        done < <(find "$dir/tests" -maxdepth 3 -name '*.c' -type f -print 2>/dev/null)
    fi
    if [[ "$hdr_bad" -eq 0 ]]; then
        echo "[PASS] Header isolation clean (no Wayland/XKB headers in app src/ or tests/)"
    else
        fails=$((fails + 1))
    fi

    # 5. Version consistency
    if [[ "$PC_OK" -eq 1 ]]; then
        local inst_hdr="${PC_INCLUDEDIR:-/usr/local/include}/kbit.h"
        local inst_ver=""
        [[ -f "$inst_hdr" ]] && inst_ver="$(parse_version_str "$inst_hdr")"
        if [[ -n "$inst_ver" && "$inst_ver" != "$PC_VER" ]]; then
            echo "[FAIL] pkg-config kbit ($PC_VER) != installed header $inst_hdr ($inst_ver)"
            fails=$((fails + 1))
        elif [[ "$role" == "framework" && -f "$dir/include/kbit.h" ]]; then
            local repo_ver
            repo_ver="$(parse_version_str "$dir/include/kbit.h")"
            if [[ -n "$repo_ver" && "$repo_ver" != "$PC_VER" ]]; then
                echo "[WARN] Local repo kbit.h ($repo_ver) differs from installed pkg-config ($PC_VER); run sudo make install when ready"
            else
                echo "[PASS] Version consistent ($repo_ver)"
            fi
        else
            echo "[PASS] pkg-config kbit version consistent ($PC_VER)"
        fi
    else
        echo "[PASS] Local header version $VERSION (pkg-config kbit not installed)"
    fi

    # 6. AGENTS.md check
    if [[ -f "$dir/AGENTS.md" ]] && grep -qi 'kbit' "$dir/AGENTS.md"; then
        echo "[PASS] AGENTS.md present and declares kbit"
    elif [[ "$role" == "framework" && -f "$dir/AGENT.md" ]] && grep -qi 'kbit' "$dir/AGENT.md"; then
        echo "[PASS] AGENT.md present and declares kbit"
    else
        echo "[WARN] AGENTS.md missing or does not mention kbit"
    fi

    # 7. Built binary ldd check (if present)
    local bin=""
    if [[ -x "$dir/examples/demo" ]]; then
        bin="$dir/examples/demo"
    elif [[ -x "$dir/$(basename "$dir")" ]]; then
        bin="$dir/$(basename "$dir")"
    elif [[ -n "$mk" ]]; then
        local app_name
        app_name="$(awk -F':=' '/^APP[[:space:]]*:=/{gsub(/[[:space:]]/, "", $2); print $2; exit}' "$mk")"
        [[ -n "$app_name" && -x "$dir/$app_name" ]] && bin="$dir/$app_name"
    fi
    if [[ -n "$bin" ]]; then
        if ldd "$bin" 2>/dev/null | grep -Eq 'libGL|libEGL|libMesa|libcairo|libpango|libglib|libicu|libstdc\+\+|libsystemd|libpthread'; then
            echo "[FAIL] Forbidden dynamic library linked in $bin"
            fails=$((fails + 1))
        else
            echo "[PASS] Binary $bin has zero forbidden dynamic libraries"
        fi
    fi

    [[ "$fails" -eq 0 ]]
}

case "${1:-}" in
    --version|-V)
        echo "$VERSION"
        ;;
    --detect)
        run_detect "${2:-.}"
        ;;
    --json)
        run_json
        ;;
    --api)
        run_api
        ;;
    --doc)
        run_doc
        ;;
    --invariants)
        run_invariants
        ;;
    --doctor)
        run_doctor "${2:-.}"
        ;;
    --help|-h|"")
        usage
        ;;
    *)
        echo "Error: unknown option '$1'" >&2
        usage >&2
        exit 2
        ;;
esac
