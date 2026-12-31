#!/usr/bin/env python3
"""Contract test for Track B PR B1a: zero L0..L6 -> L7 (lua) source cycles,
and every link-time upcall in crates/*/src/upcalls.rs has a compile-time
signature check in crates/core/src/upcall_checks.rs.

# mode: static source contract; no editor binary launched
"""

from pathlib import Path
import re
import sys

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
CORE_SRC = ROOT / "crates/core/src"

RE_CRATE_LUA = re.compile(r"\bcrate::lua\b")
RE_EXTERN_FN = re.compile(r"\bfn\s+([A-Za-z0-9_]+)\s*\(")


def test_no_lower_layer_lua_imports():
    offenders: list[str] = []
    for rs in below_the_facade(CORE_SRC):
        rel = rs.relative_to(CORE_SRC).as_posix()
        for lineno, line in enumerate(rs.read_text().splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("//"):
                continue
            if RE_CRATE_LUA.search(stripped):
                offenders.append(f"{rel}:{lineno}: {stripped}")
    assert not offenders, (
        f"Found {len(offenders)} L0..L6 -> L7 (crate::lua) references:\n"
        + "\n".join(offenders[:20])
    )


def test_upcalls_have_compile_time_signature_checks():
    upcalls = CORE_SRC / "upcalls.rs"
    checks = CORE_SRC / "upcall_checks.rs"
    assert upcalls.is_file(), f"Missing {upcalls}"
    assert checks.is_file(), f"Missing {checks}"
    upcall_text = upcalls.read_text()
    check_text = checks.read_text()

    extern_blocks = re.findall(
        r'(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}',
        upcall_text,
        re.S,
    )
    assert len(extern_blocks) == 1, (
        f"Expected exactly 1 extern block in upcalls.rs, found {len(extern_blocks)}"
    )
    declared = sorted(set(RE_EXTERN_FN.findall(extern_blocks[0])))
    assert declared, "Expected at least one declared upcall symbol in upcalls.rs"

    missing = [
        sym
        for sym in declared
        if f"upcalls::{sym}" not in check_text
        and not re.search(rf"\bcheck_upcall!\(\s*{re.escape(sym)}\b", check_text)
    ]
    assert not missing, (
        f"Upcall symbols missing from crates/core/src/upcall_checks.rs: {missing}"
    )


if __name__ == "__main__":
    test_no_lower_layer_lua_imports()
    test_upcalls_have_compile_time_signature_checks()
    print("crate_split_lua_cycle_contract: OK")
