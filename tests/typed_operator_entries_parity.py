#!/usr/bin/env python3
"""The paths that hand an operator its arguments: g CTRL-G and wordcount() in every mode, `J`/`gJ` with
comment leaders, `zf` with fold markers, the Ex commands that build an operator (:delete, :yank, :>,
:<, :join, :normal over a range), 'operatorfunc' and TextYankPost that change the buffer, a block
shift that splits a TAB or a wide character. Text, registers, marks, messages and errors are nvim's.

Usage: python3 tests/typed_operator_entries_parity.py target/release/rvi
"""
import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
local fn, cmd = vim.fn, vim.cmd
local options = 'selection virtualedit fileformat binary endofline bomb formatoptions comments commentstring ' ..
  'foldmethod foldmarker joinspaces cpoptions shiftwidth tabstop vartabstop expandtab shiftround operatorfunc report'
local function reset(text, setting)
  cmd('silent! %bwipeout!')
  for name in options:gmatch('%S+') do cmd('set ' .. name .. '&') end
  if setting ~= '' then cmd(setting) end
  for _, name in ipairs { 'a', 'b', '"', '-', '0', '1' } do fn.setreg(name, 'old ' .. name) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
  vim.v.errmsg = ''
  fn.cursor(1, 1)
end
local function state(extra)
  local registers = {}
  for _, name in ipairs { 'a', 'b', '"', '-', '0', '1' } do
    registers[name] = { fn.getreg(name, 1, 1), fn.getregtype(name) }
  end
  local folds = {}
  for row = 1, fn.line('$') do folds[row] = { fn.foldlevel(row), fn.foldclosed(row) } end
  return vim.inspect { lines(), registers, folds, fn.getpos('.'), fn.getpos("'["), fn.getpos("']"), fn.mode(1),
    vim.v.errmsg:gsub('%S*/script.lua', 'script.lua'), extra or '' }
end
local function row(name, text, setting, act)
  reset(text, setting)
  local ok, extra = pcall(act)
  if not ok then extra = extra:gsub('^.-: ', '') end
  local after = state(extra)
  cmd('silent! undo')
  result[name .. ' | ' .. setting] = { after, vim.inspect(lines()) }
end
local function typed(text) return function() keys(text) end end
local function ex(text) return function() return fn.execute(text) end end

-- g CTRL-G and wordcount()
local texts = {
  plain = { 'one two  three', '', '\tfour five', 'x' },
  wide = { 'aä 한글 ßx', 'e\204\129 E\204\129\tb', '\255 \128z', '한' },
  empty = { '' },
}
local places = { '', '$', 'G$', 'jl', 'ggv', 'vG$', 'vjl', 'G$vgg', 'V', 'VG', '<C-v>', 'l<C-v>jll', 'l<C-v>G$', 'jl<C-v>k3l' }
local counted = { '', 'set selection=exclusive', 'set virtualedit=all', 'set fileformat=dos', 'set binary noendofline', 'set bomb' }
for name, text in pairs(texts) do
  for _, setting in ipairs(counted) do
    for _, place in ipairs(places) do
      row('count ' .. name .. ' ' .. place, text, setting, function()
        _G.seen = {}
        keys(place .. "<Cmd>lua seen[1] = vim.fn.wordcount()<CR><Cmd>let g:shown = execute('normal! g<C-v><C-g>')<CR>")
        return { _G.seen, vim.g.shown }
      end)
    end
  end
end
row('count past the end', texts.plain, 'set virtualedit=all', function()
  keys('$5l')
  return { fn.wordcount(), fn.execute('normal! g\7') }
end)

-- J and gJ
local comments = {
  slash = { '  // one', '  // two', '\t//three', '// ', '  four' },
  star = { '/* one', ' * two', ' */', 'code(); // tail', '// more', '' },
  wide = { '한글', '한글', 'ab', 'é', ') x', 'end.', 'Next', 'end  ', '  last' },
}
for name, text in pairs(comments) do
  for _, setting in ipairs { '', 'set formatoptions+=j', 'set formatoptions-=j', 'set formatoptions=Mj', 'set formatoptions=Bj',
    'set formatoptions=MBj', 'set joinspaces', 'set comments=://,b:# formatoptions=j' } do
    for _, command in ipairs { 'J', '3J', 'gJ', '4gJ', 'VGJ', 'VGgJ', 'vjgJ', 'jJ', 'J.', '99J', 'GJ' } do
      row('join ' .. name .. ' ' .. command, text, setting, typed(command))
    end
    for _, command in ipairs { '%join', '%join!', '2join 3', '1,3join' } do
      row('join ' .. name .. ' :' .. command, text, setting, ex(command))
    end
  end
end

