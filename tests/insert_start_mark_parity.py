#!/usr/bin/env python3
"""The '[ mark after an insert-mode deletion and a cursor key is where nvim puts it (#194).

CTRL-G k and CTRL-G j look up the column of the insert start; when a deletion left that start past
the end of the line, the lookup moves it back to the end, and '[ is set from it. Covers each
insert-mode deletion with each key that ends the insert, with and without text typed after it.

Usage: insert_start_mark_parity.py [rvi-binary]
"""
from __future__ import annotations

import itertools
import sys
from pathlib import Path

from _typed_cases import compare

ROOT = Path(__file__).resolve().parents[1]
DELETIONS = ["<C-U>", "<C-W>", "<C-W><C-W>", "<BS><BS><BS>", "<Del>", "x<C-U>", "<Left><C-U>",
             "<C-U>zz", "ab<CR><C-U><BS>", ""]
KEYS = ["<C-G>k", "<C-G>j", "<C-G><Up>", "<C-G><Down>", "<Up>", "<Down>", "<Left>", "<Right>",
        "<C-Left>", "<S-Right>", "<Home>", "<End>", "<C-Home>", "<C-End>", "<C-G>u",
        "<C-G>U<Left>", "<C-O>h", "<C-O>0"]
BUFFERS = [
    (["above", "mid", "word two", "below it"], "3GA"),
    (["가나 다라", "é e\u0301 x", "\t한글 두울", "끝"], "3GA"),
    (["a", "", "word two", ""], "3GAnew text "),
]
CASES = [
    {"lines": lines, "keys": start + deletion + key + typed + "<Esc>",
     "opts": {"backspace": "indent,eol,start"}}
    for (lines, start), deletion, key, typed in itertools.product(BUFFERS, DELETIONS, KEYS, ["", "q"])
]

if __name__ == "__main__":
    sys.exit(compare("insert_start_mark_parity",
                     sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi"), CASES))
