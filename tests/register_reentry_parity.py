#!/usr/bin/env python3
"""Registers that callbacks write while the editor reads or writes them hold what they hold in nvim."""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
vim.cmd('set noswapfile shada=')
_G.pasted = { { 'clip one', 'clip two' }, 'v' }
_G.hook = function() end
_G.copied = {}
local function copy(name) return function(lines, kind) table.insert(copied, { name, lines, kind }) end end
local function paste() hook() return pasted end
vim.g.clipboard = { name = 'fake', copy = { ['+'] = copy('+'), ['*'] = copy('*') },
  paste = { ['+'] = paste, ['*'] = paste }, cache_enabled = 0 }
local function reset()
  hook = function() end
  vim.cmd('silent! autocmd! TextYankPost')
  vim.cmd('set clipboard= cpo&')
  copied = {}
  for name in ('0123456789abz-"'):gmatch('.') do vim.fn.setreg(name, 'old ' .. name) end
  vim.fn.setreg('z', 'unnamed', 'u')
  vim.api.nvim_buf_set_lines(0, 0, -1, false,
    { 'one two  three', '\tta\tb', 'x', '\u{65e5}\u{672c} e\u{301}nd  ', '', 'last line' })
  vim.fn.cursor(1, 5)
end
local function state()
  local all = {}
  for name in ('"0123456789abz-'):gmatch('.') do
    local ok, info = pcall(vim.fn.getreginfo, name)
    table.insert(all, { name, ok and info })
  end
  return { all, copied, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos("'["), vim.fn.getpos("']"),
    vim.fn.getpos('.'), vim.fn.execute('registers'), vim.v.errmsg }
end
local setups = {
  plain = function() end,
  ['write the yanked register'] = function()
    vim.api.nvim_create_autocmd('TextYankPost', { callback = function()
      local event = vim.deepcopy(vim.v.event)
      table.insert(copied, event)
      vim.fn.setreg(event.regname == '' and '"' or event.regname, { 'from', 'callback' }, 'l')
    end })
  end,
  ['append to it'] = function()
    vim.api.nvim_create_autocmd('TextYankPost', { callback = function()
      local name = vim.v.event.regname
      if name:match('%l') then vim.fn.setreg(name:upper(), ' more') end
      vim.fn.setreg('0', '!', 'a')
    end })
  end,
  ['yank in the callback'] = function()
    vim.api.nvim_create_autocmd('TextYankPost', { callback = function() vim.cmd('silent 3yank b | 5yank') end })
  end,
  ['cpo >'] = function() vim.cmd('set cpo+=>') end,
  ['unnamedplus'] = function() vim.cmd('set clipboard=unnamedplus') end,
  ['unnamed'] = function() vim.cmd('set clipboard=unnamed') end,
  ['provider writes'] = function()
    vim.cmd('set clipboard=unnamedplus')
    hook = function() vim.fn.setreg('a', 'by the provider') vim.fn.setreg('b', { 'b', 'c' }) end
  end,
}
local commands = { 'yy', 'yiw', '"ayy', '"ayiw"Ayiw', '"ayiw"Ayy', '"ayy"Ayiw', '"ayy"Ayy"ap', 'dd', '2dd', 'diwdiw', 'x', 'cwnew<Esc>',
  '"add"Add"ap', '"_dd', 'viwp', 'viwP', 'Vp', 'viw"ap', 'yiwjviwp', '<C-v>jj$y', '<C-v>jjly"_ddP', '<C-v>jj"Ayp', 'v$y', 'y}p', 'yyP3p',
  '"+yy"+p', '"*yiw"*P', '"+p', 'viw"+p', '"ayyi<C-r>a<Esc>', 'yiwo<C-r>"<C-r><C-o>"<C-r>0<Esc>', 'dwi<C-r>-<Esc>', 'dwR<C-r>-<Esc>',
  'dd"1pu.u.', ':let @a="dd"<CR>@a@@', ':let @q=":let g:x=1\\n\\\\ + 2\\n"<CR>:registers q<CR>', 'qbxjq@b', 'qByiwq', ':<C-r>a<C-b>"<CR>',
  ':s/one/1/<CR>i<C-r>:<C-r>/<Esc>', 'ihi<Esc>".p', '"%p', '"=1+1<CR>p', '"=[1,2]<CR>P', 'gvp', 'ggyG"0P', '"ay2j"bp"ap]p', 'ylvp' }
-- A fixed order: the last pattern and insert go from one row to the next.
local names = vim.tbl_keys(setups)
table.sort(names)
for _, name in ipairs(names) do
  local setup = setups[name]
  for _, command in ipairs(commands) do
    reset()
    setup()
    vim.v.errmsg = ''
    local ok, message = pcall(keys, vim.api.nvim_replace_termcodes(command, true, true, true))
    keys('\27')
    result[name .. ': ' .. command] = vim.inspect({ ok, message, state() })
  end
end
reset()
for _, value in ipairs({ { { 'a', 'b' }, 'V' }, { { 'a', '' }, 'v' }, { { 'a', '' }, 'c' }, { { 'a', '' }, '' }, { { 'ab', 'c' }, 'b' }, { { 'a' }, 'x' },
  { { 'a' }, 'vv' }, { { 1 }, 'v' }, { {}, 'V' }, 0, 1, { 'a', 'b' }, { 'a', 'b', 'c' }, {}, { 'plain', '' } }) do
  pasted = value
  vim.v.errmsg = ''
  local got = {}
  for index, call in ipairs({ { 'getreginfo', '+' }, { 'getreg', '*' }, { 'getregtype', '+' } }) do got[index] = { pcall(vim.fn[call[1]], call[2]) } end
  result['provider ' .. vim.inspect(value)] = vim.inspect({ got, vim.v.errmsg })
end
for _, args in ipairs({ { { 'a', 'b' }, 'c', true, true }, { { 'a', 'b' }, 'l', false, false }, { { 'ab', 'c' }, 'b', true, true }, { { 'a', '' }, '', true, true },
  { { 'x\0y' }, 'c', true, true }, { { '' }, 'c', true, true }, { {}, 'c', true, true }, { { 'a', 'bc' }, 'b5', false, true }, { { 'a' }, 'zz', false, true } }) do
  reset()
  local ok, message = pcall(vim.api.nvim_put, unpack(args))
  result['nvim_put ' .. vim.inspect(args)] = vim.inspect({ ok, message, state() })
end
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle = parser.parse_args().binary, oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    failures = compare(binary, oracle, MATRIX)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
