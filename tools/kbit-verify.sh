#!/usr/bin/env bash
# kbit-verify.sh - One-command Verification Gate for any kbit Wayland app.
# Usage: tools/kbit-verify.sh [app_dir] [binary_name]
set -euo pipefail

APP_DIR="${1:-.}"
BIN_NAME="${2:-}"

cd "$APP_DIR"
echo "=== [1/5] Zero-warning release build ==="
make clean
make CFLAGS="-O3 -pipe -Werror"

echo "=== [2/5] Unit & property tests ==="
make test

echo "=== [3/5] AddressSanitizer + UndefinedBehaviorSanitizer ==="
make test-asan

if [[ -z "$BIN_NAME" ]]; then
    if [[ -x "./examples/demo" ]]; then
        BIN_NAME="./examples/demo"
    elif [[ -x "./$(basename "$PWD")" ]]; then
        BIN_NAME="./$(basename "$PWD")"
    fi
fi

if [[ -n "$BIN_NAME" && -x "$BIN_NAME" ]]; then
    echo "=== [4/5] Dependency audit ($BIN_NAME) ==="
    LDD_OUT="$(ldd "$BIN_NAME")"
    echo "$LDD_OUT"
    if echo "$LDD_OUT" | grep -E 'libGL|libEGL|libMesa|libcairo|libpango|libglib|libicu|libstdc\+\+|libsystemd|libpthread' >/dev/null; then
        echo "FAIL: forbidden heavyweight library linked!" >&2
        exit 1
    fi
    echo "PASS: $(echo "$LDD_OUT" | wc -l) shared libraries, zero forbidden deps."

    if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        echo "=== [5/5] Live Wayland idle CPU / RSS / Threads check ==="
        "$BIN_NAME" >/dev/null 2>/tmp/kbit_verify_err.log &
        PID=$!
        sleep 0.35
        if ! kill -0 "$PID" 2>/dev/null; then
            echo "FAIL: $BIN_NAME exited early:" >&2
            cat /tmp/kbit_verify_err.log >&2 || true
            exit 1
        fi
        THREADS="$(awk '/^Threads:/{print $2}' "/proc/$PID/status")"
        VMRSS="$(awk '/^VmRSS:/{print $2 " " $3}' "/proc/$PID/status")"
        T1="$(awk '{print $14+$15}' "/proc/$PID/stat")"
        sleep 0.5
        T2="$(awk '{print $14+$15}' "/proc/$PID/stat")"
        DELTA=$((T2 - T1))
        kill -TERM "$PID" 2>/dev/null || true
        wait "$PID" || true
        ERR_SZ=$(wc -c < /tmp/kbit_verify_err.log)
        rm -f /tmp/kbit_verify_err.log
        echo "Threads=$THREADS VmRSS=$VMRSS idle_ticks_500ms=$DELTA stderr_bytes=$ERR_SZ"
        if [[ "$THREADS" != "1" ]]; then
            echo "FAIL: expected Threads=1, got $THREADS" >&2
            exit 1
        fi
        if [[ "$DELTA" -gt 0 ]]; then
            echo "FAIL: non-zero idle CPU ticks ($DELTA)" >&2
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
