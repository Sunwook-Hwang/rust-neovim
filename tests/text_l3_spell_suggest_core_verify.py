#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3k: L3 spell/suggest_{score,list,sound,walk}.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/spell/suggest_score.rs", "crates/text/src/spell_suggest_score.rs"),
        ("crates/core/src/spell/suggest_list.rs", "crates/text/src/spell_suggest_list.rs"),
        ("crates/core/src/spell/suggest_sound.rs", "crates/text/src/spell_suggest_sound.rs"),
        ("crates/core/src/spell/suggest_walk.rs", "crates/text/src/spell_suggest_walk.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    for mod in (
        "spell_suggest_score",
        "spell_suggest_list",
        "spell_suggest_sound",
        "spell_suggest_walk",
    ):
        if f"pub mod {mod};" not in text_lib:
            fail(f"crates/text/src/lib.rs must export pub mod {mod}")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    for alias in (
        "pub use reovim_text::spell_suggest_score as suggest_score;",
        "pub use reovim_text::spell_suggest_list as suggest_list;",
        "pub use reovim_text::spell_suggest_sound as suggest_sound;",
        "pub use reovim_text::spell_suggest_walk as suggest_walk;",
    ):
        if alias not in spell_rs:
            fail(f"crates/core/src/spell.rs must contain: {alias}")

    print("text_l3_spell_suggest_core_verify: OK")


if __name__ == "__main__":
    main()
