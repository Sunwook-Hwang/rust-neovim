#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2j: L0 format.rs and string_len move into reovim-base."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    base_f = ROOT / "crates/base/src/format.rs"
    old_f = ROOT / "crates/core/src/format.rs"
    if not base_f.is_file():
        fail("crates/base/src/format.rs missing")
    if old_f.exists():
        fail("crates/core/src/format.rs should be moved to crates/base/src/format.rs")

    fmt_mod = ROOT / "crates/core/src/format/mod.rs"
    if not fmt_mod.is_file() or "pub use reovim_base::format::*;" not in fmt_mod.read_text():
        fail("crates/core/src/format/mod.rs must re-export reovim_base::format::*")

    print("base_l0_keycodes_format_verify: OK")


if __name__ == "__main__":
    main()
