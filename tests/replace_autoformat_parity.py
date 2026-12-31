#!/usr/bin/env python3
"""Replace and Virtual Replace mode with automatic formatting leave nvim's text, and stay alive (#195).

In Virtual Replace mode auto-format joins the last lines and moves on to a line that is gone; the
cursor column then belongs to no text. nvim reports E322 and goes on, rvim aborted on that column.
Covers every 'formatoptions' group, 'textwidth' and 'wrapmargin', deletions that restore the replaced
text, multi-codepoint and double-width characters, tabs and 'virtualedit'.

Usage: replace_autoformat_parity.py [rvi-binary]
"""
from __future__ import annotations

import itertools
import sys
from pathlib import Path

from _typed_cases import compare

ROOT = Path(__file__).resolve().parents[1]
TEXTS = [
    ["한글", "한글 "],
    ["한글 가나", "한글 다라", "마바 사"],
    ["cafe\u0301 e\u0301a", "e\u0301e\u0301 bb "],
    ["👨\u200d👩\u200d👧 🇰🇷", "👍🏽 a "],
    ["a\tb c", "\td e "],
    ["  1. 한글 가", "     나다 라 "],
]
# The last line is gone after the join. nvim restores bytes from past the end of its own buffer when
# <BS> deletes there, so these cases only type.
GONE_LINE = [
    {"lines": text, "cursor": [len(text), len(text[-1].encode()) - 1], "keys": keys,
     "opts": {"formatoptions": "tcqa", "textwidth": width}}
    for text, keys, width in itertools.product(TEXTS, ["gRend.<Esc>", "gR가 나 다<Esc>"], [6, 12])
]
# Each error of a missing line makes the editor wait, so Virtual Replace mode gets every 5th case.
CASES = GONE_LINE + [
    {"lines": text, "keys": start + typed + "<Esc>",
     "opts": {"formatoptions": flags, "backspace": "indent,eol,start", **limit, **extra}}
    for start, step in [("gR", 5), ("R", 1)]
    for text, typed, flags, limit, extra in itertools.islice(itertools.product(
        TEXTS,
        ["한 글 e\u0301 <C-W>x<C-U>z", "ab 가나 다<BS><BS><BS><BS>", "🇰🇷 1. a<CR>바"],
        ["tcqa", "taw", "tan2", "tmMa", "tl]B1"],
        [{"textwidth": 6}, {"textwidth": 12}, {"wrapmargin": 74}],
        [{}, {"virtualedit": "all"}],
    ), 0, None, step)
]

if __name__ == "__main__":
    sys.exit(compare("replace_autoformat_parity",
                     sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi"), CASES))
