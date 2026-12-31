#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4c: L2 storage/memfile.rs (939 LOC) moves into reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    new_f = ROOT / "crates/storage/src/memfile.rs"
    old_f = ROOT / "crates/core/src/storage/memfile.rs"
    if not new_f.is_file():
        fail("crates/storage/src/memfile.rs missing")
    if old_f.exists():
        fail("crates/core/src/storage/memfile.rs should be moved to crates/storage/src/memfile.rs")

    storage_rs = (ROOT / "crates/core/src/storage.rs").read_text()
    if "reovim_storage::memfile" not in storage_rs:
        fail("crates/core/src/storage.rs must re-export memfile from reovim_storage")

    checks = (ROOT / "crates/core/src/upcall_checks.rs").read_text()
    if "reovim_storage::upcalls::reovim_upcall_l2_mf_error" in checks:
        fail("reovim_upcall_l2_mf_error was retired in Pillar C44 and must not return")

    print("storage_l2_memfile_verify: OK")


if __name__ == "__main__":
    main()
