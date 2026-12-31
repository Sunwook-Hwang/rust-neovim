#!/usr/bin/env python3
"""Decorations that start left of the first shown column are drawn as in nvim (#607).

In a 'nowrap' window scrolled to the right rvim drew no extmark highlight that starts before the
window's edge, except in the cursor line. Seeded random screens: lines with tabs, double-width and
composing characters, one to four marks of every kind, 'leftcol' and 'skipcol' of every size.
"""

from __future__ import annotations

import random
import sys
from pathlib import Path

from _ui_screen import compare, report

SCREENS = 1500
SETUP = r"""
vim.o.termguicolors = true
vim.o.shortmess = vim.o.shortmess .. 'I'
vim.o.smoothscroll = true
vim.o.wrap = false
vim.o.statusline = '%f'
for i = 1, 4 do vim.api.nvim_set_hl(0, 'T' .. i, { fg = i * 0x203040, bg = i * 0x102030, underline = i == 4 }) end
"""
LUA = r"""
local case = ...
local api = vim.api
vim.cmd('diffoff! | silent! only! | enew! | setlocal ' .. case.options)
api.nvim_buf_set_lines(0, 0, -1, true, case.lines)
local ns = api.nvim_create_namespace('t')
api.nvim_buf_clear_namespace(0, ns, 0, -1)
for _, mark in ipairs(case.marks) do api.nvim_buf_set_extmark(0, ns, mark[1], mark[2], mark[3]) end
if case.fold then vim.cmd('setlocal foldmethod=manual | 3,4fold') end
if case.diff then
  vim.cmd('diffthis | rightbelow vnew | setlocal foldcolumn=0')
  api.nvim_buf_set_lines(0, 0, -1, true, case.other)
  -- The other window would follow when the editor is idle.
  vim.cmd('diffthis | windo setlocal noscrollbind foldcolumn=0 nofoldenable | 1wincmd w')
end
api.nvim_win_set_cursor(0, { 1, 34 })
vim.fn.winrestview(case.view)
vim.cmd('redraw!')
local view = vim.fn.winsaveview()
return { view.leftcol, view.skipcol }
"""
PIECES = ["a", "b", "x", " ", "\t", "한", "日", "é", "e\u0301", "กำ", "_", "."]


def line(rnd: random.Random) -> str:
    if rnd.random() < 0.4:
        return "highlighted text x" * rnd.randint(0, 3)
    return "".join(rnd.choice(PIECES) for _ in range(rnd.randint(0, 40)))


def column(rnd: random.Random, text: str) -> int:
    return len(text[: rnd.randint(0, len(text))].encode())


def mark(rnd: random.Random, lines: list[str]) -> list:
    row = rnd.randrange(len(lines))
    start = column(rnd, lines[row])
    options: dict = {"priority": rnd.choice([10, 100, 4096]), "strict": False}
    kind = rnd.choice(["range"] * 5 + ["many"] * 2 + ["conceal", "line", "virtual", "virtual"])
    if kind == "virtual":
        options["virt_text"] = [["v日t", "T3"], ["w", "T1"]]
        options["virt_text_pos"] = rnd.choice(["inline", "overlay", "eol", "right_align"])
        inline = options["virt_text_pos"] == "inline"
        options["hl_mode"] = rnd.choice(["replace", "combine", "combine" if inline else "blend"])
        options["virt_text_hide"] = rnd.random() < 0.5
        return [row, start, options]
    if kind == "line":
        return [row, start, {"line_hl_group": "T2", **options}]
    last = min(row + rnd.randint(1, 2), len(lines) - 1) if kind == "many" else row
    ends = sorted([start, column(rnd, lines[last])]) if last == row else [start, column(rnd, lines[last])]
    options.update(end_row=last, end_col=ends[1], hl_group=f"T{rnd.randint(1, 4)}")
    options.update(hl_eol=rnd.random() < 0.3, end_right_gravity=rnd.random() < 0.3)
    if kind == "conceal":
        options["conceal"] = rnd.choice(["", "c"])
    return [row, ends[0], options]


def case(seed: int) -> dict:
    rnd = random.Random(seed)
    lines = ["the cursor is in this long line, and the others are not"] + [line(rnd) for _ in range(5)]
    flag = lambda name, chance: name if rnd.random() < chance else "no" + name
    wrap = rnd.random() < 0.2
    options = [
        "wrap" if wrap else "nowrap",
        flag("rightleft", 0.1),
        flag("list", 0.1),
        flag("number", 0.2),
        flag("cursorline", 0.1),
        f"conceallevel={rnd.choice([0, 0, 2, 3])}",
        f"sidescrolloff={rnd.choice([0, 0, 3])}",
        f"colorcolumn={rnd.choice(['', '', '12'])}",
    ]
    view = {"topline": 2, "skipcol": rnd.randint(1, 20)} if wrap else {"leftcol": rnd.randint(0, 24)}
    if wrap:
        view["lnum"] = 4
        lines[1] = lines[1] * 3
    diff = rnd.random() < 0.15
    return {
        "lines": lines,
        "other": [text[: rnd.randint(0, len(text))] + "z" for text in lines],
        "marks": [mark(rnd, lines) for _ in range(rnd.choice([1, 1, 2, 3, 4, 8]))],
        "options": " ".join(options),
        "view": view,
        "fold": not diff and rnd.random() < 0.1,
        "diff": diff,
    }


def main() -> None:
    binary, cases = Path(sys.argv[1]).resolve(), [case(seed) for seed in range(SCREENS)]
    report(compare(binary, (41, 12), SETUP, LUA, cases), len(cases))


if __name__ == "__main__":
    main()
