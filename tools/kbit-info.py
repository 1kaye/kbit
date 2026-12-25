#!/usr/bin/env python3
import argparse
import json
import os
import re
import sys
import tomllib
from pathlib import Path

FORBIDDEN_THREAD_CRATES = ("std::thread", "tokio", "rayon", "async_std")
API_MODULES = [
    ("UiFrame/Ui", "kbit-core/src/ui/mod.rs", ("Ui", "UiFrame", "DndTargetOutcome")),
    ("Ui/core", "kbit-core/src/ui/core.rs", ("Ui", "UiFrame")),
    ("UiFrame/layout", "kbit-core/src/ui/layout.rs", ("UiFrame",)),
    ("UiFrame/widgets", "kbit-core/src/ui/widgets.rs", ("UiFrame",)),
    ("UiFrame/scroll", "kbit-core/src/ui/scroll.rs", ("UiFrame",)),
    ("UiFrame/text", "kbit-core/src/ui/text.rs", ("UiFrame",)),
    ("UiFrame/overlay", "kbit-core/src/ui/overlay.rs", ("UiFrame",)),
    ("types", "kbit-core/src/types.rs", None),
    ("draw", "kbit-core/src/draw.rs", None),
    ("font", "kbit-core/src/font.rs", None),
    ("print (core)", "kbit-core/src/print.rs", None),
    ("toml", "kbit-core/src/toml.rs", None),
    ("test_harness", "kbit-core/src/test_harness.rs", None),
    ("App", "kbit/src/app.rs", None),
    ("WlWindow", "kbit/src/wl.rs", None),
    ("EventLoop", "kbit/src/loop_ev.rs", None),
    ("Subprocess", "kbit/src/proc_sys.rs", None),
    ("Picker", "kbit/src/picker.rs", None),
    ("Print", "kbit/src/print.rs", None),
    ("IpcServer", "kbit/src/ipc.rs", None),
    ("FileWatch", "kbit/src/watch.rs", None),
]


def resolve_kbit_root(override: str | None = None) -> Path:
    if override:
        p = Path(override).resolve()
        if (p / "kbit-core").is_dir():
            return p
        return p
    return Path(__file__).resolve().parents[1]


def load_toml(path: Path) -> dict:
    with path.open("rb") as f:
        return tomllib.load(f)


def parse_const_str(text: str, name: str) -> str:
    m = re.search(rf'pub\s+const\s+{re.escape(name)}\s*:\s*&str\s*=\s*"([^"]+)"', text)
    return m.group(1) if m else ""


def parse_const_int(text: str, name: str) -> int | None:
    m = re.search(rf"pub\s+const\s+{re.escape(name)}\s*:\s*(?:u32|usize|i32)\s*=\s*(\d+)", text)
    return int(m.group(1)) if m else None


def parse_str_array(text: str, name: str) -> list[str]:
    m = re.search(rf"pub\s+const\s+{re.escape(name)}\s*:[^=]+=\s*\[(.*?)\];", text, re.S)
    if not m:
        return []
    return re.findall(r'"([^"]+)"', m.group(1))


def parse_enum_variants(text: str, name: str) -> list[str]:
    m = re.search(rf"pub\s+enum\s+{re.escape(name)}\s*\{{(.*?)\n\}}", text, re.S)
    if not m:
        return []
    out: list[str] = []
    for line in m.group(1).splitlines():
        line = line.strip()
        if not line or line.startswith("#") or line.startswith("//"):
            continue
        vm = re.match(r"([A-Za-z_][A-Za-z0-9_]*)\s*(?:=\s*\d+)?\s*,", line)
        if vm:
            out.append(vm.group(1))
    return out


def parse_impl_consts(text: str, struct_name: str) -> list[str]:
    m = re.search(rf"impl\s+{re.escape(struct_name)}\s*\{{(.*?)\n\}}", text, re.S)
    if not m:
        return []
    return re.findall(r"pub\s+const\s+([A-Z0-9_]+)\s*:\s*Self", m.group(1))


def find_workspace_toml(start: Path) -> Path | None:
    cur = start.resolve()
    for p in (cur, *cur.parents):
        cand = p / "Cargo.toml"
        if cand.is_file():
            try:
                data = load_toml(cand)
            except (OSError, tomllib.TOMLDecodeError):
                continue
            if "workspace" in data:
                return cand
    return None


