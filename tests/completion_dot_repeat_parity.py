#!/usr/bin/env python3
"""`.` after an accepted completion repeats the whole completed text (#193).

A completion that replaces text inside a multi-codepoint character (cafe + U+0301 to cafeteria) is
recorded for `.` as <BS> plus the new text. <BS> takes the base character with it, so the recorded
text must start at the base character. Covers function, keyword and complete() completion, the keys
that accept a match, and the 'completeopt' values that change what is inserted.

Usage: completion_dot_repeat_parity.py [rvi-binary]
"""
from __future__ import annotations

import itertools
import json
import sys
from pathlib import Path

from _typed_cases import compare

ROOT = Path(__file__).resolve().parents[1]
PAIRS = [
    ("cafe\u0301", "cafeteria"), ("❤\ufe0f", "❤x"), ("🇰🇷", "🇰🇵x"), ("ae\u0301b", "ae\u0323b"),
    ("👨\u200d👩", "👨\u200d👩\u200d👧"), ("cafe", "cafe\u0301s"), ("한그", "한글날"), ("éa", "èa"),
]
SETUP = r"""
vim.cmd('func! CompleteWord(findstart, base)\nreturn a:findstart ? 0 : g:words\nendfunc')
vim.bo.completefunc = 'CompleteWord'
vim.g.words = { %s, 'zz' }
vim.keymap.set('i', '<F4>', function() vim.fn.complete(1, vim.g.words) end)
"""
CASES = [
    {"lines": ["", "", "", new + "zz"], "keys": f"i{old}{trigger}{accept}<Esc>j0.",
     "setup": SETUP % json.dumps(new, ensure_ascii=False), "opts": {"completeopt": completeopt}}
    for (old, new), trigger, accept, completeopt in itertools.product(
        PAIRS, ["<C-X><C-U>", "<F4>", "<C-N>", "<C-X><C-L>"],
        ["", "<C-Y>", "<C-N><C-Y>", "<C-E>", "<Down><CR>", "<C-N>q"],
        ["menu", "menuone,noselect", "menuone,noinsert", "menuone,longest"],
    )
]

if __name__ == "__main__":
    sys.exit(compare("completion_dot_repeat_parity",
                     sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi"), CASES))
