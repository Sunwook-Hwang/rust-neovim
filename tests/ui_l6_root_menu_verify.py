#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Verify R100 pure move of root `menu` (menu.rs + menu/) into L6 `reovim-ui`."""

from __future__ import annotations

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

MOVED = [
    ("crates/core/src/menu.rs", "crates/ui/src/menu.rs"),
    ("crates/core/src/menu/completion.rs", "crates/ui/src/menu/completion.rs"),
    ("crates/core/src/menu/display.rs", "crates/ui/src/menu/display.rs"),
    ("crates/core/src/menu/execution.rs", "crates/ui/src/menu/execution.rs"),
    ("crates/core/src/menu/metadata.rs", "crates/ui/src/menu/metadata.rs"),
    ("crates/core/src/menu/ownership.rs", "crates/ui/src/menu/ownership.rs"),
    ("crates/core/src/menu/registry.rs", "crates/ui/src/menu/registry.rs"),
    ("crates/core/src/menu/retired.rs", "crates/ui/src/menu/retired.rs"),
    ("crates/core/src/menu/translation.rs", "crates/ui/src/menu/translation.rs"),
    ("crates/core/src/menu/tree.rs", "crates/ui/src/menu/tree.rs"),
]


def main() -> int:
    errs: list[str] = []
    for old, new in MOVED:
        if (ROOT / old).exists():
            errs.append(f"old path still exists: {old}")
        if not (ROOT / new).is_file():
            errs.append(f"new path missing: {new}")
    state = (ROOT / "crates/core/src/state.rs").read_text()
    if "pub mod menu;" in state:
        errs.append("crates/core/src/state.rs still declares `pub mod menu;`")
    ui_lib = (ROOT / "crates/ui/src/lib.rs").read_text()
    if "pub mod menu;" not in ui_lib:
        errs.append("crates/ui/src/lib.rs missing `pub mod menu;`")
    core_lib = (ROOT / "crates/core/src/lib.rs").read_text()
    if "menu," not in core_lib:
        errs.append("crates/core/src/lib.rs missing `menu` re-export from reovim_ui")
    if errs:
        print("ui_l6_root_menu_verify: FAIL")
        for e in errs:
            print(f"  {e}")
        return 1
    print(f"ui_l6_root_menu_verify: OK ({len(MOVED)} files in crates/ui/src/menu*)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
