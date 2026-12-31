#!/usr/bin/env python3
"""Text drawn as an ASCII run is the text nvim draws character by character.

The line painter draws printable ASCII in one go also with 'list', and left of the cursor. Every way 'listchars' shows
blanks x what else can touch a character (conceal, search, match, decoration, syntax, selection, cursor line and column,
'linebreak') x 'wrap', scrolling, 'rightleft' and the cursor's place: cells, highlights and cursor must equal nvim's.

A line with matches is drawn that way between them. One match somewhere in each line made a full redraw seven times as much
work as one without matches; it has a ceiling now, as a part of nvim's work.
"""

from __future__ import annotations

import itertools
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _ui_screen import compare, report
from _work_meter import available, lua_work

WIDTH = 44
SETUP = "vim.o.termguicolors = true; vim.o.shortmess = vim.o.shortmess .. 'I'"
LUA = r"""
local source, chars, view, rl, column = unpack(...)
local api, fn = vim.api, vim.fn
vim.cmd('normal! \27')
vim.cmd('silent! only! | enew! | syntax clear | setlocal wrap& conceallevel=2 concealcursor= nolinebreak nospell')
vim.cmd('nohlsearch | setlocal nocursorline nocursorcolumn colorcolumn= nonumber nolist')
fn.clearmatches()
local ns = api.nvim_create_namespace('t')
fn.setline(1, {
  '  lead a  b   c\tfoo_bar tail   ', 'plain foo_bar, 1 (word) ~!  x', '    ', '', 'e\204\129 cafe\204\129  foo_bar\194\160n \1 z ',
  '   ' .. ('long foo_bar text  with\tblanks '):rep(5), '\tfoo_bar', 'x' .. (' '):rep(60) .. 'y  ',
})
if chars ~= '' then vim.wo.list = true; vim.wo.listchars = chars end
vim.wo.rightleft = rl
local marks = function(opts)
  for row = 0, 7 do
    local at = fn.getline(row + 1):find('foo_bar', 1, true)
    if at then api.nvim_buf_set_extmark(0, ns, row, at - 1, vim.tbl_extend('force', { end_col = at + 6 }, opts)) end
  end
end
local set = {
  plain = function() end,
  conceal = function() vim.cmd('setlocal concealcursor=nvic'); marks { conceal = '' } end,
  conceal_char = function() vim.cmd('setlocal concealcursor=n'); marks { conceal = '*', hl_group = 'DiffAdd' } end,
  conceal_off = function() marks { conceal = '' } end,
  highlight = function() marks { hl_group = 'ErrorMsg' } end,
  inline = function() marks { virt_text = { { 'in  line', 'ErrorMsg' } }, virt_text_pos = 'inline' } end,
  syntax = function() vim.cmd('setlocal concealcursor=nvic | syntax match D /foo_bar/ conceal cchar=+ | syntax match E /a  b/') end,
  match = function() vim.cmd('setlocal concealcursor=nvic'); fn.matchadd('Conceal', 'foo_bar', 10, -1, { conceal = '-' }) end,
  search = function() fn.matchadd('Search', '\\s\\+$'); vim.cmd('setlocal concealcursor=nvic'); fn.setreg('/', 'o_b'); vim.cmd('set hlsearch') end,
  overlap = function()
    fn.matchadd('Search', 'foo_bar', 5); fn.matchadd('ErrorMsg', 'o_\\|a  b\\|text', 20); fn.matchaddpos('DiffAdd', { 2, { 6, 20, 30 }, { 1, 3 } }, 1)
    fn.setreg('/', '\\a\\+'); vim.cmd('set hlsearch')
  end,
  multiline = function() fn.matchadd('Search', 'tail\\_s*plain'); fn.matchadd('DiffAdd', 'x\\n\\_s*\\n'); fn.matchadd('ErrorMsg', '\\<', 0); fn.matchadd('DiffText', '$') end,
  marks_match = function() marks { hl_group = 'ErrorMsg' }; fn.matchadd('Search', 'ar\\|text'); vim.wo.cursorline = true end,
  concealed_match = function() vim.cmd('setlocal concealcursor=n'); fn.matchadd('Conceal', 'o_b'); fn.matchadd('Search', 'fo') end,
  cursorline = function() vim.cmd('setlocal cursorline cursorcolumn') end,
  linebreak = function() vim.cmd('setlocal linebreak colorcolumn=9') end,
  visual = function() end,
}
vim.o.hlsearch = false
set[source]()
if view == 'left' then vim.wo.wrap = false; fn.winrestview { lnum = 6, col = 40, leftcol = 7 }
elseif view == 'skip' then vim.wo.smoothscroll = true; fn.winrestview { topline = 6, skipcol = WIDTH, lnum = 6, col = 80 }
elseif view == 'nowrap' then vim.wo.wrap = false end
-- The screen with the cursor on each line, then after a character is typed there.
local places = {}
for lnum = view == 'skip' and 6 or 1, 8 do
  api.nvim_win_set_cursor(0, { lnum, math.min(column, math.max(#fn.getline(lnum) - 1, 0)) })
  if source == 'visual' then vim.cmd('normal! \27v3h') end
  vim.cmd('redraw!')
  local cells, numbers, count = {}, {}, 0
  for row = 1, vim.o.lines - 2 do
    for col = 1, vim.o.columns do
      local attr = fn.screenattr(row, col)
      if not numbers[attr] then count, numbers[attr] = count + 1, count end
      cells[#cells + 1] = fn.screenstring(row, col) .. numbers[attr]
    end
  end
  places[#places + 1] = { fn.winline(), fn.wincol(), fn.sha256(table.concat(cells, ' ')) }
end
vim.cmd('normal! \27ab ')
vim.cmd('redraw')
places[#places + 1] = { fn.winline(), fn.wincol(), fn.winsaveview() }
vim.cmd('redraw!')
return places
""".replace("WIDTH", str(WIDTH))

