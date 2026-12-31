#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3j: L3 spell/{sugfile,sugload,builder}.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/spell/sugfile.rs", "crates/text/src/spell_sugfile.rs"),
        ("crates/core/src/spell/sugload.rs", "crates/text/src/spell_sugload.rs"),
        ("crates/core/src/spell/builder.rs", "crates/text/src/spell_builder.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    for mod in ("spell_sugfile", "spell_sugload", "spell_builder"):
        if f"pub mod {mod};" not in text_lib:
            fail(f"crates/text/src/lib.rs must export pub mod {mod}")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    for alias in (
        "pub use reovim_text::spell_sugfile as sugfile;",
        "pub use reovim_text::spell_sugload as sugload;",
        "pub use reovim_text::spell_builder as builder;",
    ):
        if alias not in spell_rs:
            fail(f"crates/core/src/spell.rs must contain: {alias}")

    print("text_l3_spell_builder_sug_verify: OK")


if __name__ == "__main__":
    main()
