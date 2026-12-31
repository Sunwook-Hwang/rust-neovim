#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3n: L3 spell/{language,tree_debug}.rs move into reovim-text."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    errors: list[str] = []
    moves = [
        ("crates/core/src/spell/language.rs", "crates/text/src/spell_language.rs"),
        ("crates/core/src/spell/tree_debug.rs", "crates/text/src/spell_tree_debug.rs"),
    ]
    for old_rel, new_rel in moves:
        if (ROOT / old_rel).exists():
            errors.append(f"{old_rel} must be moved into crates/text")
        if not (ROOT / new_rel).exists():
            errors.append(f"{new_rel} missing")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text(encoding="utf-8")
    for mod in ("pub mod spell_language;", "pub mod spell_tree_debug;"):
        if mod not in text_lib:
            errors.append(f"crates/text/src/lib.rs missing {mod}")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text(encoding="utf-8")
    for reexp in (
        "pub use reovim_text::spell_language as language;",
        "pub use reovim_text::spell_tree_debug as tree_debug;",
    ):
        if reexp not in spell_rs:
            errors.append(f"crates/core/src/spell.rs missing {reexp}")

    manifest = json.loads(
        (ROOT / "scripts/crate_split_manifest.json").read_text(encoding="utf-8")
    )
    text_entry = next(c for c in manifest["crates"] if c.get("name") == "reovim-text")
    moved = {m["dst"] for m in text_entry["modules"] if m.get("moved")}
    for _, new_rel in moves:
        if new_rel not in moved:
            errors.append(f"manifest reovim-text.modules missing moved {new_rel}")

    if errors:
        for err in errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1

    print("text_l3_spell_lang_debug_verify: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
