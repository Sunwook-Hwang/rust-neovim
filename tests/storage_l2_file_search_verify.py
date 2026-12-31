#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4l: 5 paths/file_search submodules (~53 KB) move into L2 reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent

MODULES = ("cursor", "find", "init", "iterate", "state")


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    for name in MODULES:
        old_f = ROOT / f"crates/core/src/paths/file_search/{name}.rs"
        new_f = ROOT / f"crates/storage/src/paths/file_search/{name}.rs"
        if old_f.exists():
            fail(f"{old_f.relative_to(ROOT)} must be moved to {new_f.relative_to(ROOT)}")
        if not new_f.is_file():
            fail(f"{new_f.relative_to(ROOT)} missing")

    paths_mod = (ROOT / "crates/storage/src/paths/mod.rs").read_text()
    if "pub mod file_search;" not in paths_mod:
        fail("crates/storage/src/paths/mod.rs missing pub mod file_search;")

    core_fs = (ROOT / "crates/core/src/paths/file_search/mod.rs").read_text()
    if "reovim_storage::paths::file_search" not in core_fs:
        fail("crates/core/src/paths/file_search/mod.rs must re-export from reovim_storage::paths::file_search")

    print("storage_l2_file_search_verify: OK")


if __name__ == "__main__":
    main()