def get_release_profile(cargo_path: Path) -> dict:
    try:
        data = load_toml(cargo_path)
    except (OSError, tomllib.TOMLDecodeError):
        return {}
    prof = data.get("profile", {}).get("release", {})
    if prof:
        return prof
    ws = find_workspace_toml(cargo_path.parent)
    if ws and ws != cargo_path:
        try:
            return load_toml(ws).get("profile", {}).get("release", {})
        except (OSError, tomllib.TOMLDecodeError):
            return {}
    return {}


def inspect_deps(data: dict) -> tuple[int, list[str]]:
    deps = dict(data.get("dependencies", {}))
    dev_deps = data.get("dev-dependencies", {})
    build_deps = data.get("build-dependencies", {})
    all_deps: dict = {}
    all_deps.update(deps)
    all_deps.update(dev_deps)
    all_deps.update(build_deps)
    external: list[str] = []
    for name, spec in all_deps.items():
        if isinstance(spec, dict) and "path" in spec:
            continue
        if isinstance(spec, dict) and spec.get("workspace") is True:
            continue
        if name in ("kbit", "kbit-core") and isinstance(spec, dict) and "git" in spec:
            continue
        external.append(name)
    return len(deps), sorted(external)


def build_manifest(kbit_root: Path) -> dict:
    lib_rs = (kbit_root / "kbit-core" / "src" / "lib.rs").read_text(encoding="utf-8")
    types_rs = (kbit_root / "kbit-core" / "src" / "types.rs").read_text(encoding="utf-8")
    cargo_toml = kbit_root / "Cargo.toml"

    limits = {}
    for key in (
        "UI_MAX_NODES",
        "UI_MAX_STACK",
        "UI_OVERLAY_STACK_MAX",
        "UI_ID_MAX",
        "UI_LABEL_MAX",
        "TABLE_MAX_COLS",
        "IPC_MAX_CLIENTS",
        "IPC_BUF_SIZE",
        "LOOP_MAX_FDS",
        "LOOP_MAX_TIMERS",
    ):
        val = parse_const_int(types_rs, key)
        if val is not None:
            limits[key] = val

    return {
        "version": {
            "str": parse_const_str(lib_rs, "VERSION_STR"),
            "major": parse_const_int(lib_rs, "VERSION_MAJOR"),
            "minor": parse_const_int(lib_rs, "VERSION_MINOR"),
            "patch": parse_const_int(lib_rs, "VERSION_PATCH"),
        },
        "crates": {
            "root": str(kbit_root),
            "kbit_core": str(kbit_root / "kbit-core"),
            "kbit": str(kbit_root / "kbit"),
            "kbit_bench": str(kbit_root / "kbit-bench"),
        },
        "limits": limits,
        "widget_kind_names": parse_str_array(types_rs, "WIDGET_KIND_NAMES"),
        "btn_styles": parse_enum_variants(types_rs, "BtnStyle"),
        "text_styles": parse_impl_consts(types_rs, "TextStyle"),
        "ease_curves": parse_enum_variants(types_rs, "Ease"),
        "img_fmts": parse_enum_variants(types_rs, "ImgFmt"),
        "release_profile": get_release_profile(cargo_toml),
    }


def compact_sig(raw: str) -> str:
    s = re.sub(r"\s+", " ", raw.strip())
    s = re.sub(r"\s*,\s*", ", ", s)
    s = re.sub(r"\(\s+", "(", s)
    s = re.sub(r",?\s+\)", ")", s)
    s = re.sub(r",\)", ")", s)
    return s.rstrip(", ")


def find_sig_end(text: str) -> int:
    depth_paren = 0
    depth_brack = 0
    depth_angle = 0
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "-" and i + 1 < n and text[i + 1] == ">":
            i += 2
            continue
        if ch == "(":
            depth_paren += 1
        elif ch == ")" and depth_paren > 0:
            depth_paren -= 1
        elif ch == "[":
            depth_brack += 1
        elif ch == "]" and depth_brack > 0:
            depth_brack -= 1
        elif ch == "<":
            depth_angle += 1
        elif ch == ">" and depth_angle > 0:
            depth_angle -= 1
        elif depth_paren == 0 and depth_brack == 0 and depth_angle == 0 and ch in ("{", ";"):
            return i
        i += 1
    return -1


def find_const_end(text: str) -> int:
    depth_paren = 0
    depth_brack = 0
    depth_brace = 0
    in_str = False
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if in_str:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == '"':
                in_str = False
        elif ch == '"':
            in_str = True
        elif ch == "(":
            depth_paren += 1
        elif ch == ")" and depth_paren > 0:
            depth_paren -= 1
        elif ch == "[":
            depth_brack += 1
        elif ch == "]" and depth_brack > 0:
            depth_brack -= 1
        elif ch == "{":
            depth_brace += 1
        elif ch == "}" and depth_brace > 0:
            depth_brace -= 1
        elif depth_paren == 0 and depth_brack == 0 and depth_brace == 0 and ch == ";":
            return i
        i += 1
    return -1


