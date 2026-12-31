#!/usr/bin/env python3
"""Sizes of windows in nested layouts equal nvim after each split, close and equalize, and closing them all stays cheap."""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare, instructions

MATRIX = r"""
vim.cmd('set noswapfile shada=')
local seed = 7
local function pick(list) seed = (seed * 1103515245 + 12345) % 2147483648 return list[math.floor(seed / 65536) % #list + 1] end
local options = {
  '', 'set eadirection=hor', 'set eadirection=ver', 'set noequalalways', 'set winheight=12 winminheight=3', 'set winwidth=40 winminwidth=8',
  'set winminheight=0 winminwidth=0', 'set winheight=999 winwidth=999', 'set laststatus=0', 'set laststatus=3', 'set laststatus=1 showtabline=2',
  'set cmdheight=3 splitbelow splitright', 'set winbar=%f', 'set laststatus=3 winbar=x winminheight=0',
}
local steps = {
  'split', 'vsplit', 'split', 'vsplit', 'botright split', 'topleft vsplit', 'wincmd =', 'wincmd w', 'wincmd p', 'wincmd _', 'wincmd |', 'wincmd K', 'wincmd H',
  'close', 'resize 5', 'vertical resize 9', 'set winfixheight!', 'set winfixwidth!', '3wincmd w', 'horizontal wincmd =', 'vertical wincmd =', 'resize +3', 'wincmd x', 'wincmd r',
}
local function shape(node)
  if node[1] == 'leaf' then
    local info = vim.fn.getwininfo(node[2])[1]
    return ('%d+%d:%dx%d'):format(info.winrow, info.wincol, info.height, info.width)
  end
  return node[1] .. '(' .. table.concat(vim.tbl_map(shape, node[2]), ' ') .. ')'
end
for index, option in ipairs(options) do
  for round = 1, 6 do
    vim.cmd('silent! only! | set all& | set noswapfile shada= lines=60 columns=150 | setlocal winbar= | ' .. option)
    local seen = {}
    for step = 1, 45 do
      local command = pick(steps)
      vim.v.errmsg = ''
      vim.cmd('silent! ' .. command)
      seen[step] = ('%s: %s %d %s'):format(command, vim.v.errmsg, vim.fn.winnr(), shape(vim.fn.winlayout()))
    end
    while vim.fn.winnr('$') > 1 do
      vim.cmd(pick({ 'close', '1close', '$close' }))
      seen[#seen + 1] = shape(vim.fn.winlayout())
    end
    for step, text in ipairs(seen) do result[('%d %s %d step %02d'):format(index, option, round, step)] = text end
  end
end
"""

SETUP = """
vim.cmd('set lines=900 columns=900 winminheight=0 winminwidth=0')
for i = 1, {count} do vim.cmd(i % 2 == 0 and 'split' or 'vsplit') end
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), 0
    if oracle:
        failures += compare(binary, oracle, MATRIX)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    # In nvim the time to equalize the windows grows with their number times the depth of the layout.
    if sys.platform == "darwin" and binary != str(Path(oracle or "").resolve()):
        def cost(count: int) -> int:
            return instructions(binary, "for _ = 1, 40 do vim.cmd('wincmd =') end", SETUP.format(count=count))

        growth = cost(240) / cost(60)
        print(f"CTRL-W = with 4 times the windows: {growth:.1f} times the instructions")
        failures += growth > 7
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
