#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2h: `text` + `text_unicode` live in L0 `reovim-base`.

The retired `strings.c` shims (`text/strings_retired*.rs`) need L1 state (value, mbyte, options),
so they stay in core behind a `crate::text` shim that re-exports the base module.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "crates/base/src"
CORE = ROOT / "crates/core/src"
L0_ROOTS = {"text", "text_unicode", "utf8proc", "utf8", "unicode", "grapheme", "render", "allocation", "ffi", "cstr_arg"}


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = ("text.rs", "text/case_compare.rs", "text_unicode.rs")
    for rel in moved:
        if not (BASE / rel).is_file():
            fail(f"crates/base/src/{rel} missing")
        for m in re.finditer(r"\bcrate::([a-z0-9_]+)", (BASE / rel).read_text()):
            if m.group(1) not in L0_ROOTS:
                fail(f"crates/base/src/{rel} references upward module crate::{m.group(1)}")
    for rel in ("text/case_compare.rs", "text_unicode.rs"):
        if (CORE / rel).exists():
            fail(f"crates/core/src/{rel} should have moved to crates/base/src")
    shim = (CORE / "text.rs").read_text()
    if "pub use reovim_base::text::*;" not in shim:
        fail("crates/core/src/text.rs must re-export reovim_base::text")
    if "mod strings_retired;" not in shim:
        fail("crates/core/src/text.rs must keep strings_retired (L1 user)")
    if len(shim.splitlines()) > 60:
        fail("crates/core/src/text.rs should be a thin shim")
    if "pub use reovim_base::text_unicode;" not in (CORE / "state.rs" if (CORE / "state.rs").exists() else CORE / "lib.rs").read_text():
        fail("crates/core/src/lib.rs must re-export text_unicode from reovim_base")
    print("base_l0_text_verify: OK")


if __name__ == "__main__":
    main()
