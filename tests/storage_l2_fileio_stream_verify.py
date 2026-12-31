#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4j: fileio/{encoding,patterns,read_stream}.rs (~53 KB) move into L2 reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    for old_rel, new_rel in (
        ("crates/core/src/fileio/encoding.rs", "crates/storage/src/fileio_encoding.rs"),
        ("crates/core/src/fileio/patterns.rs", "crates/storage/src/fileio_patterns.rs"),
        ("crates/core/src/fileio/read_stream.rs", "crates/storage/src/fileio_read_stream.rs"),
    ):
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} must be moved to {new_rel}")
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")

    storage_lib = (ROOT / "crates/storage/src/lib.rs").read_text()
    for m in ("pub mod fileio_encoding;", "pub mod fileio_patterns;", "pub mod fileio_read_stream;"):
        if m not in storage_lib:
            fail(f"crates/storage/src/lib.rs missing {m}")

    fileio_rs = (ROOT / "crates/core/src/fileio.rs").read_text()
    for reexp in (
        "reovim_storage::fileio_encoding",
        "reovim_storage::fileio_patterns",
        "reovim_storage::fileio_read_stream",
    ):
        if reexp not in fileio_rs:
            fail(f"crates/core/src/fileio.rs missing re-export {reexp}")

    print("storage_l2_fileio_stream_verify: OK")


if __name__ == "__main__":
    main()