def extract_signatures(path: Path) -> list[tuple[str, str]]:
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines()
    out: list[tuple[str, str]] = []
    cur_scope = ""
    i = 0
    n = len(lines)
    while i < n:
        raw = lines[i]
        stripped = raw.strip()
        if stripped.startswith("#[cfg(test)]"):
            break
        if stripped.startswith("//"):
            i += 1
            continue
        indent = len(raw) - len(raw.lstrip(" "))
        if indent == 0 and stripped.startswith("impl"):
            m = re.match(r"impl(?:<[^>]*>)?\s+(?:[A-Za-z0-9_:]+(?:\s+for\s+))?([A-Za-z0-9_]+)", stripped)
            if m:
                cur_scope = m.group(1)
        elif indent == 0 and stripped == "}":
            cur_scope = ""
        elif indent == 0 and re.match(r"pub\s+struct\s+[A-Za-z0-9_]+", stripped):
            name = re.match(r"pub\s+struct\s+([A-Za-z0-9_]+)", stripped).group(1)
            fields: list[str] = []
            if "{" in stripped and "}" not in stripped:
                j = i + 1
                while j < n and not lines[j].startswith("}"):
                    fl = lines[j].strip()
                    if fl.startswith("pub "):
                        fields.append(fl.rstrip(","))
                    j += 1
                i = j
            sig = f"pub struct {name}"
            if fields:
                shown = fields[:14]
                more = f", ...+{len(fields) - 14}" if len(fields) > 14 else ""
                sig += " { " + ", ".join(shown) + more + " }"
            out.append(("", sig))
        elif indent == 0 and re.match(r"pub\s+enum\s+[A-Za-z0-9_]+", stripped):
            name = re.match(r"pub\s+enum\s+([A-Za-z0-9_]+)", stripped).group(1)
            variants: list[str] = []
            if "{" in stripped and "}" not in stripped:
                j = i + 1
                while j < n and not lines[j].startswith("}"):
                    vl = lines[j].strip()
                    if not vl or vl.startswith("#") or vl.startswith("//"):
                        j += 1
                        continue
                    vm = re.match(r"([A-Za-z_][A-Za-z0-9_]*)", vl)
                    if vm:
                        vname = vm.group(1)
                        rest = vl[vm.end():].lstrip()
                        if rest.startswith("("):
                            depth = 0
                            end_idx = -1
                            for k, ch in enumerate(rest):
                                if ch == "(":
                                    depth += 1
                                elif ch == ")":
                                    depth -= 1
                                    if depth == 0:
                                        end_idx = k
                                        break
                            if end_idx != -1:
                                vname += rest[: end_idx + 1]
                        variants.append(vname)
                    if "{" in vl and "}" not in vl:
                        depth = vl.count("{") - vl.count("}")
                        while j + 1 < n and depth > 0:
                            j += 1
                            depth += lines[j].count("{") - lines[j].count("}")
                    j += 1
                i = j
            sig = f"pub enum {name}"
            if variants:
                shown = variants[:16]
                more = f", ...+{len(variants) - 16}" if len(variants) > 16 else ""
                sig += " { " + ", ".join(shown) + more + " }"
            out.append(("", sig))
        elif re.match(r"pub\s+const\s+[A-Z0-9_]+\s*:", stripped):
            buf = [stripped]
            while find_const_end(" ".join(buf)) == -1 and i + 1 < n:
                i += 1
                buf.append(lines[i].strip())
            joined = " ".join(buf)
            end = find_const_end(joined)
            head = joined[:end] if end != -1 else joined
            sig = compact_sig(head)
            if len(sig) > 120:
                eq = sig.find("=")
                if eq != -1:
                    sig = sig[:eq].rstrip() + " = ..."
            scope = cur_scope if indent > 0 else ""
            out.append((scope, sig))
        elif indent == 0 and re.match(r"pub\s+type\s+[A-Za-z0-9_]+", stripped):
            buf = [stripped]
            while find_sig_end(" ".join(buf)) == -1 and i + 1 < n:
                i += 1
                buf.append(lines[i].strip())
            out.append(("", compact_sig(" ".join(buf))))
        elif re.match(r"(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?fn\s+", stripped):
            if not stripped.startswith("pub fn ") and not stripped.startswith("pub const fn "):
                i += 1
                continue
            buf = [stripped]
            while find_sig_end(" ".join(buf)) == -1 and i + 1 < n:
                i += 1
                buf.append(lines[i].strip())
            joined = " ".join(buf)
            end = find_sig_end(joined)
            head = joined[:end] if end != -1 else joined
            sig = compact_sig(head)
            scope = cur_scope if indent > 0 else ""
            out.append((scope, sig))
        i += 1
    return out


