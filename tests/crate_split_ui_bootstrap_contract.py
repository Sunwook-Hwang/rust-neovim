#!/usr/bin/env python3
"""Contract test for D1a: L6 `reovim-ui` bootstrap (terminfo + tui + ui_client pure move)."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    ui_cargo = ROOT / "crates/ui/Cargo.toml"
    assert ui_cargo.is_file(), "crates/ui/Cargo.toml must exist"
    assert 'name = "reovim-ui"' in ui_cargo.read_text(), "crates/ui must define reovim-ui"

    for rel in (
        "crates/ui/src/lib.rs",
        "crates/ui/src/terminfo.rs",
        "crates/ui/src/tui.rs",
        "crates/ui/src/ui_client.rs",
        "crates/ui/src/ui_client_retired.rs",
    ):
        assert (ROOT / rel).is_file(), f"{rel} must exist"

    for gone in (
        "crates/core/src/terminfo.rs",
        "crates/core/src/terminfo",
        "crates/core/src/tui.rs",
        "crates/core/src/tui",
        "crates/core/src/ui_client.rs",
        "crates/core/src/ui_client_retired.rs",
    ):
        assert not (ROOT / gone).exists(), f"{gone} must be moved to crates/ui"

    core_cargo = (ROOT / "crates/core/Cargo.toml").read_text()
    assert "reovim-ui" in core_cargo, "crates/core/Cargo.toml must depend on reovim-ui"

    print("crate_split_ui_bootstrap_contract: OK")


if __name__ == "__main__":
    main()
