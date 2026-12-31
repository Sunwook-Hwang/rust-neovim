#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3p: L3 spell/suggest_command.rs move into reovim-text."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    errors: list[str] = []
    old_rel = "crates/core/src/spell/suggest_command.rs"
    new_rel = "crates/text/src/spell_suggest_command.rs"

    if (ROOT / old_rel).exists():
        errors.append(f"{old_rel} must be moved into crates/text")
    if not (ROOT / new_rel).exists():
        errors.append(f"{new_rel} missing")

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text(encoding="utf-8")
    if "pub mod spell_suggest_command;" not in text_lib:
        errors.append("crates/text/src/lib.rs missing pub mod spell_suggest_command;")

    spell_rs = (ROOT / "crates/core/src/spell.rs").read_text(encoding="utf-8")
    if "pub use reovim_text::spell_suggest_command as suggest_command;" not in spell_rs:
        errors.append(
            "crates/core/src/spell.rs missing pub use reovim_text::spell_suggest_command as suggest_command;"
        )

    manifest = json.loads(
        (ROOT / "scripts/crate_split_manifest.json").read_text(encoding="utf-8")
    )
    text_entry = next(c for c in manifest["crates"] if c.get("name") == "reovim-text")
    moved = {m["dst"] for m in text_entry["modules"] if m.get("moved")}
    if new_rel not in moved:
        errors.append(f"manifest reovim-text.modules missing moved {new_rel}")

    if errors:
        for err in errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1

    print("text_l3_spell_sugcmd_verify: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
