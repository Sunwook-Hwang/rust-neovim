#!/usr/bin/env python3
"""Menus with many items: names resolve as in nvim, and adding an item does not compare its text with each other item."""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import NOISE, compare, instructions

MATRIX = r"""
vim.cmd('set noswapfile shada= langmenu=none')
vim.cmd('silent! aunmenu *')
vim.cmd([[menutranslate Edit &Bearbeiten]])
vim.cmd([[menutranslate Copy<Tab>y K&opieren<Tab>y]])
local commands = {
  'menu File.Open<Tab>:e :edit<CR>', 'menu &File.&Save :w<CR>', 'nmenu File.Open :again<CR>', 'menu 5.10 First.Item x', 'imenu File.Sa&ve y',
  'menu Edit.Copy<Tab>y yy', 'menu Edit.Paste p', 'nmenu Bearbeiten.Kopieren n', 'menu Edit.Copy<Tab>other z', 'menu File.Open.Sub bad', 'menu File bad', 'menu .x bad',
  [[menu A\.b.C\ d cd]], [[menu A\.b.C\ d<Tab>k ce]], 'menu Tab.<Tab>only t', 'menu Tab.-1- <Nop>', 'menu Tab.-1-.x bad', 'menu ]Hidden.Item h', 'menu PopUp.One 1',
  'menu Ünï.日本 u', 'menu Ünï.e\u{301} v', 'menu disable File.Open', 'menu disable *.Item', 'nmenu enable File.Save', 'menu disable Edit.Kopieren', 'menu disable None.x',
  'nunmenu File.Open', 'unmenu Edit.Copy', 'unmenu File.None', 'unmenu Tab.-1-', 'iunmenu File.Save', 'emenu File.Save', 'emenu None.x',
}
local paths = { '', 'File', '&File', 'File.Open', 'File.&Open', 'File.Open\tq', 'Edit', 'Bearbeiten', 'Edit.Copy', 'Edit.Kopieren', 'Bearbeiten.K&opieren', [[A\.b.C\ d]], 'Tab', 'Ünï.日本', ']Hidden', 'None', 'File.None' }
for index, command in ipairs(commands) do
  vim.v.errmsg = ''
  vim.cmd('silent! ' .. command)
  local state = { vim.v.errmsg, vim.fn.execute('menu', 'silent!'), vim.fn.menu_get('', 'a'), vim.fn.getcompletion('menu File.', 'cmdline'), vim.fn.getcompletion('', 'menu') }
  for _, path in ipairs(paths) do
    state[#state + 1] = vim.fn.menu_info(path, 'n')
    state[#state + 1] = vim.fn.execute('nmenu ' .. path, 'silent!')
  end
  result[('%d %s'):format(index, command)] = vim.inspect(state)
end
for i = 1, 300 do vim.cmd(('nmenu %d.%d Many.Item%d :%d<CR>'):format(500, i * 7 % 40, i % 250, i)) end
for i = 1, 300, 3 do vim.cmd(('silent! nunmenu Many.Item%d'):format(i)) end
result.many = vim.inspect({ vim.fn.menu_get('Many'), vim.fn.menu_info('Many'), vim.fn.execute('nmenu Many') })
"""

ITEMS = 4000


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle, failures = parser.parse_args().binary, oracle_path(), 0
    if oracle:
        failures += compare(binary, oracle, MATRIX)
    else:
        print("SKIP: no nvim 0.12.6 to compare with")
    # nvim compares the text of all items.
    if sys.platform == "darwin" and binary != str(Path(oracle or "").resolve()):
        one, spread = (instructions(binary, f"for i = 1, {ITEMS} do vim.cmd('nmenu Top' .. i % {menus} .. '.Item' .. i .. ' x') end")
                       for menus in (1, 50))
        print(f"{ITEMS} items in one menu instead of 50: {one / max(spread, NOISE):.1f} times the instructions")
        failures += one > 8 * max(spread, NOISE)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
