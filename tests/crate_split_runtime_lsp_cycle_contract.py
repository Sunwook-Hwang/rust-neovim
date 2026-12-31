#!/usr/bin/env python3
"""Contract test for Track B PR B2a: zero L0..L7 -> L8/L9 (runtime_rs)
source references, and every link-time upcall in
crates/core/src/upcalls_l8_l9.rs has a compile-time signature check in
crates/core/src/upcall_checks_l8_l9.rs.

# mode: static source contract; no editor binary launched
"""

from pathlib import Path
import re

from _core_crates import below_the_facade

ROOT = Path(__file__).resolve().parents[1]
CORE_SRC = ROOT / "crates/core/src"

RE_RUNTIME_RS_NON_UV = re.compile(r"\bruntime_rs::(?!uv\b)[A-Za-z0-9_]+")
RE_EXTERN_FN = re.compile(r"\bfn\s+([A-Za-z0-9_]+)\s*\(")


def test_no_lower_layer_runtime_lsp_imports():
    offenders: list[str] = []
    for rs in below_the_facade(CORE_SRC):
        rel = rs.relative_to(CORE_SRC).as_posix()
        for lineno, line in enumerate(rs.read_text().splitlines(), 1):
            s = line.strip()
            if s.startswith("//"):
                continue
            if RE_RUNTIME_RS_NON_UV.search(s):
                offenders.append(f"L0..L7->L8/L9 {rel}:{lineno}: {s}")
    assert not offenders, (
        f"Found {len(offenders)} upward L8/L9 references:\n" + "\n".join(offenders[:25])
    )


def test_upcalls_l8_l9_have_compile_time_checks():
    upcalls = CORE_SRC / "upcalls_l8_l9.rs"
    check_files = [p for p in (CORE_SRC / "upcall_checks_l8_l9.rs", CORE_SRC / "upcall_checks.rs") if p.is_file()]
    assert upcalls.is_file(), f"Missing {upcalls}"
    assert check_files, "Missing crates/core/src/upcall_checks*.rs"
    upcall_text = upcalls.read_text()
    check_text = "\n".join(p.read_text() for p in check_files)

    extern_blocks = re.findall(
        r'(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{([^}]*)\}',
        upcall_text,
        re.S,
    )
    assert len(extern_blocks) == 1, (
        f"Expected exactly 1 extern block in upcalls_l8_l9.rs, found {len(extern_blocks)}"
    )
    declared = sorted(set(RE_EXTERN_FN.findall(extern_blocks[0])))
    assert declared, "Expected at least one declared upcall symbol in upcalls_l8_l9.rs"

    missing = [
        sym
        for sym in declared
        if f"upcalls_l8_l9::{sym}" not in check_text
        and not re.search(rf"\bcheck_upcall!\(\s*{re.escape(sym)}\b", check_text)
    ]
    assert not missing, (
        f"Upcall symbols missing from crates/core/src/upcall_checks_l8_l9.rs: {missing}"
    )


if __name__ == "__main__":
    test_no_lower_layer_runtime_lsp_imports()
    test_upcalls_l8_l9_have_compile_time_checks()
    print("crate_split_runtime_lsp_cycle_contract: OK")
