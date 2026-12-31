#!/usr/bin/env python3
"""A redraw of one very long line shows what nvim shows and costs the same in a line of any length.

Only the cells on the screen need work from 'cursorline', 'list', matches and the Visual area: what an
option adds to a redraw may not grow with the line. The Visual size in 'showcmd' grows with the area.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import LONG, NOISE, SHORT, compare, instructions, scaling

MATRIX = r"""
vim.o.columns, vim.o.lines = 40, 12
vim.cmd('set noswapfile shada=')
local options = {
  plain = '', cursorline = 'set cursorline', screenline = 'set cursorline cursorlineopt=screenline', list = 'set list',
  listchars = 'set list listchars=space:.,trail:-,tab:>-,extends:>,precedes:<,eol:$,multispace:ab', hlsearch = 'let @/ = "b"',
  hlsearch_all = 'let @/ = "."', hlsearch_end = 'let @/ = "; $"', hlsearch_empty = 'let @/ = "x*"', linebreak = 'set linebreak breakindent showbreak=>>',
  cursorcolumn = 'set cursorcolumn colorcolumn=7,50', conceal = 'set conceallevel=2 | call matchadd("Conceal", "b", 1, -1, {"conceal": "*"})',
  match = 'call matchadd("Error", "a.", 20) | let @/ = "b"', positions = 'call matchaddpos("Error", [[1, 3, 4], [1, 9]])', nowrap = 'set nowrap list',
}
for _, text in ipairs({ 'ab (c) d; ', 'e\u{301}b \u{65e5}\t; ', 'b\204 \127; ' }) do
  for name, option in vim.spairs(options) do
    for _, move in ipairs({ '0', '$', '0v5l', '$v3h', '0v$', '0<C-v>jl', 'V' }) do
      line(text, 60)
      vim.cmd('set all& columns=40 lines=12 noswapfile shada= smoothscroll laststatus=2 statusline=%S showcmdloc=statusline | call clearmatches()')
      vim.fn.setreg('/', '')
      vim.fn.append(1, text)
      vim.cmd(option)
      keys('<Esc>gg')
      vim.api.nvim_feedkeys(vim.keycode(move), 'ntx!', false)
      vim.cmd('redraw!')
      local seen, count, cells = {}, 0, {}
      for row = 1, 11 do
        for column = 1, 40 do
          local attribute = vim.fn.screenattr(row, column)
          if not seen[attribute] then count = count + 1 seen[attribute] = count end
          cells[#cells + 1] = vim.fn.screenstring(row, column) .. seen[attribute]
        end
      end
      local screen = table.concat(cells, ' '):gsub('[\128-\255]', function(c) return ('<%02x>'):format(c:byte()) end)
      result[('%q %s %s'):format(text:gsub('[\128-\255]', '?'), name, move)] = screen
      vim.api.nvim_feedkeys(vim.keycode('<Esc>'), 'ntx', false)
    end
  end
end
"""

LINE = "line('ab (c) d; ', count) "

# The size of the area is counted once per redraw.
COMMANDS = {
    "the size of the Visual area": LINE + "vim.api.nvim_feedkeys('v$hhh', 'ntx!', false) vim.cmd('redraw')",
}

PER_CELL = {
    "cursorline": "vim.cmd('set cursorline')",
    "list": "vim.cmd('set list')",
    "hlsearch": "vim.fn.setreg('/', 'zz\\\\|(c)')",
    "matchadd()": "vim.fn.matchadd('Error', 'd')",
    "conceal": "vim.cmd('set conceallevel=2') vim.fn.matchadd('Conceal', 'd')",
    "a Visual area": "vim.api.nvim_feedkeys('v5l', 'ntx!', false)",
}


def per_cell(binary: str) -> int:
    """Returns how many of the options add work to a redraw that grows with the line."""
    def cost(count: int, option: str) -> int:
        return instructions(binary, f"local count = {count}\n{LINE} {option} for _ = 1, 20 do vim.cmd('redraw!') end")

    failures = 0
    plain = {count: cost(count, "") for count in (SHORT, LONG)}
    for name, option in PER_CELL.items():
        short, long = (cost(count, option) - plain[count] for count in (SHORT, LONG))
        growth = long / max(short, 4 * NOISE)
        print(f"{name}: 4 times the line, {growth:.1f} times the added instructions")
        failures += growth > 2
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), 0
    if oracle:
        failures += compare(binary, oracle, MATRIX)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    if sys.platform == "darwin":
        failures += scaling(binary, COMMANDS) + per_cell(binary)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