-- zf with markers
local folded = { 'one', 'two  ', '/* three */', '', 'five', 'six' }
for _, setting in ipairs { 'set foldmethod=marker', 'set foldmethod=marker commentstring=/*%s*/', 'set foldmethod=marker commentstring=//\\ %s',
  'set foldmethod=marker commentstring=', 'set foldmethod=marker foldmarker=<<,>>', 'set foldmethod=manual', 'set foldmethod=indent' } do
  for _, command in ipairs { 'zfj', 'jzf2j', 'VGzf', '3zF', 'zfjzd', 'zfGjzfjzE', 'zfjzD', 'jvjzf' } do
    row('fold ' .. command, folded, setting, typed(command))
  end
  row('fold :2,4fold', folded, setting, ex('2,4fold'))
end
row('fold unmodifiable', folded, 'set foldmethod=marker', function() vim.bo.modifiable = false keys('zfj') vim.bo.modifiable = true end)

-- the Ex commands
local shifted = { 'one', '\ttwo', '    three', '', '  \t한 four', 'five', 'six' }
for _, setting in ipairs { '', 'set shiftwidth=3 expandtab', 'set shiftwidth=4 shiftround', 'set tabstop=4 shiftwidth=0', 'set report=0' } do
  for _, command in ipairs { 'delete', '2delete', 'delete a', 'delete A', 'delete _ 2', '2,3delete a 3', '%delete', '6delete b 9', 'delete 0',
    'delete a 0', 'yank', '2,4yank a', 'yank A 2', '3yank b 99', '%yank', '>', '%>', '2>>>', '> 3', '2,3> 2', '<lt>', '%<', '2,5<<', '< 2',
    '%>|%<', '> 0', '9delete', '3,2>', 'normal! x', '2,4normal! Ax', '%normal! dd', '%normal! 2x.', '3,5normal! >>', '%normal! J',
    '2,3normal! \"add', 'g/./normal! gUU', 'global/i/delete A', 'yank a | put a | 2delete | put! -' } do
    row('ex ' .. command, shifted, setting, ex((command:gsub('<lt>', '<'))))
  end
end

-- 'operatorfunc'
_G.Calls = {}
local handlers = {
  delete_all = function(kind) Calls[#Calls + 1] = kind cmd('silent %delete _') end,
  append = function(kind) Calls[#Calls + 1] = { kind, fn.getpos("'["), fn.getpos("']") } fn.append(0, 'new') end,
  itself = function(kind) Calls[#Calls + 1] = kind _G.Handler = _G.Second cmd('set operatorfunc=v:lua.Second') end,
  clear = function(kind) Calls[#Calls + 1] = kind vim.o.operatorfunc = '' end,
  wipe = function(kind) Calls[#Calls + 1] = kind cmd('enew!') end,
  fail = function() error('no') end,
}
function _G.Second(kind) Calls[#Calls + 1] = 'second ' .. kind end
for name, handler in pairs(handlers) do
  for _, command in ipairs { 'g@l', 'g@j', 'jg@w.', 'vjg@', 'l<C-v>jlg@', 'Vjg@j.', '2g@@', 'g@Gg@l' } do
    row('operatorfunc ' .. name .. ' ' .. command, shifted, '', function()
      _G.Calls, _G.Handler = {}, handler
      vim.o.operatorfunc = 'v:lua.Handler'
      pcall(keys, command)
      return Calls
    end)
  end
end

-- a yank listener that changes the text under the operator
for _, body in ipairs { '%delete _', '$delete _', 'call append(0, \"up\")', 'enew!' } do
  for _, command in ipairs { 'dd', '3dd', 'dw', 'yy', 'cwX<Esc>', '<C-v>jld', 'vjd', 'Vjc' } do
    row('TextYankPost ' .. body .. ' ' .. command, shifted, '', function()
      cmd('autocmd TextYankPost * ++once ++nested silent! ' .. body)
      pcall(keys, command)
      cmd('autocmd! TextYankPost')
    end)
  end
end

-- block shifts that split a character, `r` and block changes past the line
local block = { 'a\tb한c\td', '한글\tx', 'ab', '\t\t  tail', 'e\204\129  \204\129 z' }
for _, setting in ipairs { '', 'set vartabstop=3,5,2', 'set tabstop=4 shiftwidth=3', 'set expandtab shiftwidth=2', 'set virtualedit=all',
  'set virtualedit=block selection=exclusive' } do
  for _, command in ipairs { 'l<C-v>G>', 'l<C-v>G<', '2l<C-v>G2>', '2l<C-v>4j3<lt>', '4l<C-v>jlrx', '$3lrx', '$2l3rx', 'l<C-v>G$AX<Esc>', '2l<C-v>GIX<Esc>',
    'l<C-v>jlcQ<Esc>', 'l<C-v>G$d', '3l<C-v>2jyP', 'l<C-v>G<lt>.', '2l<C-v>3jr한', 'l<C-v>G~' } do
    row('block ' .. command, block, setting, typed(command))
  end
end
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle = parser.parse_args().binary, oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    failures = compare(binary, str(oracle), MATRIX)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
