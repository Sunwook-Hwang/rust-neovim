#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3a: L3 reovim-text bootstrap (regex/equivalence + regex/nfa/op, 1,585 LOC)."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    cargo = ROOT / "crates/text/Cargo.toml"
    if not cargo.is_file() or 'name = "reovim-text"' not in cargo.read_text():
        fail("crates/text/Cargo.toml missing or wrong package name")

    moved = [
        ("crates/core/src/regex/equivalence.rs", "crates/text/src/regex_equivalence.rs"),
        ("crates/core/src/regex/nfa/op.rs", "crates/text/src/regex_nfa_op.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    regex_rs = (ROOT / "crates/text/src/regex_engine/mod.rs").read_text()
    if "crate::regex_equivalence" not in regex_rs:
        fail("crates/text/src/regex_engine/mod.rs must use regex_equivalence from reovim_text")

    nfa_rs = (ROOT / "crates/text/src/regex_engine/nfa.rs").read_text()
    if "crate::regex_nfa_op" not in nfa_rs:
        fail("crates/text/src/regex_engine/nfa.rs must use regex_nfa_op from reovim_text")

    print("text_l3_bootstrap_verify: OK")


if __name__ == "__main__":
    main()
