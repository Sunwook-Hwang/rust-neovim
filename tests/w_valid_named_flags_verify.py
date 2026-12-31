#!/usr/bin/env python3
# mode: no-binary
"""Fails on a raw number used as a `win_T.w_valid` bit mask.

`w_valid` bits must use the named `reovim_base::typed_refs::w_valid::VALID_*` constants:
raw numbers already cleared VALID_CHEIGHT (0x08) where C clears VALID_VIRTCOL (0x04)
twice (#160 reset_lbr, #502 do_pending_operator).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NUM = r"!?\s*\(?\s*(?:0x[0-9a-fA-F]+|\d+)\b"
PATTERNS = [
    # helpers taking a w_valid mask
    re.compile(r"win_flags_(?:and_not|or)\([^;]*?,\s*" + NUM),
    # *flags(win) op mask
    re.compile(r"\*flags\(\w+\)\s*(?:&=|\|=|&|\|)\s*" + NUM),
    # direct w_valid field reads/writes
    re.compile(r"win::VALID\)\s*(?:&=|\|=|&|\|)\s*" + NUM),
]


def main() -> int:
    bad = []
    for path in sorted((ROOT / "crates").rglob("*.rs")):
        if "/target/" in str(path):
            continue
        for lineno, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
            if line.lstrip().startswith("//"):
                continue
            if any(p.search(line) for p in PATTERNS):
                bad.append(f"{path.relative_to(ROOT)}:{lineno}: {line.strip()[:120]}")
    if bad:
        print("w_valid_named_flags_verify: raw w_valid bit literals (use w_valid::VALID_*):")
        print("\n".join(bad))
        return 1
    print("w_valid_named_flags_verify: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
