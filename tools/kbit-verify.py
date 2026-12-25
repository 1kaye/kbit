#!/usr/bin/env python3
import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time
from pathlib import Path

FORBIDDEN_LIBS = re.compile(
    r"libGL|libEGL|libMesa|libcairo|libpango|libglib|libicu|libstdc\+\+|libsystemd|libpthread"
)


def run_step(label: str, cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
    print(f"=== {label} ===")
    proc = subprocess.run(cmd, cwd=str(cwd), text=True)
    if proc.returncode != 0:
        sys.exit(proc.returncode)
    return proc


def check_wayland_socket() -> Path | None:
    disp = os.environ.get("WAYLAND_DISPLAY")
    if not disp:
        return None
    p = Path(disp)
    if not p.is_absolute():
        rt = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"
        p = Path(rt) / disp
    if not p.exists():
        return None
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(0.5)
            s.connect(str(p))
        return p
    except OSError:
        return None


def send_inspect(sock_path: Path, cmd: str, timeout: float = 2.0) -> str:
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as cli:
        cli.settimeout(timeout)
        cli.connect(str(sock_path))
        cli.sendall((cmd + "\n").encode("utf-8"))
        chunks: list[bytes] = []
        while True:
            data = cli.recv(8192)
            if not data:
                break
            chunks.append(data)
    return b"".join(chunks).decode("utf-8", errors="replace").strip()


def read_proc_int(pid: int, key: str) -> int:
    for line in Path(f"/proc/{pid}/status").read_text(encoding="utf-8").splitlines():
        if line.startswith(f"{key}:"):
            return int(line.split()[1])
    return -1


def read_cpu_ticks(pid: int) -> int:
    raw = Path(f"/proc/{pid}/stat").read_text(encoding="utf-8")
    after = raw[raw.rfind(")") + 2 :].split()
    return int(after[11]) + int(after[12])


def live_fallback(binary: Path, idle_ms: int, check_tabs: bool) -> None:
    env = os.environ.copy()
    env["KBIT_INSPECT"] = "1"
    rt = env.get("XDG_RUNTIME_DIR") or "/tmp"
    proc = subprocess.Popen([str(binary)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    sock = Path(rt) / f"kbit-inspect-{proc.pid}.sock"
    try:
        deadline = time.monotonic() + 3.0
        while time.monotonic() < deadline and not sock.exists():
            if proc.poll() is not None:
                _, err = proc.communicate(timeout=2)
                sys.exit(f"FAIL: exited early rc={proc.returncode}: {err.decode(errors='replace')}")
            time.sleep(0.03)
        if not sock.exists():
            sys.exit("FAIL: inspect socket did not appear")

        _ = send_inspect(sock, "INFO")
        time.sleep(0.1)

        threads = read_proc_int(proc.pid, "Threads")
        vmrss_kb = read_proc_int(proc.pid, "VmRSS")
        t1 = read_cpu_ticks(proc.pid)
        time.sleep(max(0.05, idle_ms / 1000.0))
        t2 = read_cpu_ticks(proc.pid)
        idle_ticks = t2 - t1

        info = json.loads(send_inspect(sock, "INFO"))
        ovf = int(info.get("node_overflow_count", -1))
        lint = json.loads(send_inspect(sock, "LINT"))
        lint_count = int(lint.get("count", -1))
        tab_results: list[str] = []

        if check_tabs:
            tree = json.loads(send_inspect(sock, "TREE"))
            tabs = [
                n["id"]
                for n in tree.get("nodes", [])
                if isinstance(n, dict) and n.get("kind") in ("tab", "Tab") and n.get("id")
            ]
            for tid in tabs:
                send_inspect(sock, f"CLICK {tid}")
                tinfo = json.loads(send_inspect(sock, "INFO"))
                tlint = json.loads(send_inspect(sock, "LINT"))
                tovf = int(tinfo.get("node_overflow_count", -1))
                tlc = int(tlint.get("count", -1))
                tab_results.append(f"{tid}:ovf={tovf},lint={tlc}")
                if tovf != 0 or tlc != 0:
                    ovf = max(ovf, tovf)
                    lint_count = max(lint_count, tlc)

        proc.terminate()
        try:
            _, err_b = proc.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
            _, err_b = proc.communicate(timeout=2)
        stderr_txt = err_b.decode("utf-8", errors="replace").strip()
        tabs_str = " ".join(tab_results) if tab_results else "none"
        print(
            f"LIVE: Threads={threads} VmRSS={vmrss_kb}kB idle={idle_ticks} "
            f"ovf={ovf} LINT={lint_count} stderr={len(stderr_txt)}B tabs=[{tabs_str}]"
        )
        if threads != 1:
            sys.exit(f"FAIL: expected Threads=1, got {threads}")
        if idle_ticks != 0:
            sys.exit(f"FAIL: expected idle=0 ticks, got {idle_ticks}")
        if stderr_txt:
            sys.exit(f"FAIL: non-empty stderr: {stderr_txt}")
        if ovf != 0:
            sys.exit(f"FAIL: expected ovf=0, got {ovf}")
        if lint_count != 0:
            sys.exit(f"FAIL: expected LINT=0, got {lint_count}")
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=2)


def audit_binary(binary: Path, project_dir: Path) -> None:
    print("=== [5/7] ldd forbidden-lib & binary size audit ===")
    if not binary.is_file():
        sys.exit(f"FAIL: binary not found: {binary}")
    ldd_out = subprocess.check_output(["ldd", str(binary)], text=True)
    print(ldd_out.rstrip())
    for line in ldd_out.splitlines():
        if FORBIDDEN_LIBS.search(line):
            sys.exit(f"FAIL: forbidden library linked: {line.strip()}")
    raw_sz = binary.stat().st_size
    print(f"PASS: {len(ldd_out.splitlines())} shared libs, zero forbidden deps, size={raw_sz}B ({raw_sz / 1024:.1f} KiB)")
    if shutil.which("size"):
        sz_out = subprocess.check_output(["size", str(binary)], text=True)
        print(sz_out.rstrip())

    print("=== [6/7] Desktop & SVG asset validation ===")
    assets = project_dir / "assets"
    if assets.is_dir():
        if shutil.which("desktop-file-validate"):
            for df in sorted(assets.glob("*.desktop")):
                subprocess.run(["desktop-file-validate", str(df)], check=True)
                print(f"PASS: {df.name} validated")
        if shutil.which("rsvg-convert"):
            for sf in sorted(assets.glob("*.svg")):
                subprocess.run(["rsvg-convert", "-w", "64", "-h", "64", str(sf)], stdout=subprocess.DEVNULL, check=True)
                print(f"PASS: {sf.name} rendered")
    else:
        print("SKIP: no assets/ directory")


def run_live(binary: Path, idle_ms: int, check_tabs: bool, skip_live: bool) -> None:
    print("=== [7/7] Live Wayland inspection ===")
    if skip_live:
        print("SKIP: --skip-live set")
        return
    if not check_wayland_socket():
        print("SKIP: no reachable WAYLAND_DISPLAY socket")
        return
    inspect_script = Path.home() / ".gemini/config/plugins/kstack/skills/kbit/scripts/kbit_inspect.py"
    if inspect_script.is_file():
        cmd = [
            sys.executable,
            str(inspect_script),
            "run",
            str(binary),
            "--idle-ms",
            str(idle_ms),
            "--assert-gate",
            "--json",
        ]
        if check_tabs:
            cmd.append("--tabs")
        res = subprocess.run(cmd, text=True, capture_output=True)
        if res.stdout:
            print(res.stdout.rstrip())
        if res.stderr:
            print(res.stderr.rstrip(), file=sys.stderr)
        if res.returncode != 0:
            sys.exit(res.returncode)
        try:
            data = json.loads(res.stdout)
        except json.JSONDecodeError:
            sys.exit("FAIL: invalid JSON from kbit_inspect.py")
        if not data.get("ok"):
            sys.exit(f"FAIL: kbit_inspect.py reported failure: {data.get('failures') or data.get('error', data)}")
        status = data.get("status", {})
        threads = status.get("Threads", -1)
        if threads != 1:
            sys.exit(f"FAIL: expected Threads=1, got {threads}")
        idle = data.get("idle_ticks", 0)
        if idle != 0:
            sys.exit(f"FAIL: expected idle=0, got {idle}")
        if data.get("stderr"):
            sys.exit(f"FAIL: non-empty stderr: {data['stderr']}")
        info = data.get("info", {})
        if isinstance(info, dict) and info.get("node_overflow_count", 0) != 0:
            sys.exit(f"FAIL: node_overflow_count={info.get('node_overflow_count')}")
        lint = data.get("lint", {})
        if isinstance(lint, dict) and lint.get("count", 0) != 0:
            sys.exit(f"FAIL: LINT count={lint.get('count')}")
        for tid, tr in data.get("tabs", {}).items():
            if tr.get("lint_count", -1) != 0:
                sys.exit(f"FAIL: tab {tid} failed lint check: {tr}")
        print(f"PASS: live inspect clean (Threads={threads} VmRSS={status.get('VmRSS')}KiB idle={idle} ovf=0 LINT=0)")
    else:
        live_fallback(binary, idle_ms, check_tabs)


def resolve_binary(project_dir: Path, binary_path: str) -> Path:
    binary = Path(binary_path)
    if binary.is_absolute():
        return binary
    if binary.is_file():
        return binary.resolve()
    return (project_dir / binary).resolve()


def main() -> int:
    ap = argparse.ArgumentParser(prog="kbit-verify", description="Single-command verification gate for kbit apps")
    ap.add_argument("project_dir")
    ap.add_argument("binary_path")
    ap.add_argument("--tabs", action="store_true", help="Click through all tabs during live check")
    ap.add_argument("--idle-ms", type=int, default=500, help="Idle measurement duration in ms")
    ap.add_argument("--skip-live", action="store_true", help="Skip live Wayland inspection")
    args = ap.parse_args()

    project_dir = Path(args.project_dir).resolve()
    info_py = Path(__file__).resolve().parent / "kbit-info.py"

    run_step("[1/7] Static hygiene (--doctor)", [sys.executable, str(info_py), "--doctor", str(project_dir)], project_dir)
    run_step("[2/7] cargo clippy --all-targets -- -D warnings", ["cargo", "clippy", "--all-targets", "--", "-D", "warnings"], project_dir)
    run_step("[3/7] cargo test", ["cargo", "test"], project_dir)
    run_step("[4/7] cargo build --release", ["cargo", "build", "--release"], project_dir)
    binary = resolve_binary(project_dir, args.binary_path)
    audit_binary(binary, project_dir)
    run_live(binary, args.idle_ms, args.tabs, args.skip_live)
    print("ALL VERIFICATION GATES PASSED.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
