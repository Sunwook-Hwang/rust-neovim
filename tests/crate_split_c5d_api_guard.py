#!/usr/bin/env python3
"""Guard contract for crate-split C5d: zero upward L0-L5 -> L6 `api` refs.

Enforces R1: no runtime hook tables; every L0-L5 -> L6 `api` call goes through a link-time
`reovim_upcall_l6a_*` downcall in `upcalls_l6_api.rs` with a compile-time signature check in
`upcall_checks_l6_api.rs`. Data types the lower layers share with `api` live in L1.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

API_PATH_RE = re.compile(r"\bcrate::api\b")
GROUPED_USE_RE = re.compile(r"\buse\s+crate::\{")


def top_level_items(body: str) -> list[str]:
    items, depth, cur = [], 0, ""
    for ch in body:
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        if ch == "," and depth == 0:
            items.append(cur.strip())
            cur = ""
        else:
            cur += ch
    if cur.strip():
        items.append(cur.strip())
    return items


def grouped_api_uses(text: str) -> list[int]:
    lines = []
    for m in GROUPED_USE_RE.finditer(text):
        start = m.end() - 1
        depth = 0
        for end in range(start, len(text)):
            if text[end] == "{":
                depth += 1
            elif text[end] == "}":
                depth -= 1
                if depth == 0:
                    break
        for item in top_level_items(text[start + 1 : end]):
            if re.split(r"::|\s", item)[0] == "api":
                lines.append(text[: m.start()].count("\n") + 1)
                break
    return lines


def main() -> int:
    offenders: list[str] = []
    for rs in below_the_facade(SRC):
        rel = rs.relative_to(SRC).as_posix()
        lines = [line.split("//", 1)[0] for line in rs.read_text().splitlines()]
        for idx, code in enumerate(lines, 1):
            if API_PATH_RE.search(code) and "api::native_call" not in code:
                offenders.append(f"{rel}:{idx}: {code.strip()}")
        for idx in grouped_api_uses("\n".join(lines)):
            offenders.append(f"{rel}:{idx}: grouped use crate::{{..., api::...}}")

    upcalls_rs = SRC / "upcalls_l6_api.rs"
    checks_rs = SRC / "upcall_checks_l6_api.rs"
    missing_checks: list[str] = []
    hook_violations: list[str] = []

    if not upcalls_rs.is_file() or not checks_rs.is_file():
        missing_checks.append("upcalls_l6_api.rs or upcall_checks_l6_api.rs missing")
    else:
        utext = upcalls_rs.read_text()
        ctext = checks_rs.read_text() + "\n" + (SRC / "upcall_checks.rs").read_text()
        for bad in ("OnceLock", "AtomicPtr", "RwLock", "Mutex", "LazyLock"):
            if bad in utext:
                hook_violations.append(
                    f"runtime hook primitive `{bad}` forbidden in upcalls_l6_api.rs (R1)"
                )
        decls = sorted(set(re.findall(r"\bfn\s+(reovim_upcall_l6a_\w+)\s*\(", utext)))
        if not decls:
            missing_checks.append("no reovim_upcall_l6a_* declarations in upcalls_l6_api.rs")
        for sym in decls:
            if not re.search(rf"\b(?:check_upcall_l6a|check_upcall_l6_ui)!\(\s*{re.escape(sym)}\b", ctext):
                missing_checks.append(f"missing compile-time signature check for {sym}")

    if offenders or missing_checks or hook_violations:
        if offenders:
            print(f"Found {len(offenders)} upward L0-L5 -> L6 api references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        for msg in hook_violations + missing_checks:
            print(f"  {msg}", file=sys.stderr)
        return 1

    print("crate_split_c5d_api_guard: OK (0 upward L0-L5 -> L6 api refs, all upcalls checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
