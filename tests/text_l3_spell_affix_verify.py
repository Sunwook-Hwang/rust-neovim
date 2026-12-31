#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3g: L3 spell/affix.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    old_rel = "crates/core/src/spell/affix.rs"
    new_rel = "crates/text/src/spell_affix.rs"
    if not (ROOT / new_rel).is_file():
        fail(f"{new_rel} missing")
    if (ROOT / old_rel).exists():
        fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    if "pub mod spell_affix;" not in text_lib:
        fail("crates/text/src/lib.rs must export pub mod spell_affix")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    if "pub use reovim_text::spell_affix as affix;" not in spell_rs:
        fail("crates/core/src/spell.rs must re-export spell_affix as affix")

    print("text_l3_spell_affix_verify: OK")


if __name__ == "__main__":
    main()