SOURCES = ("plain conceal conceal_char conceal_off highlight inline syntax match search cursorline linebreak visual overlap multiline marks_match concealed_match").split()
CHARS = (
    "", "tab:> ,trail:-,nbsp:+", "eol:$", "space:.", "multispace:123,trail:-", "lead:l,trail:t",
    "leadmultispace:ab,space:_", "leadmultispace:xyz", "precedes:<,extends:>", "tab:<->,precedes:<,extends:>,nbsp:%,trail:~",
)
# A redraw of 58 lines of 110 characters; the most work for one, as a part of nvim's.
LINES = "local t = {} for i = 1, 100 do t[i] = ('line ' .. i .. ' the quick brown fox jumps over the lazy dog '):rep(3):sub(1, 110) end vim.api.nvim_buf_set_lines(0, 0, -1, true, t) "
REDRAWS = {
    "no match": ("", 0.21),
    "a match": ("vim.fn.matchadd('Error', 'fox')", 0.27),
    "20 matches": ("for i = 1, 20 do vim.fn.matchadd('Error', 'fox jumps') end", 0.38),
    "'hlsearch'": ("vim.fn.setreg('/', 'fox') vim.cmd('set hlsearch')", 0.27),
}


def check_work(binary: Path) -> bool:
    failed = False
    for name, (setup, most) in REDRAWS.items():
        step = "for _ = 1, 60 do vim.cmd('redraw!') end"
        theirs, ours = (min(lua_work(b, editor_env(b), LINES + setup + " vim.cmd('redraw!')", step, 120)[0] for _ in range(2)) for b in (oracle_path(), binary))
        failed |= ours > theirs * most
        print(f"{'FAIL' if ours > theirs * most else 'ok'} redraw, {name}: {ours / 6e4:.0f}k instructions, nvim {theirs / 6e4:.0f}k = {ours / theirs:.3f}x (most {most}x)")
    return failed


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    if available() and check_work(binary):
        sys.exit(1)
    matrix = [list(case) for case in itertools.product(
        SOURCES, CHARS, ("wrap", "nowrap", "left", "skip"), (False, True), (0, 11))]
    report(compare(binary, (WIDTH, 16), SETUP, LUA, matrix), len(matrix))


if __name__ == "__main__":
    main()
