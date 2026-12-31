#!/usr/bin/env python3
"""The part of each line that a Visual block takes: every block operator over ragged lines, `$` blocks, and
blocks whose edge cuts a TAB, a double-width character or a composing character, with counts and dot-repeat.
Text, registers, marks and the cursor are nvim's, also after undo and redo; getregion() and getregionpos() too.

Usage: python3 tests/visual_block_span_parity.py target/release/rvi
"""
import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
local fn, cmd = vim.fn, vim.cmd
local options = 'selection virtualedit shiftwidth tabstop vartabstop expandtab shiftround linebreak breakindent showbreak nrformats list'
local names = { 'a', '"', '-', '0', '1' }
local inline = vim.api.nvim_create_namespace('block')
local function position() return { fn.getpos('.'), fn.getpos("'["), fn.getpos("']"), fn.getpos("'<"), fn.getpos("'>"), fn.winsaveview().curswant } end
local function row(name, text, setting, act)
  cmd('silent! %bwipeout!')
  for option in options:gmatch('%S+') do cmd('set ' .. option .. '&') end
  if setting ~= '' then cmd(setting) end
  for _, register in ipairs(names) do fn.setreg(register, 'old ' .. register) end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
  cmd('let &undolevels = &undolevels')
  vim.v.errmsg = ''
  fn.cursor(1, 1)
  local ok, extra = pcall(act)
  if not ok then extra = extra:gsub('^.-: ', '') end
  local registers = {}
  for _, register in ipairs(names) do registers[register] = { fn.getreg(register, 1, 1), fn.getregtype(register) } end
  local after = { lines(), registers, position(), fn.mode(1), vim.v.errmsg, extra or '' }
  cmd('silent! undo')
  local undone = { lines(), position() }
  cmd('silent! redo')
  result[name .. ' | ' .. setting] = vim.inspect { after, undone, lines(), position() }
end
local function typed(text) return function() keys(text) end end

local texts = {
  ragged = { 'abcdefghij', 'ab', '', 'abcde', '   abcdefg hi', 'x' },
  tabs = { 'a\tb\tcd', '\t\t  tail', 'ab cd\tef', '  \t x', 'abcdefghijklmno' },
  wide = { '한글 한글x', 'a한글b한글', 'ab한c\t글', 'abcdefghijk', '\t한글' },
  composing = { 'e\204\129abc e\204\129fg', ' \204\129 \204\129 xyz\204\129w', 'a \204\129\t\204\129bcdef', 'ab\204\129', '\255\128a\128bcdefg' },
  numbers = { 'a 7 b 007 0x1f', 'x-9y 12 0b11', '1', '\t8 9 10', 'zz 18446744073709551615' },
}
local blocks = { '<C-v>G', 'l<C-v>jjl', '2l<C-v>G2l', '3l<C-v>Gh', '4l<C-v>Gll', 'l<C-v>G$', '4l<C-v>3j$', 'G$<C-v>gg', '9|<C-v>G3h' }
local settings = { '', 'set virtualedit=all', 'set virtualedit=block selection=exclusive', 'set selection=exclusive', 'set selection=old',
  'set vartabstop=3,5,2 shiftwidth=0', 'set tabstop=5 shiftwidth=3 shiftround', 'set expandtab shiftwidth=3', 'set linebreak breakindent showbreak=>' }
local operators = { '>', '<lt>', '2>', '3<lt>', '>j.', 'd', 'y$p', 'yP', '"ay', 'D', 'cQR<Esc>', 'IQ<Esc>', 'AQ<Esc>', '2IQ<Esc>j0.', 'AQ\tR<Esc>u',
  'rx', 'r한', 'r<CR>', '~', 'U', 'g?', 'J', '<C-a>', '3g<C-a>', '<C-x>', 'P', 'x.', 'dj.' , 'sQ<Esc>', 'C한<Esc>', '$AQ<Esc>', 'oI-<Esc>' }
local turn = 0
for _, kind in ipairs { 'ragged', 'tabs', 'wide', 'composing', 'numbers' } do
  for _, setting in ipairs(settings) do
    for _, block in ipairs(blocks) do
      -- Each block takes a third of the operators, another third with each setting and text.
      turn = turn + 1
      for index = turn % 3 + 1, #operators, 3 do
        row(kind .. ' ' .. block .. operators[index], texts[kind], setting, typed(block .. operators[index]))
      end
    end
  end
end

-- getregion() and getregionpos()
for _, kind in ipairs { 'ragged', 'tabs', 'wide', 'composing' } do
  for _, setting in ipairs { '', 'set virtualedit=all', 'set virtualedit=block selection=exclusive' } do
    for _, type in ipairs { 'v', 'V', '\22', '\0224', '\0221' } do
      for _, ends in ipairs { { 1, 2, 0, 4, 3, 0 }, { 1, 3, 0, 5, 2, 0 }, { 2, 1, 2, 2, 1, 5 }, { 1, 2, 3, 3, 1, 1 }, { 3, 1, 0, 1, 6, 0 }, { 1, 1, 0, 1, 1, 0 }, { 1, 4, 0, 4, 99, 0 } } do
        row('region ' .. kind .. vim.inspect(type) .. table.concat(ends, ','), texts[kind], setting, function()
          local first, last = { 0, ends[1], ends[2], ends[3] }, { 0, ends[4], ends[5], ends[6] }
          local _, text = pcall(fn.getregion, first, last, { type = type })
          local _, places = pcall(fn.getregionpos, first, last, { type = type, eol = true })
          return vim.inspect { text, places }
        end)
      end
    end
  end
end

-- inline virtual text before, at and after the edges of the block
for _, command in ipairs { '2l<C-v>jll>', '2l<C-v>jll<lt>', '3l<C-v>jld', '2l<C-v>jly$p', '5l<C-v>jlrx', '2l<C-v>jlAQ<Esc>', '2l<C-v>jlIQ<Esc>' } do
  row('inline ' .. command, { 'ab\tcdefgh', 'ab  \tcdefgh', 'x' }, '', function()
    for line = 0, 1 do
      for _, col in ipairs { 1, 2, 4 } do
        vim.api.nvim_buf_set_extmark(0, inline, line, col, { virt_text = { { 'vt' } }, virt_text_pos = 'inline' })
      end
    end
    keys(command)
  end)
end

-- joins and changes over the lines that the operators share
for _, setting in ipairs { '', 'set virtualedit=all' } do
  for _, command in ipairs { 'dd', '3dd', 'cwQ<Esc>', 'ccQ<Esc>', '3ccQ<Esc>', 'dj', 'lvjd', 'd$', 'lvj$d', 'D', '"_dd', '"add', '"Add', 'J', '4J', 'gJ', '3gJ',
    'ddU', 'cc<Esc>U', '5<C-a>', '9<C-x>', '$<C-a>', 'VG<C-a>', 'VGg<C-x>', 'vj$rx', 'lvjr<CR>', 'G2dd', '"!dd' } do
    for _, kind in ipairs { 'ragged', 'tabs', 'composing', 'numbers' } do row(kind .. ' ' .. command, texts[kind], setting, typed(command)) end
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
