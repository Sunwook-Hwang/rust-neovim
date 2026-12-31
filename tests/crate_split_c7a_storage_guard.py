#!/usr/bin/env python3
"""Guard contract for crate-split C4b (C7a part 2): zero upward L1 -> L2 storage references.

Enforces R1: no runtime hook tables on hot paths; all L1 -> L2 storage calls go through
link-time `reovim_upcall_l2s_*` downcalls in `upcalls_l2_storage.rs` with compile-time
signature checks in `upcall_checks_l2_storage.rs`.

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

STORAGE_RE = re.compile(
    r"\bcrate::storage\b|\bhost_tables::(?:memline|storage_buffer|storage_change|storage_view)\b"
)
STORAGE_USE_RE = re.compile(r"\buse\s+crate::\{[^}]*\bstorage::")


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
            if STORAGE_RE.search(code):
                offenders.append(f"{rel}:{idx}: {code.strip()}")
        if STORAGE_USE_RE.search(joined):
            offenders.append(f"{rel}: grouped use crate::{{..., storage::...}}")

    upcalls_rs = SRC / "upcalls_l2_storage.rs"
    checks_rs = SRC / "upcall_checks_l2_storage.rs"
    missing_checks: list[str] = []
    hook_violations: list[str] = []

    if not upcalls_rs.is_file() or not checks_rs.is_file():
        missing_checks.append("upcalls_l2_storage.rs or upcall_checks_l2_storage.rs missing")
    else:
        utext = upcalls_rs.read_text()
        ctext = checks_rs.read_text()
        for bad in ("OnceLock", "AtomicPtr", "RwLock", "Mutex", "LazyLock"):
            if bad in utext:
                hook_violations.append(
                    f"runtime hook primitive `{bad}` forbidden in upcalls_l2_storage.rs (R1)"
                )
        decls = sorted(set(re.findall(r"\bfn\s+(reovim_upcall_l2s_\w+)\s*\(", utext)))
        if not decls:
            missing_checks.append("no reovim_upcall_l2s_* declarations in upcalls_l2_storage.rs")
        for sym in decls:
            if not re.search(rf"\bcheck_upcall_l2s!\(\s*{re.escape(sym)}\b", ctext):
                missing_checks.append(f"missing compile-time signature check for {sym}")

    if offenders or missing_checks or hook_violations:
        if offenders:
            print(f"Found {len(offenders)} upward L1 -> L2 storage references:", file=sys.stderr)
            for item in offenders[:30]:
                print(f"  {item}", file=sys.stderr)
        for msg in hook_violations + missing_checks:
            print(f"  {msg}", file=sys.stderr)
        return 1

    print("crate_split_c7a_storage_guard: OK (0 upward L1 -> L2 storage refs, all upcalls checked)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
