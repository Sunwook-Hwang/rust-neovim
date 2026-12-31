#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3m: L3 spell/{commands,wordlist}.rs move into reovim-text."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/spell/commands.rs", "crates/text/src/spell_commands.rs"),
        ("crates/core/src/spell/wordlist.rs", "crates/text/src/spell_wordlist.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text()
    for mod in ("spell_commands", "spell_wordlist"):
        if f"pub mod {mod};" not in text_lib:
            fail(f"crates/text/src/lib.rs must export pub mod {mod}")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text()
    for alias in (
        "pub use reovim_text::spell_commands as commands;",
        "pub use reovim_text::spell_wordlist as wordlist;",
    ):
        if alias not in spell_rs:
            fail(f"crates/core/src/spell.rs must contain: {alias}")

    print("text_l3_spell_cmd_wl_verify: OK")


if __name__ == "__main__":
    main()
