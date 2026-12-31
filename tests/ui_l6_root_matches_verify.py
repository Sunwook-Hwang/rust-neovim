#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Verify R100 pure move of root `matches` (matches.rs + matches/) into L6 `reovim-ui`."""

from __future__ import annotations

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

MOVED = [
    ("crates/core/src/matches.rs", "crates/ui/src/matches.rs"),
    ("crates/core/src/matches/abi.rs", "crates/ui/src/matches/abi.rs"),
    ("crates/core/src/matches/builtins.rs", "crates/ui/src/matches/builtins.rs"),
    ("crates/core/src/matches/retired.rs", "crates/ui/src/matches/retired.rs"),
]


def main() -> int:
    errs: list[str] = []
    for old, new in MOVED:
        if (ROOT / old).exists():
            errs.append(f"old path still exists: {old}")
        if not (ROOT / new).is_file():
            errs.append(f"new path missing: {new}")
    state = (ROOT / "crates/core/src/state.rs").read_text()
    if "pub mod matches;" in state:
        errs.append("crates/core/src/state.rs still declares `pub mod matches;`")
    ui_lib = (ROOT / "crates/ui/src/lib.rs").read_text()
    if "pub mod matches;" not in ui_lib:
        errs.append("crates/ui/src/lib.rs missing `pub mod matches;`")
    core_lib = (ROOT / "crates/core/src/lib.rs").read_text()
    if "matches," not in core_lib:
        errs.append("crates/core/src/lib.rs missing `matches` re-export from reovim_ui")
    if errs:
        print("ui_l6_root_matches_verify: FAIL")
        for e in errs:
            print(f"  {e}")
        return 1
    print(f"ui_l6_root_matches_verify: OK ({len(MOVED)} files in crates/ui/src/matches*)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