def cmd_detect(kbit_root: Path, target: str) -> int:
    d = Path(target).resolve()
    if not d.is_dir():
        print("detected=false")
        print("error=not_a_directory")
        return 1
    cargo = d / "Cargo.toml"
    if not cargo.is_file():
        print("detected=false")
        print("error=missing_cargo_toml")
        return 1
    data = load_toml(cargo)
    pkg = data.get("package", {})
    ws = data.get("workspace", {})
    deps = data.get("dependencies", {})
    is_fw = (d / "kbit-core" / "src" / "lib.rs").is_file() and (d / "kbit" / "src" / "wl.rs").is_file()
    uses_kbit = "kbit" in deps or "kbit-core" in deps or pkg.get("name") in ("kbit", "kbit-core")
    if not is_fw and not uses_kbit and ws:
        for member in ws.get("members", []):
            mc = d / member / "Cargo.toml"
            if mc.is_file():
                md = load_toml(mc)
                if "kbit" in md.get("dependencies", {}) or "kbit-core" in md.get("dependencies", {}):
                    uses_kbit = True
                    break
    if not is_fw and not uses_kbit:
        print("detected=false")
        return 1

    role = "framework" if is_fw else ("crate" if pkg.get("name") in ("kbit", "kbit-core") else "app")
    edition = pkg.get("edition", "")
    if not edition and ws:
        mc = d / "kbit-core" / "Cargo.toml"
        if mc.is_file():
            edition = load_toml(mc).get("package", {}).get("edition", "")
    deps_count, ext_deps = inspect_deps(data)
    rel = get_release_profile(cargo)
    lib_rs = (kbit_root / "kbit-core" / "src" / "lib.rs").read_text(encoding="utf-8")
    ver = parse_const_str(lib_rs, "VERSION_STR")

    print("detected=true")
    print(f"role={role}")
    print(f"version={ver}")
    print(f"edition={edition}")
    print(f"deps_count={deps_count}")
    print(f"crates_io_deps={len(ext_deps)}")
    print(f"release_opt_level={rel.get('opt-level', '')}")
    print(f"release_lto={rel.get('lto', '')}")
    print(f"release_codegen_units={rel.get('codegen-units', '')}")
    print(f"release_panic={rel.get('panic', '')}")
    print(f"release_strip={rel.get('strip', '')}")
    return 0


def cmd_json(kbit_root: Path) -> int:
    print(json.dumps(build_manifest(kbit_root), indent=2))
    return 0


def cmd_api(kbit_root: Path, filt: str | None) -> int:
    needle = filt.lower() if filt else ""
    total = 0
    for label, rel, scope_allow in API_MODULES:
        p = kbit_root / rel
        if not p.is_file():
            continue
        lines: list[str] = []
        for scope, sig in extract_signatures(p):
            if scope_allow is not None and scope and scope not in scope_allow:
                continue
            entry = f"{scope}::{sig}" if scope else sig
            if needle and needle not in entry.lower() and needle not in label.lower():
                continue
            lines.append(entry)
        if lines:
            print(f"[{label}] ({rel})")
            for line in lines:
                print(f"  {line}")
            total += len(lines)
    if needle and total == 0:
        print(f"No API matches for '{filt}'.", file=sys.stderr)
        return 1
    return 0


def cmd_invariants(kbit_root: Path) -> int:
    inv = kbit_root / "INVARIANTS.md"
    if not inv.is_file():
        print(f"ERROR: INVARIANTS.md not found at {inv}", file=sys.stderr)
        return 1
    print(f"path={inv}")
    for line in inv.read_text(encoding="utf-8").splitlines():
        if line.startswith("#"):
            print(line)
    return 0


def strip_rust_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    lines = []
    for line in text.splitlines():
        lines.append(re.sub(r"//.*", "", line))
    return "\n".join(lines)


