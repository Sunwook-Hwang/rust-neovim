#!/usr/bin/env python3
# mode: static-source-check (no nvim runtime)
"""Verify R100 pure move of root `syntax.rs` (238 KB) into L6 `reovim-ui`."""

from __future__ import annotations

import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def main() -> int:
    errs: list[str] = []
    if (ROOT / "crates/core/src/syntax.rs").exists():
        errs.append("old path still exists: crates/core/src/syntax.rs")
    if not (ROOT / "crates/ui/src/syntax.rs").is_file():
        errs.append("new path missing: crates/ui/src/syntax.rs")
    if "pub mod syntax;" in (ROOT / "crates/core/src/state.rs").read_text():
        errs.append("crates/core/src/state.rs still declares `pub mod syntax;`")
    if "pub mod syntax;" not in (ROOT / "crates/ui/src/lib.rs").read_text():
        errs.append("crates/ui/src/lib.rs missing `pub mod syntax;`")
    if "syntax," not in (ROOT / "crates/core/src/lib.rs").read_text():
        errs.append("crates/core/src/lib.rs missing `syntax` re-export from reovim_ui")
    if errs:
        print("ui_l6_root_syntax_verify: FAIL")
        for e in errs:
            print(f"  {e}")
        return 1
    print("ui_l6_root_syntax_verify: OK (crates/ui/src/syntax.rs moved)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
