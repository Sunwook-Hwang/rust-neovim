#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3h: L3 spell/wordfile.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    old_rel = "crates/core/src/spell/wordfile.rs"
    new_rel = "crates/text/src/spell_wordfile.rs"
    if not (ROOT / new_rel).is_file():
        fail(f"{new_rel} missing")
    if (ROOT / old_rel).exists():
        fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    if "pub mod spell_wordfile;" not in text_lib:
        fail("crates/text/src/lib.rs must export pub mod spell_wordfile")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    if "pub use reovim_text::spell_wordfile as wordfile;" not in spell_rs:
        fail("crates/core/src/spell.rs must re-export spell_wordfile as wordfile")

    print("text_l3_spell_wordfile_verify: OK")


if __name__ == "__main__":
    main()