def cmd_doctor(target: str) -> int:
    d = Path(target).resolve()
    fails: list[str] = []
    warns: list[str] = []
    if not d.is_dir():
        print(f"FAIL: not a directory: {d}", file=sys.stderr)
        return 1

    cargo = d / "Cargo.toml"
    if not cargo.is_file():
        print(f"FAIL: missing {cargo}", file=sys.stderr)
        return 1

    data = load_toml(cargo)
    is_fw = (d / "kbit-core" / "src" / "lib.rs").is_file() and (d / "kbit" / "src" / "wl.rs").is_file()
    _, ext_deps = inspect_deps(data)
    if is_fw:
        for member in data.get("workspace", {}).get("members", []):
            mc = d / member / "Cargo.toml"
            if mc.is_file():
                _, mext = inspect_deps(load_toml(mc))
                ext_deps.extend(mext)
        ext_deps = sorted(set(ext_deps))
    if ext_deps:
        fails.append(f"non-path crates.io deps found: {', '.join(ext_deps)}")
    else:
        print("PASS: zero crates.io dependencies")

    rel = get_release_profile(cargo)
    expected = {
        "opt-level": 3,
        "lto": "fat",
        "codegen-units": 1,
        "panic": "abort",
        "strip": "symbols",
    }
    bad_prof = [f"{k}={rel.get(k)!r} (want {v!r})" for k, v in expected.items() if rel.get(k) != v]
    if bad_prof:
        fails.append("release profile mismatch: " + ", ".join(bad_prof))
    else:
        print("PASS: release profile optimal (opt-level=3, lto=fat, codegen-units=1, panic=abort, strip=symbols)")

    roots = []
    if is_fw:
        roots.append(d / "kbit-core" / "src" / "lib.rs")
    else:
        for cand in (d / "src" / "lib.rs", d / "src" / "main.rs"):
            if cand.is_file():
                roots.append(cand)
    if not roots:
        fails.append("no src/lib.rs or src/main.rs found")
    else:
        for r in roots:
            src = strip_rust_comments(r.read_text(encoding="utf-8"))
            if not re.search(r"#!\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]", src):
                fails.append(f"missing #![forbid(unsafe_code)] in {r.relative_to(d)}")
            else:
                print(f"PASS: #![forbid(unsafe_code)] in {r.relative_to(d)}")

    src_dirs = (
        [d / m / "src" for m in data.get("workspace", {}).get("members", []) if (d / m / "src").is_dir()]
        if is_fw
        else ([d / "src"] if (d / "src").is_dir() else [])
    )
    if src_dirs:
        bad_hits: list[str] = []
        for sdir in src_dirs:
            for rs in sorted(sdir.rglob("*.rs")):
                clean = strip_rust_comments(rs.read_text(encoding="utf-8"))
                for tok in FORBIDDEN_THREAD_CRATES:
                    if re.search(rf"\b{re.escape(tok)}\b", clean):
                        bad_hits.append(f"{rs.relative_to(d)}:{tok}")
        if bad_hits:
            fails.append("forbidden threading/async usage: " + ", ".join(bad_hits))
        else:
            print("PASS: no std::thread/tokio/rayon/async_std in src/")

    if (d / "AGENTS.md").is_file():
        print("PASS: AGENTS.md present")
    else:
        fails.append("missing AGENTS.md")

    for w in warns:
        print(f"WARN: {w}")
    for f in fails:
        print(f"FAIL: {f}", file=sys.stderr)
    if fails:
        return 1
    print("DOCTOR OK")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(prog="kbit-info", description="Live manifest, API extractor, and hygiene doctor for kbit")
    ap.add_argument("--kbit-dir", help="Path to kbit repository root")
    ap.add_argument("--version", "-V", action="store_true", help="Print kbit-core VERSION_STR")
    ap.add_argument("--detect", metavar="DIR", help="Detect kbit usage in DIR")
    ap.add_argument("--json", action="store_true", help="Print live JSON manifest")
    ap.add_argument("--api", nargs="?", const="", metavar="FILTER", help="Extract compact API signatures")
    ap.add_argument("--invariants", action="store_true", help="Print INVARIANTS.md path and headings")
    ap.add_argument("--doctor", metavar="DIR", help="Audit DIR for kbit hygiene")
    args = ap.parse_args()

    kbit_root = resolve_kbit_root(args.kbit_dir)
    if args.version:
        lib_rs = (kbit_root / "kbit-core" / "src" / "lib.rs").read_text(encoding="utf-8")
        print(parse_const_str(lib_rs, "VERSION_STR"))
        return 0
    if args.detect is not None:
        return cmd_detect(kbit_root, args.detect)
    if args.json:
        return cmd_json(kbit_root)
    if args.api is not None:
        return cmd_api(kbit_root, args.api or None)
    if args.invariants:
        return cmd_invariants(kbit_root)
    if args.doctor is not None:
        return cmd_doctor(args.doctor)
    ap.print_help()
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
