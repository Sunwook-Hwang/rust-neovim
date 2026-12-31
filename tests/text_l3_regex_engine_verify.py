#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A3q: L3 regex engine (regex.rs + nfa/bt/substitute) move into reovim-text."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    errors: list[str] = []
    moves = [
        ("crates/core/src/regex/nfa.rs", "crates/text/src/regex_engine/nfa.rs"),
        ("crates/core/src/regex/bt.rs", "crates/text/src/regex_engine/bt.rs"),
        ("crates/core/src/regex/substitute.rs", "crates/text/src/regex_engine/substitute.rs"),
    ]
    for old_rel, new_rel in moves:
        if (ROOT / old_rel).exists():
            errors.append(f"{old_rel} must be moved into crates/text")
        if not (ROOT / new_rel).exists():
            errors.append(f"{new_rel} missing")

    if not (ROOT / "crates/text/src/regex_engine/mod.rs").exists():
        errors.append("crates/text/src/regex_engine/mod.rs missing")

    core_regex = (ROOT / "crates/core/src/regex.rs").read_text(encoding="utf-8")
    if "pub use reovim_text::regex_engine::*;" not in core_regex:
        errors.append("crates/core/src/regex.rs must re-export reovim_text::regex_engine::*")
    if len(core_regex.splitlines()) > 120:
        errors.append(
            f"crates/core/src/regex.rs should be a thin facade (<=120 lines), got {len(core_regex.splitlines())}"
        )

    text_lib = (ROOT / "crates/text/src/lib.rs").read_text(encoding="utf-8")
    if "pub mod regex_engine;" not in text_lib:
        errors.append("crates/text/src/lib.rs missing pub mod regex_engine;")

    manifest = json.loads(
        (ROOT / "scripts/crate_split_manifest.json").read_text(encoding="utf-8")
    )
    text_entry = next(c for c in manifest["crates"] if c.get("name") == "reovim-text")
    moved = {m["dst"] for m in text_entry["modules"] if m.get("moved")}
    for new_rel in (
        "crates/text/src/regex_engine/mod.rs",
        "crates/text/src/regex_engine/nfa.rs",
        "crates/text/src/regex_engine/bt.rs",
        "crates/text/src/regex_engine/substitute.rs",
    ):
        if new_rel not in moved:
            errors.append(f"manifest reovim-text.modules missing moved {new_rel}")

    if errors:
        for err in errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1

    print("text_l3_regex_engine_verify: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
