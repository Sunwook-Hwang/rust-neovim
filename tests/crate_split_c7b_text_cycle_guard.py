#!/usr/bin/env python3
"""Guard contract for crate-split C7b: zero upward L1-L2 -> L3 (reovim-text) references.

Enforces R1: no runtime hook tables on hot paths; all L1-L2 -> L3 calls go through
link-time `reovim_upcall_l3_*` downcalls in `upcalls_l3.rs` with compile-time
signature checks in `upcall_checks_l3.rs`.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

L1_L2_PREFIXES = (
    # L1
    "options", "event", "message", "startup", "autocmd", "script",
    "value/window", "value/fs", "value/decode", "value/buffer", "value/mbyte",
    "value/typval_retired", "value/abi_types",
    # L2
    "storage", "highlight_group", "fileio", "diff", "shada", "marktree",
    "highlight", "decoration", "fold", "signs", "extmark", "linematch",
)

L3_MODS = ("spell", "regex", "quickfix", "syntax", "search", "tag", "matches", "fuzzy")
L3_PATH_RE = re.compile(r"\bcrate::(" + "|".join(L3_MODS) + r")\b")
L3_USE_RE = re.compile(r"\buse\s+crate::\{[^}]*\b(" + "|".join(L3_MODS) + r")::")


def matches_any(rel: str, prefixes: tuple[str, ...]) -> bool:
    stem = rel.removesuffix(".rs")
    for p in prefixes:
        if stem == p or stem.startswith(p + "/"):
            return True
    return False


def main() -> int:
    offenders: list[str] = []
    for rs in below_the_facade(SRC):
        rel = rs.relative_to(SRC).as_posix()
        if not matches_any(rel, L1_L2_PREFIXES):
            continue
        text = rs.read_text()
        # Strip line comments
        lines = [line.split("//", 1)[0] for line in text.splitlines()]
        joined = "\n".join(lines)
        for idx, code in enumerate(lines, 1):
            if L3_PATH_RE.search(code):
                offenders.append(f"{rel}:{idx}: {code.strip()}")
        for m in L3_USE_RE.finditer(joined):
            offenders.append(f"{rel}: grouped use crate::{{..., {m.group(1)}::...}}")

    upcalls_rs = SRC / "upcalls_l3.rs"
    checks_rs = SRC / "upcall_checks_l3.rs"
    missing_checks: list[str] = []
    hook_violations: list[str] = []

    if not upcalls_rs.is_file() or not checks_rs.is_file():
        missing_checks.append("upcalls_l3.rs or upcall_checks_l3.rs missing")
    else:
        utext = upcalls_rs.read_text()
        ctext = checks_rs.read_text() + (SRC / "upcall_checks_l6_ui.rs").read_text()
        for bad in ("OnceLock", "AtomicPtr", "RwLock", "Mutex", "LazyLock"):
            if bad in utext:
                hook_violations.append(f"runtime hook primitive `{bad}` forbidden in upcalls_l3.rs (R1)")
        decls = sorted(set(re.findall(r"\bfn\s+(reovim_upcall_l3_\w+)\s*\(", utext)))
        if not decls:
            missing_checks.append("no reovim_upcall_l3_* declarations in upcalls_l3.rs")
        for sym in decls:
            if not (re.search(rf"\bcheck_upcall_l3!\(\s*{re.escape(sym)}\b", ctext) or (f"upcalls_l3::{sym};" in ctext and f"upcall_exports::{sym};" in ctext)):
                missing_checks.append(f"missing compile-time signature check for {sym}")

    if offenders or missing_checks or hook_violations:
        if offenders:
            print(f"Found {len(offenders)} upward L1-L2 -> L3 references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        for msg in hook_violations + missing_checks:
            print(f"  {msg}", file=sys.stderr)
        return 1

    print("crate_split_c7b_text_cycle_guard: OK (0 upward L1-L2 -> L3 refs, all upcalls checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
