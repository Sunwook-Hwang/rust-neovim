#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4a: L2 reovim-storage bootstrap (linematch + marktree, 5k LOC)."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    cargo = ROOT / "crates/storage/Cargo.toml"
    if not cargo.is_file() or 'name = "reovim-storage"' not in cargo.read_text():
        fail("crates/storage/Cargo.toml missing or wrong package name")

    moved = [
        ("crates/core/src/linematch.rs", "crates/storage/src/linematch.rs"),
        ("crates/core/src/marktree.rs", "crates/base/src/marktree.rs"),
        ("crates/core/src/marktree/inspection.rs", "crates/base/src/marktree/inspection.rs"),
        ("crates/core/src/marktree/iterator.rs", "crates/base/src/marktree/iterator.rs"),
        ("crates/core/src/marktree/mutation.rs", "crates/base/src/marktree/mutation.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    core_lib = ((ROOT / "crates/core/src/state.rs" if (ROOT / "crates/core/src/state.rs").exists() else ROOT / "crates/core/src/lib.rs")).read_text()
    for token in ("pub use reovim_storage::linematch;", "pub use reovim_storage::marktree;"):
        if token not in core_lib:
            fail(f"crates/core/src/lib.rs missing {token}")

    print("storage_l2_bootstrap_verify: OK")


if __name__ == "__main__":
    main()
