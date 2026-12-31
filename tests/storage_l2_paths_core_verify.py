#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4k: 9 paths/*.rs modules (~69 KB) move into L2 reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent

MODULES = (
    "compare",
    "expand",
    "generate",
    "identity",
    "resolve",
    "search",
    "tree",
    "unique",
    "wildcard",
)


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    for name in MODULES:
        old_f = ROOT / f"crates/core/src/paths/{name}.rs"
        new_f = ROOT / f"crates/storage/src/paths/{name}.rs"
        if old_f.exists():
            fail(f"{old_f.relative_to(ROOT)} must be moved to {new_f.relative_to(ROOT)}")
        if not new_f.is_file():
            fail(f"{new_f.relative_to(ROOT)} missing")

    storage_lib = (ROOT / "crates/storage/src/lib.rs").read_text()
    if "pub mod paths;" not in storage_lib:
        fail("crates/storage/src/lib.rs missing pub mod paths;")

    paths_mod = (ROOT / "crates/core/src/paths/mod.rs").read_text()
    if "reovim_storage::paths" not in paths_mod:
        fail("crates/core/src/paths/mod.rs must re-export from reovim_storage::paths")

    print("storage_l2_paths_core_verify: OK")


if __name__ == "__main__":
    main()
