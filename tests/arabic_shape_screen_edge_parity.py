#!/usr/bin/env python3
"""Arabic letters at the edge of a window and of the screen have the form they have in nvim (#608).

When 'columns' shrinks, windows that no longer fit hang over the right edge of the screen. rvim
gave the last visible letter the form of a line that ends there; nvim looks at the hidden one.
"""

from __future__ import annotations

import itertools
import sys
from pathlib import Path

from _ui_screen import compare, report

SETUP = """
vim.o.termguicolors, vim.o.winwidth, vim.o.winminwidth = true, 6, 3
vim.o.shortmess, vim.o.statusline = vim.o.shortmess .. 'I', '%f'
"""
LUA = r"""
local text, options, splits, columns, mark = unpack(...)
vim.cmd('silent! only! | enew!')
vim.o.columns = 80
vim.api.nvim_buf_set_lines(0, 0, -1, true, { text:rep(8), text, 'x' .. text:rep(5) })
vim.cmd('setlocal ' .. options)
if mark ~= '' then
  local virt = { virt_text = { { 'بv', 'ErrorMsg' } }, virt_text_pos = mark }
  for row = 0, 2 do vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), row, 2 * row + row % 2, virt) end
end
for _ = 1, splits do vim.cmd('vsplit') end
vim.cmd('redraw!')
vim.o.columns = columns
vim.cmd('redraw!')
"""
TEXTS = ("مرحبا ", "لالا", "بببب", "aب한ب", "بَلِ ")
OPTIONS = [
    " ".join(parts)
    for parts in itertools.product(
        ("norightleft", "rightleft"), ("wrap", "nowrap"), ("nonumber", "number")
    )
]


def main() -> None:
    marks = ("", "inline", "overlay", "right_align")
    cases = [
        list(case) for case in itertools.product(TEXTS, OPTIONS, (0, 1, 3), range(12, 22), marks)
    ]
    report(compare(Path(sys.argv[1]).resolve(), (80, 12), SETUP, LUA, cases), len(cases))


if __name__ == "__main__":
    main()
