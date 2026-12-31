#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4b: L2 highlight_init_tables + fileio_stdio move into reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/highlight_group/init_tables.rs", "crates/storage/src/highlight_init_tables.rs"),
        ("crates/core/src/fileio/stdio.rs", "crates/storage/src/fileio_stdio.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")
    # highlight_group's own crate after the split (#1333) must not grow the leaf back either.
    if (ROOT / "crates/display/src/highlight_group/init_tables.rs").exists():
        fail("crates/display/src/highlight_group/init_tables.rs should stay in reovim-storage")

    # The crate split (#1333) moved highlight_group.rs from reovim-core to reovim-display.
    hg = (ROOT / "crates/display/src/highlight_group.rs").read_text()
    if "reovim_storage::highlight_init_tables" not in hg:
        fail("crates/display/src/highlight_group.rs must re-export highlight_init_tables")

    fio = (ROOT / "crates/core/src/fileio.rs").read_text()
    if "reovim_storage::fileio_stdio" not in fio:
        fail("crates/core/src/fileio.rs must re-export fileio_stdio")

    print("storage_l2_leaves_verify: OK")


if __name__ == "__main__":
    main()
