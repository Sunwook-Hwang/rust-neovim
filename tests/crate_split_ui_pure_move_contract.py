#!/usr/bin/env python3
"""Contract test for D1c: full L6 `reovim-ui` pure move (all 10 remaining UI modules)."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    assert (ROOT / "crates/ui/build.rs").is_file(), "crates/ui/build.rs must exist (R6)"

    for rel in (
        "crates/ui/src/api/mod.rs",
        "crates/ui/src/compositor.rs",
        "crates/ui/src/drawline.rs",
        "crates/ui/src/grid.rs",
        "crates/ui/src/popupmenu.rs",
        "crates/ui/src/screen.rs",
        "crates/ui/src/statusline.rs",
        "crates/ui/src/terminal.rs",
        "crates/ui/src/ui.rs",
        "crates/ui/src/ui_retired.rs",
        "crates/ui/src/ui_upcall_exports.rs",
    ):
        assert (ROOT / rel).is_file(), f"{rel} must exist"

    for gone in (
        "crates/core/src/api",
        "crates/core/src/compositor.rs",
        "crates/core/src/drawline.rs",
        "crates/core/src/grid.rs",
        "crates/core/src/popupmenu.rs",
        "crates/core/src/screen.rs",
        "crates/core/src/statusline.rs",
        "crates/core/src/terminal.rs",
        "crates/core/src/ui.rs",
        "crates/core/src/ui_retired.rs",
        "crates/core/src/ui_upcall_exports.rs",
    ):
        assert not (ROOT / gone).exists(), f"{gone} must be moved to crates/ui"

    print("crate_split_ui_pure_move_contract: OK")


if __name__ == "__main__":
    main()
