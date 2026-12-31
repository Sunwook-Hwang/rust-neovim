#!/usr/bin/env python3
"""No source line assigns to a field of `cursor()`: that function returns a copy, so the write is lost.

`window_cursor::cursor()` gives the cursor by value. `cursor().line = n` compiles and does nothing;
`set_cursor_line(n)` or `update_cursor(..)` is meant.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOST = re.compile(r"\bcursor(_pos)?\(\)\s*\.\s*(line|col|extra)\s*([-+*/%&|^]|<<|>>)?=(?![=>])")


def lost_writes(text: str) -> list[int]:
    return [text.count("\n", 0, found.start()) + 1 for found in LOST.finditer(text)]


def main() -> int:
    assert lost_writes("x;\ncursor()\n  .line = 3;") == [2] and lost_writes("cursor().col += 1") == [1]
    assert not lost_writes("cursor().line == 3 || cursor().col <= 2; (*cursor()).line = 1; |c| cursor().line >= c")
    bad = [f"{path.relative_to(ROOT)}:{line}" for path in sorted(ROOT.glob("crates/*/src/**/*.rs")) for line in lost_writes(path.read_text())]
    for place in bad:
        print(f"FAIL {place}: assigns to a copy of the cursor")
    print(f"window_cursor_write_check: {len(bad)} lost writes")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
