#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4d: L2 diff/engine.rs moves into reovim-storage."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    dst = ROOT / "crates/storage/src/diff_engine.rs"
    old = ROOT / "crates/core/src/diff/engine.rs"
    old_display = ROOT / "crates/display/src/diff/engine.rs"
    if not dst.is_file():
        fail("crates/storage/src/diff_engine.rs missing")
    if old.exists() or old_display.exists():
        fail("diff/engine.rs should be moved to crates/storage/src/diff_engine.rs")

    if "pub mod diff_engine;" not in (ROOT / "crates/storage/src/lib.rs").read_text():
        fail("crates/storage/src/lib.rs must export pub mod diff_engine")
    # The crate split (#1333) moved diff.rs from reovim-core to reovim-display.
    if "use reovim_storage::diff_engine as engine;" not in (ROOT / "crates/display/src/diff.rs").read_text():
        fail("crates/display/src/diff.rs must re-export reovim_storage::diff_engine as engine")

    print("storage_l2_diff_engine_verify: OK")


if __name__ == "__main__":
    main()
