#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Verify R100 pure move of root `signs` (signs.rs + signs/) into L6 `reovim-ui`."""

from __future__ import annotations

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

MOVED = [
    ("crates/core/src/signs.rs", "crates/ui/src/signs.rs"),
    ("crates/core/src/signs/abi.rs", "crates/ui/src/signs/abi.rs"),
    ("crates/core/src/signs/builtins.rs", "crates/ui/src/signs/builtins.rs"),
    ("crates/core/src/signs/commands.rs", "crates/ui/src/signs/commands.rs"),
    ("crates/core/src/signs/retired.rs", "crates/ui/src/signs/retired.rs"),
]


def main() -> int:
    errs: list[str] = []
    for old, new in MOVED:
        if (ROOT / old).exists():
            errs.append(f"old path still exists: {old}")
        if not (ROOT / new).is_file():
            errs.append(f"new path missing: {new}")
    state = (ROOT / "crates/core/src/state.rs").read_text()
    if "pub mod signs;" in state:
        errs.append("crates/core/src/state.rs still declares `pub mod signs;`")
    ui_lib = (ROOT / "crates/ui/src/lib.rs").read_text()
    if "pub mod signs;" not in ui_lib:
        errs.append("crates/ui/src/lib.rs missing `pub mod signs;`")
    core_lib = (ROOT / "crates/core/src/lib.rs").read_text()
    if "signs," not in core_lib:
        errs.append("crates/core/src/lib.rs missing `signs` re-export from reovim_ui")
    if errs:
        print("ui_l6_root_signs_verify: FAIL")
        for e in errs:
            print(f"  {e}")
        return 1
    print(f"ui_l6_root_signs_verify: OK ({len(MOVED)} files in crates/ui/src/signs*)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
