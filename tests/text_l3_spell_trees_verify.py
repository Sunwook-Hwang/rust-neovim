#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3c: L3 spell/{models,wordtree,sugtable}.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/spell/models.rs", "crates/text/src/spell_models.rs"),
        ("crates/core/src/spell/wordtree.rs", "crates/text/src/spell_wordtree.rs"),
        ("crates/core/src/spell/sugtable.rs", "crates/text/src/spell_sugtable.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    for mod in ("upcalls", "spell_models", "spell_wordtree", "spell_sugtable"):
        if f"pub mod {mod};" not in text_lib:
            fail(f"crates/text/src/lib.rs must export pub mod {mod}")

    if not (ROOT / "crates/core/src/upcall_exports_l3.rs").is_file():
        fail("crates/core/src/upcall_exports_l3.rs missing")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    for alias in (
        "pub use reovim_text::spell_models as models;",
        "pub use reovim_text::spell_wordtree as wordtree;",
        "pub use reovim_text::spell_sugtable as sugtable;",
    ):
        if alias not in spell_rs:
            fail(f"crates/core/src/spell.rs must contain: {alias}")

    print("text_l3_spell_trees_verify: OK")


if __name__ == "__main__":
    main()
