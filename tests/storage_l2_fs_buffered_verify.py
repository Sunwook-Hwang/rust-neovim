#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4g: L2 filesystem/buffered.rs move into reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    old_rel = "crates/core/src/filesystem/buffered.rs"
    new_rel = "crates/storage/src/filesystem_buffered.rs"
    if not (ROOT / new_rel).is_file():
        fail(f"{new_rel} missing")
    if (ROOT / old_rel).exists():
        fail(f"{old_rel} should be moved to {new_rel}")

    storage_lib = (ROOT / "crates/storage/src/lib.rs").read_text()
    if "pub mod filesystem_buffered;" not in storage_lib:
        fail("crates/storage/src/lib.rs must export pub mod filesystem_buffered")

    fs_rs = (ROOT / "crates/core/src/filesystem.rs").read_text()
    if "pub use reovim_storage::filesystem_buffered as buffered;" not in fs_rs:
        fail("crates/core/src/filesystem.rs must re-export filesystem_buffered as buffered")

    print("storage_l2_fs_buffered_verify: OK")


if __name__ == "__main__":
    main()
