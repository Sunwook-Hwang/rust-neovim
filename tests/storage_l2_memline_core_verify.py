#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4i: storage/memline.rs (~2,600 LOC) moves into L2 reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    new_f = ROOT / "crates/storage/src/memline.rs"
    if not new_f.is_file():
        fail("crates/storage/src/memline.rs missing")

    core_f = ROOT / "crates/core/src/storage/memline.rs"
    core_lines = len(core_f.read_text().splitlines())
    if core_lines > 80:
        fail(f"crates/core/src/storage/memline.rs should be a thin facade (<= 80 lines), got {core_lines}")

    storage_lib = (ROOT / "crates/storage/src/lib.rs").read_text()
    if "pub mod memline;" not in storage_lib:
        fail("crates/storage/src/lib.rs missing pub mod memline;")

    if "reovim_storage::memline" not in core_f.read_text():
        fail("crates/core/src/storage/memline.rs must re-export from reovim_storage::memline")

    print("storage_l2_memline_core_verify: OK")


if __name__ == "__main__":
    main()
