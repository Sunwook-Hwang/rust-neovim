#!/usr/bin/env python3
"""Contract test for Track B PR B2b: L8 `reovim-runtime` pure move.

# mode: static source contract; no editor binary launched
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> None:
    assert (ROOT / "crates/runtime/Cargo.toml").is_file(), "crates/runtime/Cargo.toml missing"
    assert (ROOT / "crates/runtime/src/runtime/source.rs").is_file(), "crates/runtime source loader missing"
    assert not (ROOT / "crates/core/src/runtime_rs/plugins").exists(), "runtime plugins should not live in crates/core"
    print("crate_split_runtime_pure_move_contract: OK")


if __name__ == "__main__":
    main()
