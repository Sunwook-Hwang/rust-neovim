#!/usr/bin/env python3
"""Text appended to a register equals nvim, and many small appends take time linear in their number."""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare, scaling

MATRIX = r"""
vim.cmd('set noswapfile shada=')
local function state() return vim.fn.getreginfo('a') end
local values = { 'x', '', 'one\ntwo', 'end\n', '\n', { 'l1', 'l2' }, { 'nul\nbyte' }, {}, { '' }, '\u{65e5}e\u{301}', 'x\204' }
local types = { '', 'c', 'l', 'b', 'b7' }
for i, first in ipairs(values) do
  for j, second in ipairs(values) do
    for _, kind in ipairs(types) do
      for _, next_kind in ipairs(types) do
        vim.fn.setreg('a', first, kind)
        local ok, message = pcall(vim.fn.setreg, 'A', second, next_kind)
        local once = state()
        vim.fn.setreg('A', 'z')
        vim.fn.setreg('a', 'y', 'a' .. kind)
        result[('setreg %d%s %d%s'):format(i, kind, j, next_kind)] = digest({ ok, message, once, state() })
      end
    end
  end
end
for _, first in ipairs({ 'x', 'one\ntwo', 'end\n' }) do
  vim.fn.setreg('a', first)
  vim.cmd([[let @A = "p\nq"]])
  vim.cmd([[let @a .= 'r']])
  vim.cmd([[let @A = @a]])
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'first word', 'second', 'third' })
  vim.fn.cursor(1, 1)
  keys('"Ayiw"Ayyqaihello<Esc>qqAx<Esc>q')
  vim.cmd('silent g/i/yank A')
  result['mixed ' .. first] = vim.inspect(state())
end
"""

COMMANDS = {
    "setreg('A')": "vim.fn.setreg('a', 'x', 'c') for _ = 1, count do vim.fn.setreg('A', 'li') end",
    "let @A": "vim.cmd('let @a = \"x\" | for i in range(' .. count .. ') | let @A = \"li\" | endfor')",
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), 0
    if oracle:
        failures += compare(binary, oracle, MATRIX)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    # nvim copies the register for each append.
    if sys.platform == "darwin" and binary != str(Path(oracle or "").resolve()):
        failures += scaling(binary, COMMANDS)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
