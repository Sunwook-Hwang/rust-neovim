#!/usr/bin/env python3
"""Guard contract for crate-split C5b: zero upward L1-L5 -> L6 grid/compositor/statusline/popupmenu/terminal/tui refs.

Enforces R1: no runtime hook tables on hot paths; all L1-L5 -> L6 calls for these modules
go through link-time `reovim_upcall_l6g_*` downcalls in `upcalls_l6_grid.rs` with compile-time
signature checks in `upcall_checks_l6_grid.rs`.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

TARGET_RE = re.compile(
    r"\bcrate::(?:grid|compositor|statusline|popupmenu|terminal|tui)\b"
    r"|\bhost_tables::(?:grid|compositor)\b"
)
TARGET_USE_RE = re.compile(
    r"\buse\s+crate::\{[^}]*\b(?:grid|compositor|statusline|popupmenu|terminal|tui)(?:::|[,\s}])"
)


def main() -> int:
    offenders: list[str] = []
    for rs in below_the_facade(SRC):
        rel = rs.relative_to(SRC).as_posix()
        lines = [line.split("//", 1)[0] for line in rs.read_text().splitlines()]
        for idx, code in enumerate(lines, 1):
            if TARGET_RE.search(code):
                if "terminal::vterm" in code and code.count("terminal::") == code.count("terminal::vterm"):
                    continue
                offenders.append(f"{rel}:{idx}: {code.strip()}")
        joined = "\n".join(lines)
        if TARGET_USE_RE.search(joined) and "terminal::vterm" not in joined:
            offenders.append(f"{rel}: grouped use crate::{{..., grid/compositor/statusline/popupmenu/terminal/tui...}}")

    upcalls_rs = SRC / "upcalls_l6_grid.rs"
    checks_rs = SRC / "upcall_checks_l6_grid.rs"
    missing_checks: list[str] = []
    hook_violations: list[str] = []

    if not upcalls_rs.is_file() or not checks_rs.is_file():
        missing_checks.append("upcalls_l6_grid.rs or upcall_checks_l6_grid.rs missing")
    else:
        utext = upcalls_rs.read_text()
        ctext = checks_rs.read_text() + "\n" + (SRC / "upcall_checks.rs").read_text()
        for bad in ("OnceLock", "AtomicPtr", "RwLock", "Mutex", "LazyLock"):
            if bad in utext:
                hook_violations.append(
                    f"runtime hook primitive `{bad}` forbidden in upcalls_l6_grid.rs (R1)"
                )
        decls = sorted(set(re.findall(r"\bfn\s+(reovim_upcall_l6g_\w+)\s*\(", utext)))
        if not decls:
            missing_checks.append("no reovim_upcall_l6g_* declarations in upcalls_l6_grid.rs")
        for sym in decls:
            if not re.search(rf"\b(?:check_upcall_l6g|check_upcall_l6_ui)!\(\s*{re.escape(sym)}\b", ctext):
                missing_checks.append(f"missing compile-time signature check for {sym}")

    if offenders or missing_checks or hook_violations:
        if offenders:
            print(f"Found {len(offenders)} upward L1-L5 -> L6 grid/pum/term references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        for msg in hook_violations + missing_checks:
            print(f"  {msg}", file=sys.stderr)
        return 1

    print("crate_split_c5b_grid_pum_term_guard: OK (0 upward L1-L5 -> L6 grid/pum/term refs, all upcalls checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
