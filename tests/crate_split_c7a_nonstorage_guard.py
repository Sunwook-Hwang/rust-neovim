#!/usr/bin/env python3
"""Guard contract for crate-split C4a (C7a part 1): zero upward L1 -> L2 (non-storage) refs.

Enforces R1: no runtime hook tables on hot paths; all L1 -> L2 non-storage calls go through
link-time `reovim_upcall_l2_*` downcalls in `upcalls_l2.rs` with compile-time signature
checks in `upcall_checks_l2.rs`.

# mode: static source contract; no editor binary launched
"""
from __future__ import annotations

from pathlib import Path
import re
import sys

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "crates/core/src"

L1_PREFIXES = (
    "options", "event", "message", "startup", "autocmd", "script",
    "value/window", "value/fs", "value/decode", "value/buffer", "value/mbyte",
    "value/typval_retired", "value/abi_types",
)

NON_STORAGE_L2 = (
    "fileio", "fold", "highlight_group", "diff", "highlight",
    "decoration_provider", "signs", "decoration", "extmark", "shada",
    "decoration_retired", "decoration_lifecycle", "decoration_diagnostic",
    "marktree", "linematch",
)

L2_PATH_RE = re.compile(r"\bcrate::(" + "|".join(NON_STORAGE_L2) + r")(?:::(\w+))?\b")
L2_USE_RE = re.compile(r"\buse\s+crate::\{[^}]*\b(" + "|".join(NON_STORAGE_L2) + r")::")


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
        if not matches_any(rel, L1_PREFIXES):
            continue
        lines = [line.split("//", 1)[0] for line in rs.read_text().splitlines()]
        joined = "\n".join(lines)
        for idx, code in enumerate(lines, 1):
            for m in L2_PATH_RE.finditer(code):
                mod, item = m.group(1), m.group(2) or ""
                # Ignore decoration::Api* and highlight::HlAttrs already moved in PR #1235
                if mod == "decoration" and (item.startswith("Api") or "Api" in code):
                    if not re.search(r"decoration::(?!\{?Api)\w+", code):
                        continue
                if mod == "highlight" and item == "HlAttrs":
                    continue
                offenders.append(f"{rel}:{idx}: {code.strip()}")
                break
        for m in L2_USE_RE.finditer(joined):
            mod = m.group(1)
            if mod == "decoration":
                after = joined[m.end() : m.end() + 80]
                if re.match(r"(?:\{?Api)", after):
                    continue
            offenders.append(f"{rel}: grouped use crate::{{..., {mod}::...}}")

    upcalls_rs = SRC / "upcalls_l2.rs"
    checks_rs = SRC / "upcall_checks_l2.rs"
    missing_checks: list[str] = []
    hook_violations: list[str] = []

    if not upcalls_rs.is_file() or not checks_rs.is_file():
        missing_checks.append("upcalls_l2.rs or upcall_checks_l2.rs missing")
    else:
        utext = upcalls_rs.read_text()
        ctext = checks_rs.read_text() + (SRC / "upcall_checks_l6_ui.rs").read_text() + (SRC / "upcall_checks.rs").read_text()
        # L2 downcalls defined in reovim-display are checked by `c_l2!` (decl and def) there.
        ctext += (SRC / "upcall_checks_l4_display.rs").read_text()
        # L2 fold downcalls defined in reovim-features: `check_upcall_l2_features!` (decl and def).
        ctext += (SRC / "upcall_checks_features.rs").read_text()
        for bad in ("OnceLock", "AtomicPtr", "RwLock", "Mutex", "LazyLock"):
            if bad in utext:
                hook_violations.append(f"runtime hook primitive `{bad}` forbidden in upcalls_l2.rs (R1)")
        decls = sorted(set(re.findall(r"\bfn\s+(reovim_upcall_l2_\w+)\s*\(", utext)))
        if not decls:
            missing_checks.append("no reovim_upcall_l2_* declarations in upcalls_l2.rs")
        for sym in decls:
            if not (re.search(rf"\b(?:check_upcall_l2|check_upcall_l2_features|c_l2)!\(\s*{re.escape(sym)}\b", ctext) or (f"upcalls_l2::{sym};" in ctext and (f"upcall_exports::{sym};" in ctext or f"upcall_targets_l8::{sym.upper()};" in ctext))):
                missing_checks.append(f"missing compile-time signature check for {sym}")

    if offenders or missing_checks or hook_violations:
        if offenders:
            print(f"Found {len(offenders)} upward L1 -> L2 (non-storage) references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        for msg in hook_violations + missing_checks:
            print(f"  {msg}", file=sys.stderr)
        return 1

    print("crate_split_c7a_nonstorage_guard: OK (0 upward L1 -> L2 non-storage refs, all upcalls checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
