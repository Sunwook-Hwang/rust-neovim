#!/usr/bin/env python3
"""Contract test for F3: parallel sibling crate `reovim-events` bootstrapped with `autocmd` (12f R100)."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    cargo = ROOT / "crates/events/Cargo.toml"
    assert cargo.is_file(), "crates/events/Cargo.toml must exist"
    text = cargo.read_text()
    assert 'name = "reovim-events"' in text, "crates/events must define reovim-events"
    for forbidden in (
        "reovim-features",
        "reovim-eval",
        "reovim-edit",
        "reovim-ui",
        "reovim-lua",
        "reovim-runtime",
    ):
        assert forbidden not in text, f"reovim-events must stay a parallel sibling (no dep on {forbidden})"

    assert (ROOT / "crates/events/src/lib.rs").is_file(), "crates/events/src/lib.rs must exist"
    assert (ROOT / "crates/events/src/autocmd.rs").is_file(), "crates/events/src/autocmd.rs must exist"
    assert (ROOT / "crates/events/src/autocmd/retired.rs").is_file(), "crates/events/src/autocmd/retired.rs must exist"
    assert not (ROOT / "crates/core/src/autocmd.rs").exists(), "crates/core/src/autocmd.rs must be moved"
    assert not (ROOT / "crates/core/src/autocmd").exists(), "crates/core/src/autocmd/ must be moved"

    core_cargo = (ROOT / "crates/core/Cargo.toml").read_text()
    assert "reovim-events" in core_cargo, "crates/core/Cargo.toml must depend on reovim-events"

    print("crate_split_events_autocmd_contract: OK")


if __name__ == "__main__":
    main()
