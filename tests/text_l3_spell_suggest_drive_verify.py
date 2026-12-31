#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3l: L3 spell/suggest_drive.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    old_rel = "crates/core/src/spell/suggest_drive.rs"
    new_rel = "crates/text/src/spell_suggest_drive.rs"
    if not (ROOT / new_rel).is_file():
        fail(f"{new_rel} missing")
    if (ROOT / old_rel).exists():
        fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    if "pub mod spell_suggest_drive;" not in text_lib:
        fail("crates/text/src/lib.rs must export pub mod spell_suggest_drive")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    if "pub use reovim_text::spell_suggest_drive as suggest_drive;" not in spell_rs:
        fail("crates/core/src/spell.rs must re-export spell_suggest_drive as suggest_drive")

    print("text_l3_spell_suggest_drive_verify: OK")


if __name__ == "__main__":
    main()
