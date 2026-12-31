#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4e: L2 fileio/read_lines.rs moves into reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    dst = ROOT / "crates/storage/src/fileio_read_lines.rs"
    old = ROOT / "crates/core/src/fileio/read_lines.rs"
    if not dst.is_file():
        fail("crates/storage/src/fileio_read_lines.rs missing")
    if old.exists():
        fail("crates/core/src/fileio/read_lines.rs should be moved to crates/storage/src/fileio_read_lines.rs")

    if "pub mod fileio_read_lines;" not in (ROOT / "crates/storage/src/lib.rs").read_text():
        fail("crates/storage/src/lib.rs must export pub mod fileio_read_lines")
    if "use reovim_storage::fileio_read_lines as read_lines;" not in (ROOT / "crates/core/src/fileio.rs").read_text():
        fail("crates/core/src/fileio.rs must re-export reovim_storage::fileio_read_lines as read_lines")

    print("storage_l2_fileio_read_lines_verify: OK")


if __name__ == "__main__":
    main()
