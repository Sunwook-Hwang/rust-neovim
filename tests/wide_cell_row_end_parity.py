#!/usr/bin/env python3
"""A double-width cell at the end of a window row is drawn as in nvim (#605).

rvim ended ("index out of bounds") when a double-width conceal character fell on the last column.
Every source of a double-width cell, 'ambiwidth' included, x its distance to the edge x 'wrap', 'rightleft' and window
layout: the cells and highlights an attached UI gets must equal nvim's.
"""

from __future__ import annotations

import itertools
import sys
from pathlib import Path

from _ui_screen import DIED, compare, draw_all, report

# Wider than the 80 columns the line buffer starts with. nvim writes the right half past the end of
# that buffer; the allocation of a width that is no multiple of four has room for it, so that
# nvim's own result is defined.
WIDTH = 85

SETUP = "vim.o.termguicolors = true; vim.o.winminwidth = 1; vim.o.shortmess = vim.o.shortmess .. 'I'"
LUA = r"""
local source, pad, wrap, rl, layout, tail, one, two = unpack(...)
local both = one .. two
local api, fn = vim.api, vim.fn
vim.cmd('normal! \27')
vim.o.ambiwidth = one == 'é' and 'double' or 'single'
vim.cmd('silent! only! | enew! | syntax clear | setlocal conceallevel=2 concealcursor=nvic')
fn.clearmatches()
local ns = api.nvim_create_namespace('t')
local text = ('x'):rep(pad) .. 'foo_bar' .. tail
fn.setline(1, { text, 'second', text })
local function mark(col, opts)
  for _, row in ipairs { 0, 2 } do api.nvim_buf_set_extmark(0, ns, row, col, opts) end
end
local wide = { { both, 'ErrorMsg' } }
local set = {
  syntax = function() vim.cmd('syntax match D /foo_bar/ conceal cchar=' .. one) end,
  conceal = function() mark(pad, { end_col = pad + 7, conceal = one }) end,
  conceal_hl = function() mark(pad, { end_col = pad + 7, conceal = one, hl_group = 'DiffAdd', hl_eol = true }) end,
  match = function() fn.matchadd('Conceal', 'foo_bar', 10, -1, { conceal = one }) end,
  inline = function() mark(pad, { virt_text = wide, virt_text_pos = 'inline' }) end,
  overlay = function() mark(pad, { virt_text = wide, virt_text_pos = 'overlay' }) end,
  eol = function() mark(pad, { virt_text = wide, virt_text_pos = 'eol' }) end,
  right = function() mark(0, { virt_text = { { both .. 'a', 'ErrorMsg' } }, virt_text_pos = 'right_align' }) end,
  win_col = function() mark(0, { virt_text = wide, virt_text_win_col = pad }) end,
  virt_lines = function() mark(0, { virt_lines = { { { ('v'):rep(pad) .. both, 'ErrorMsg' } } } }) end,
  text = function() fn.setline(1, (text:gsub('foo_bar', both))) end,
  tab = function() fn.setline(1, (text:gsub('foo_bar', '\t' .. one))); vim.cmd('setlocal list listchars=tab:<->') end,
  fold = function()
    vim.g.shown = ('f'):rep(pad) .. both
    vim.cmd('setlocal foldmethod=manual foldtext=g:shown | 1,2fold')
  end,
  column = function() vim.cmd('setlocal statuscolumn=' .. ('c'):rep(pad % 9) .. one) end,
  sign = function() mark(0, { sign_text = one }); vim.cmd('setlocal number signcolumn=yes foldcolumn=2') end,
}
if layout == 'split' then vim.cmd('rightbelow vsplit | wincmd h | vertical resize ' .. 21)
elseif type(layout) == 'number' then vim.cmd('rightbelow vsplit | wincmd h | vertical resize ' .. math.floor(layout)) end
vim.wo.wrap, vim.wo.rightleft = wrap, rl
set[source]()
-- The cells of the window, with its highlights numbered in the order they appear.
local function screen()
  vim.cmd('redraw!')
  local numbers, count, cells = {}, 0, {}
  for row = 1, 6 do
    for col = 1, vim.o.columns do
      local attr = fn.screenattr(row, col)
      if not numbers[attr] then count, numbers[attr] = count + 1, count end
      cells[#cells + 1] = fn.screenstring(row, col) .. numbers[attr]
    end
  end
  return table.concat(cells, ' ')
end
vim.cmd('2')
local shown = { fn.winwidth(0), screen() }
-- The end of line that Visual mode shows is the cell before the edge when the row is full.
vim.cmd('normal! 1GVG')
shown[3] = screen()
vim.cmd('normal! \27 1G0v$')
vim.cmd('redraw!')
return shown
"""
SOURCES = "syntax conceal conceal_hl match inline overlay eol right win_col virt_lines text tab fold column sign"
CONCEALED = ("syntax", "conceal", "conceal_hl", "match")


def cases() -> list:
    result = []
    for source, wrap, rl in itertools.product(SOURCES.split(), (True, False), (False, True)):
        for layout, width in (("full", WIDTH), ("split", 21), *((w, w) for w in range(1, 7))):
            for distance, tail in itertools.product(range(1, 7), ("", " end")):
                pad = width - distance
                # Mirroring that cell, nvim writes before the start of its line buffer.
                if pad < 0 or (rl and source in CONCEALED and distance == 1):
                    continue
                result.append([source, pad, wrap, rl, layout, tail])
    # Double-width by itself, and only with 'ambiwidth' set to "double".
    return [case + pair for pair in (["日", "本"], ["é", "§"]) for case in result]


def main() -> None:
    binary, matrix = Path(sys.argv[1]).resolve(), cases()
    # nvim has no defined result for these: they only must not end the editor.
    mirrored = [[source, 20, wrap, True, "split", "", *pair]
                for source in CONCEALED for wrap in (True, False) for pair in (("日", "本"), ("é", "§"))]
    mirrored += [[case[0], WIDTH - 1, case[2], True, "full", *case[5:]] for case in mirrored]
    assert DIED not in draw_all(binary, (WIDTH, 14), SETUP, LUA, mirrored), "rightleft"
    report(compare(binary, (WIDTH, 14), SETUP, LUA, matrix), len(matrix))


if __name__ == "__main__":
    main()
