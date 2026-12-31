#!/usr/bin/env python3
"""Guard contract for crate-split C5a: zero upward L1-L5 -> L6 screen references.

Enforces R1: no runtime hook tables on hot paths; all L1-L5 -> L6 screen calls go through
link-time `reovim_upcall_l6s_*` downcalls in `upcalls_l6_screen.rs` with compile-time
signature checks in `upcall_checks_l6_screen.rs`.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

SCREEN_RE = re.compile(r"\bcrate::screen\b|\bhost_tables::screen\b")
SCREEN_USE_RE = re.compile(r"\buse\s+crate::\{[^}]*\bscreen(?:::|[,\s}])")


def main() -> int:
    offenders: list[str] = []
    for rs in below_the_facade(SRC):
        rel = rs.relative_to(SRC).as_posix()
        lines = [line.split("//", 1)[0] for line in rs.read_text().splitlines()]
        joined = "\n".join(lines)
        for idx, code in enumerate(lines, 1):
            if SCREEN_RE.search(code):
                offenders.append(f"{rel}:{idx}: {code.strip()}")
        if SCREEN_USE_RE.search(joined):
            offenders.append(f"{rel}: grouped use crate::{{..., screen...}}")

    upcalls_rs = SRC / "upcalls_l6_screen.rs"
    checks_rs = SRC / "upcall_checks_l6_screen.rs"
    missing_checks: list[str] = []
    hook_violations: list[str] = []

    if not upcalls_rs.is_file() or not checks_rs.is_file():
        missing_checks.append("upcalls_l6_screen.rs or upcall_checks_l6_screen.rs missing")
    else:
        utext = upcalls_rs.read_text()
        ctext = checks_rs.read_text()
        for bad in ("OnceLock", "AtomicPtr", "RwLock", "Mutex", "LazyLock"):
            if bad in utext:
                hook_violations.append(
                    f"runtime hook primitive `{bad}` forbidden in upcalls_l6_screen.rs (R1)"
                )
        decls = sorted(set(re.findall(r"\bfn\s+(reovim_upcall_l6s_\w+)\s*\(", utext)))
        if not decls:
            missing_checks.append("no reovim_upcall_l6s_* declarations in upcalls_l6_screen.rs")
        for sym in decls:
            if not re.search(rf"\bcheck_upcall_l6s!\(\s*{re.escape(sym)}\b", ctext):
                missing_checks.append(f"missing compile-time signature check for {sym}")

    if offenders or missing_checks or hook_violations:
        if offenders:
            print(f"Found {len(offenders)} upward L1-L5 -> L6 screen references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        for msg in hook_violations + missing_checks:
            print(f"  {msg}", file=sys.stderr)
        return 1

    print("crate_split_c5a_screen_guard: OK (0 upward L1-L5 -> L6 screen refs, all upcalls checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
