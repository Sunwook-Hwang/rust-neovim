#!/usr/bin/env python3
"""Contract test for F2: `quickfix` (23f R100) moved into parallel sibling crate `reovim-features`."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    cargo = ROOT / "crates/features/Cargo.toml"
    assert cargo.is_file(), "crates/features/Cargo.toml must exist"
    text = cargo.read_text()
    for forbidden in ("reovim-edit", "reovim-ui", "reovim-lua", "reovim-runtime"):
        assert forbidden not in text, f"reovim-features must stay a parallel sibling (no dep on {forbidden})"

    assert (ROOT / "crates/features/src/quickfix.rs").is_file(), "crates/features/src/quickfix.rs must exist"
    assert (ROOT / "crates/features/src/quickfix/retired.rs").is_file(), "crates/features/src/quickfix/retired.rs must exist"
    assert not (ROOT / "crates/core/src/quickfix.rs").exists(), "crates/core/src/quickfix.rs must be moved"
    assert not (ROOT / "crates/core/src/quickfix").exists(), "crates/core/src/quickfix/ must be moved"

    print("crate_split_features_quickfix_contract: OK")


if __name__ == "__main__":
    main()
