#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3r: spell/output.rs (633 LOC) moved into L3 reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    old_f = ROOT / "crates/core/src/spell/output.rs"
    new_f = ROOT / "crates/text/src/spell_output.rs"
    if old_f.exists():
        fail("crates/core/src/spell/output.rs must be moved to crates/text/src/spell_output.rs")
    if not new_f.is_file():
        fail("crates/text/src/spell_output.rs missing")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    if "pub mod spell_output;" not in text_lib:
        fail("crates/text/src/lib.rs missing pub mod spell_output;")

    core_spell = (ROOT / "crates/core/src/spell.rs").read_text()
    if "reovim_text::spell_output" not in core_spell:
        fail("crates/core/src/spell.rs must re-export spell_output from reovim_text")

    print("text_l3_spell_output_verify: OK")


if __name__ == "__main__":
    main()
