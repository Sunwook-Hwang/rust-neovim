#!/usr/bin/env python3
"""Contract test for F1: parallel sibling crate `reovim-features` bootstrapped with `tag` (15f R100)."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    cargo = ROOT / "crates/features/Cargo.toml"
    assert cargo.is_file(), "crates/features/Cargo.toml must exist"
    text = cargo.read_text()
    assert 'name = "reovim-features"' in text, "crates/features must define reovim-features"
    for forbidden in ("reovim-edit", "reovim-ui", "reovim-lua", "reovim-runtime"):
        assert forbidden not in text, f"reovim-features must stay a parallel sibling (no dep on {forbidden})"

    assert (ROOT / "crates/features/src/lib.rs").is_file(), "crates/features/src/lib.rs must exist"
    assert (ROOT / "crates/features/src/tag.rs").is_file(), "crates/features/src/tag.rs must exist"
    assert (ROOT / "crates/features/src/tag/retired.rs").is_file(), "crates/features/src/tag/retired.rs must exist"
    assert not (ROOT / "crates/core/src/tag.rs").exists(), "crates/core/src/tag.rs must be moved"
    assert not (ROOT / "crates/core/src/tag").exists(), "crates/core/src/tag/ must be moved"

    core_cargo = (ROOT / "crates/core/Cargo.toml").read_text()
    assert "reovim-features" in core_cargo, "crates/core/Cargo.toml must depend on reovim-features"

    print("crate_split_features_tag_contract: OK")


if __name__ == "__main__":
    main()
