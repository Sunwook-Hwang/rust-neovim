#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4f: L2 fileio/{read_block,read_decode}.rs move into reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/fileio/read_block.rs", "crates/storage/src/fileio_read_block.rs"),
        ("crates/core/src/fileio/read_decode.rs", "crates/storage/src/fileio_read_decode.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    storage_lib = (ROOT / "crates/storage/src/lib.rs").read_text()
    for mod in ("fileio_read_block", "fileio_read_decode"):
        if f"pub mod {mod};" not in storage_lib:
            fail(f"crates/storage/src/lib.rs must export pub mod {mod}")

    # A4j (crate split, #1333) moved the only consumer, fileio/read_stream.rs, into reovim-storage
    # as fileio_read_stream.rs, and core's `read_block`/`read_decode` aliases went with it. The
    # fact checked is unchanged: the consumer reaches the moved modules (now crate-local), and
    # reovim-core keeps no own copy of them.
    stream_rs = (ROOT / "crates/storage/src/fileio_read_stream.rs").read_text()
    if "use crate::fileio_read_block::" not in stream_rs:
        fail("crates/storage/src/fileio_read_stream.rs must use crate::fileio_read_block")
    if "use crate::fileio_read_decode as read_decode;" not in stream_rs:
        fail("crates/storage/src/fileio_read_stream.rs must use crate::fileio_read_decode as read_decode")
    fileio_rs = (ROOT / "crates/core/src/fileio.rs").read_text()
    for mod in ("read_block", "read_decode"):
        if f"mod {mod};" in fileio_rs or f"mod {mod} {{" in fileio_rs:
            fail(f"crates/core/src/fileio.rs must not define its own {mod} module")

    print("storage_l2_fileio_read_decode_verify: OK")


if __name__ == "__main__":
    main()
