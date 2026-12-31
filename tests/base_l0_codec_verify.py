#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2g: `codec` (base64 + sha256 re-export) lives in L0 `reovim-base`."""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    base = ROOT / "crates/base/src/codec.rs"
    if not base.is_file():
        fail("crates/base/src/codec.rs missing")
    if (ROOT / "crates/core/src/codec.rs").exists():
        fail("crates/core/src/codec.rs should have moved to crates/base/src/codec.rs")
    for m in re.finditer(r"\bcrate::([a-z0-9_]+)", base.read_text()):
        if m.group(1) not in {"allocation", "sha256"}:
            fail(f"crates/base/src/codec.rs references upward module crate::{m.group(1)}")
    if "pub use reovim_base::codec;" not in ((ROOT / "crates/core/src/state.rs" if (ROOT / "crates/core/src/state.rs").exists() else ROOT / "crates/core/src/lib.rs")).read_text():
        fail("crates/core/src/lib.rs must re-export codec from reovim_base")
    print("base_l0_codec_verify: OK")


if __name__ == "__main__":
    main()
