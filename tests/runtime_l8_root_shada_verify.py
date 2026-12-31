#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Verify R100 pure move of root `shada` (shada.rs + shada/) into L8 `reovim-runtime`."""

from __future__ import annotations

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

MOVED = [
    ("crates/core/src/shada.rs", "crates/runtime/src/shada.rs"),
    ("crates/core/src/shada/emit.rs", "crates/runtime/src/shada/emit.rs"),
    ("crates/core/src/shada/history.rs", "crates/runtime/src/shada/history.rs"),
    ("crates/core/src/shada/merge.rs", "crates/runtime/src/shada/merge.rs"),
    ("crates/core/src/shada/pack.rs", "crates/runtime/src/shada/pack.rs"),
    ("crates/core/src/shada/parse.rs", "crates/runtime/src/shada/parse.rs"),
    ("crates/core/src/shada/restore.rs", "crates/runtime/src/shada/restore.rs"),
    ("crates/core/src/shada/retired.rs", "crates/runtime/src/shada/retired.rs"),
    ("crates/core/src/shada/snapshots.rs", "crates/runtime/src/shada/snapshots.rs"),
    ("crates/core/src/shada/write_file.rs", "crates/runtime/src/shada/write_file.rs"),
]


def main() -> int:
    errs: list[str] = []
    for old, new in MOVED:
        if (ROOT / old).exists():
            errs.append(f"old path still exists: {old}")
        if not (ROOT / new).is_file():
            errs.append(f"new path missing: {new}")
    state = (ROOT / "crates/core/src/state.rs").read_text()
    if "pub mod shada;" in state:
        errs.append("crates/core/src/state.rs still declares `pub mod shada;`")
    rt_lib = (ROOT / "crates/runtime/src/lib.rs").read_text()
    if "pub mod shada;" not in rt_lib:
        errs.append("crates/runtime/src/lib.rs missing `pub mod shada;`")
    core_lib = (ROOT / "crates/core/src/lib.rs").read_text()
    if "shada" not in core_lib:
        errs.append("crates/core/src/lib.rs missing `shada` re-export from reovim_runtime")
    if errs:
        print("runtime_l8_root_shada_verify: FAIL")
        for e in errs:
            print(f"  {e}")
        return 1
    print(f"runtime_l8_root_shada_verify: OK ({len(MOVED)} files in crates/runtime/src/shada*)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
