#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3b: L3 regex/cache.rs, Program, and search.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/regex/cache.rs", "crates/text/src/regex_cache.rs"),
        ("crates/core/src/search.rs", "crates/text/src/search.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    program_rs = ROOT / "crates/text/src/regex_engine/program.rs"
    if not program_rs.is_file() or "pub struct Program {" not in program_rs.read_text():
        fail("crates/text/src/regex_engine/program.rs must define pub struct Program")

    search_mod = ROOT / "crates/core/src/search/mod.rs"
    if not search_mod.is_file() or "pub use reovim_text::search::*;" not in search_mod.read_text():
        fail("crates/core/src/search/mod.rs must re-export reovim_text::search::*")

    print("text_l3_cache_search_verify: OK")


if __name__ == "__main__":
    main()
