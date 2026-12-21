#!/usr/bin/env bash
# kbit-verify.sh - One-command Verification Gate for any kbit Wayland app.
# Usage: kbit-verify [app_dir] [binary_name]
set -euo pipefail

APP_DIR="${1:-.}"
BIN_NAME="${2:-}"

ERR_LOG=""
cleanup() {
    if [[ -n "$ERR_LOG" && -f "$ERR_LOG" ]]; then
        rm -f "$ERR_LOG"
    fi
}
trap cleanup EXIT

inspect_query() {
    local sock="$1" cmd="$2"
    if command -v socat >/dev/null 2>&1; then
        printf '%s\n' "$cmd" | socat -T 1 - "UNIX-CONNECT:$sock" 2>/dev/null || true
    elif command -v nc >/dev/null 2>&1; then
        printf '%s\n' "$cmd" | nc -w 1 -U "$sock" 2>/dev/null || true
    fi
}

cd "$APP_DIR"
echo "=== [1/5] Zero-warning release build ==="
make clean
make CFLAGS="-O3 -pipe -Werror"

echo "=== [2/5] Unit & property tests ==="
TEST_OUT="$(make test)"
echo "$TEST_OUT"
if echo "$TEST_OUT" | grep -E '^[[:space:]]*\[XFAIL\]' >/dev/null; then
    echo "FAIL: [XFAIL] found in make test output!" >&2
    exit 1
fi

echo "=== [3/5] AddressSanitizer + UndefinedBehaviorSanitizer ==="
ASAN_OUT="$(make test-asan)"
echo "$ASAN_OUT"
if echo "$ASAN_OUT" | grep -E '^[[:space:]]*\[XFAIL\]' >/dev/null; then
    echo "FAIL: [XFAIL] found in make test-asan output!" >&2
    exit 1
fi

echo "=== [4/5] Static hygiene, dependency & asset audit ==="
if [[ -f Makefile ]]; then
    if sed 's/#.*//' Makefile | grep -Eq '(^|[[:space:]])(-pthread|-lpthread)([[:space:]]|$)'; then
        echo "FAIL: Makefile passes -pthread/-lpthread (kbit must stay Threads=1)!" >&2
        exit 1
    fi
fi
if [[ -d tests ]]; then
    for tf in tests/*.c; do
        [[ -f "$tf" ]] || continue
        if grep -Eq '^[[:space:]]*#[[:space:]]*include[[:space:]]*<(wayland-|xkbcommon)' "$tf"; then
            echo "FAIL: Wayland/XKB header included in headless test $tf!" >&2
            exit 1
        fi
    done
fi
echo "PASS: static hygiene clean (zero -pthread, zero Wayland headers in tests)."

if [[ -z "$BIN_NAME" ]]; then
    if [[ -x "./examples/demo" ]]; then
        BIN_NAME="./examples/demo"
    elif [[ -x "./$(basename "$PWD")" ]]; then
        BIN_NAME="./$(basename "$PWD")"
    fi
fi

if [[ -n "$BIN_NAME" && -x "$BIN_NAME" ]]; then
    LDD_OUT="$(ldd "$BIN_NAME")"
    echo "$LDD_OUT"
    if echo "$LDD_OUT" | grep -E 'libGL|libEGL|libMesa|libcairo|libpango|libglib|libicu|libstdc\+\+|libsystemd|libpthread' >/dev/null; then
        echo "FAIL: forbidden heavyweight library linked!" >&2
        exit 1
    fi
    echo "PASS: $(echo "$LDD_OUT" | wc -l) shared libraries, zero forbidden deps."

    if command -v desktop-file-validate >/dev/null 2>&1; then
        for df in assets/*.desktop; do
            [[ -f "$df" ]] || continue
            desktop-file-validate "$df"
            echo "PASS: $df validated."
        done
    fi
    if command -v rsvg-convert >/dev/null 2>&1; then
        for sf in assets/*.svg; do
            [[ -f "$sf" ]] || continue
            rsvg-convert -w 64 -h 64 "$sf" >/dev/null
            echo "PASS: $sf rendered cleanly."
        done
    fi

    if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        echo "=== [5/5] Live Wayland idle CPU / RSS / Threads check ==="
        ERR_LOG="$(mktemp /tmp/kbit_verify_err.XXXXXX)"
        KBIT_INSPECT=1 "$BIN_NAME" >/dev/null 2>"$ERR_LOG" &
        PID=$!
        sleep 0.35
        if ! kill -0 "$PID" 2>/dev/null; then
            echo "FAIL: $BIN_NAME exited early:" >&2
            cat "$ERR_LOG" >&2 || true
            exit 1
        fi
        THREADS="$(awk '/^Threads:/{print $2}' "/proc/$PID/status")"
        VMRSS="$(awk '/^VmRSS:/{print $2 " " $3}' "/proc/$PID/status")"
        T1="$(awk '{print $14+$15}' "/proc/$PID/stat")"
        sleep 0.5
        T2="$(awk '{print $14+$15}' "/proc/$PID/stat")"
        DELTA=$((T2 - T1))

        # Optional post-idle KBIT_INSPECT=1 INFO & LINT check (does not touch idle window)
        INSPECT_SOCK="${XDG_RUNTIME_DIR:-/tmp}/kbit-inspect-$PID.sock"
        INSPECT_FAIL=0
        if [[ -S "$INSPECT_SOCK" ]] && (command -v socat >/dev/null 2>&1 || command -v nc >/dev/null 2>&1); then
            INFO_OUT="$(inspect_query "$INSPECT_SOCK" INFO)"
            if [[ -n "$INFO_OUT" ]]; then
                echo "Inspect INFO: $INFO_OUT"
                if ! echo "$INFO_OUT" | grep -q '"node_overflow_count":0'; then
                    echo "FAIL: live INFO reported non-zero node_overflow_count!" >&2
                    INSPECT_FAIL=1
                fi
                if ! echo "$INFO_OUT" | grep -q '"node_count":0'; then
                    LINT_OUT="$(inspect_query "$INSPECT_SOCK" LINT)"
                    echo "Inspect LINT: $LINT_OUT"
                    if [[ -n "$LINT_OUT" ]] && ! echo "$LINT_OUT" | grep -q '"count":0'; then
                        echo "FAIL: live LINT reported layout issues!" >&2
                        INSPECT_FAIL=1
                    fi
                fi
            fi
        fi

        kill -TERM "$PID" 2>/dev/null || true
        wait "$PID" || true
        ERR_SZ="$(wc -c < "$ERR_LOG")"
        if [[ "$ERR_SZ" -gt 0 ]]; then
            echo "FAIL: unexpected stderr output ($ERR_SZ bytes):" >&2
            cat "$ERR_LOG" >&2 || true
            exit 1
        fi
        echo "Threads=$THREADS VmRSS=$VMRSS idle_ticks_500ms=$DELTA stderr_bytes=$ERR_SZ"
        if [[ "$THREADS" != "1" ]]; then
            echo "FAIL: expected Threads=1, got $THREADS" >&2
            exit 1
        fi
        if [[ "$DELTA" -gt 0 ]]; then
            echo "FAIL: non-zero idle CPU ticks ($DELTA)" >&2
            exit 1
        fi
        if [[ "$INSPECT_FAIL" -ne 0 ]]; then
            exit 1
        fi
        echo "PASS: live Wayland check passed."
    else
        echo "=== [5/5] Skipped live Wayland check (WAYLAND_DISPLAY unset) ==="
    fi
else
    echo "=== [4-5/5] No binary found to audit ==="
fi

echo "ALL CHECKS PASSED."
