#!/usr/bin/env python3
"""Code of the user that runs while a window is drawn, and that changes what the redraw highlights.

A decoration provider, 'statuscolumn', 'foldexpr', 'foldtext', a status line or a window bar takes a
match away or adds one, sets the last pattern, counts its matches, sets a highlight group, a list or
a spell option, a sign, an extmark, a diagnostic or the syntax. What the redraw looked up before that
code ran does not hold behind it; the pattern of 'hlsearch' does, all windows of a redraw show the one
that it began with. The characters and the attributes of every cell are those of nvim, directly after
that redraw and after the next one.

A run takes a sample and the rows of ALWAYS; `--part 0/1` takes all 440 thousand cases, `--only`
those with this text in their name. The text of the screen for other changes is in
change_while_drawing_parity.py.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

# Rows that were wrong once.
ALWAYS = [
    "matches | on_range | del 12 | third | redraw!",
    "matches | statuscolumn | clear | line 5 | redraw!",
    "matches | on_line | add | third | redraw!",
    "positions | on_range | set one | each | redraw!",
    "positions | statuscolumn | del 12 | first | redraw!",
    "positions | foldtext | set one | first | redraw!",
    "one | statuscolumn | set back | line 5 | redraw!",
    "one | on_line | clear | line 5 | redraw!",
    "syntax | statuscolumn | del 13 | each | redraw!",
    "syntax | foldtext | again | each | redraw!",
    "spell | statuscolumn | spc | each | redraw",
    "spell | statuscolumn | spl | each | redraw!",
    "spell | statuscolumn | spo | line 5 | redraw!",
    "numbers | conceal | diag signs | first | redraw!",
    "numbers | conceal | diag signs | each | redraw!",
    "auto signs | conceal | diag signs | each | redraw!",
    "auto signs | conceal | diag signs | line 5 | redraw!",
    "one | statuscolumn | search count | each | redraw!",
    "hls | on_line | @/ count | third | redraw!",
    "hls | foldtext | :s count | first | redraw!",
    "hls counted | on_win | sethls count | each | redraw",
    "hls counted | on_range | @/ n | third | redraw!",
    "hls counted | statuscolumn | incsearch | each | redraw!",
    "hls ic | on_range | @/ count | third | redraw!",
    "hls two | on_line | :s count | each | redraw!",
    "hls dot | on_line | sethls count | line 5 | redraw!",
    "hls multi | statuscolumn | :s count | third | redraw",
]
# nvim goes on to read the columns of 'colorcolumn' that the change has freed, and marks that it walks
# over when they are set again.
FREED = re.compile(r"^cul \| (on_line|on_range|statuscolumn|foldexpr|foldtext) \| (cc|cc none|cc rel|tw) \| "
    r"| \| (conceal|statuscolumn) \| (mark virt_lines|mark above|diag lines)| \| statuscolumn \| mark inline")

SCRIPT = r"""
local fn, api, cmd = vim.fn, vim.api, vim.cmd
local START = tonumber(vim.env.START or 0)
local F = assert(io.open(vim.env.OUT, 'a')) F:setvbuf('line')
local part, parts = tonumber(vim.env.PART), tonumber(vim.env.PARTS)
local always = {}
for name in (vim.env.ALWAYS or ''):gmatch('[^\n]+') do always[name] = true end
local function show(v) return fn.strtrans((vim.inspect(v, { newline = ' ', indent = '' }):gsub('0x%x+', 'PTR'))) end
local ns, ms = api.nvim_create_namespace('p'), api.nvim_create_namespace('m')
ds = api.nvim_create_namespace('d')
local fired, hook, when, change, main, busy, log = 0, nil, nil, nil, nil, false, {}
function _G.Diag(...)
  local list = {}
  for i, line in ipairs({ ... }) do list[i] = { lnum = line, col = 0, end_col = 4, severity = i, message = 'bad' } end
  vim.diagnostic.set(ds, api.nvim_win_get_buf(main), list)
end
function _G.Hit(name, line)
  if name ~= hook or busy then return end
  fired = fired + 1
  if when == 'first' and fired > 1 or when == 'line 5' and line ~= 5 or when == 'third' and fired ~= 3 or fired > 200 then return end
  busy = true
  local ok, err = pcall(change)
  busy = false
  if not ok and #log < 3 then log[#log + 1] = (tostring(err):match('E%d+.*') or tostring(err):gsub('^.-lua:%d+: ', '')):sub(1, 90) end
end
-- Counts all matches of the last pattern in the window: the editor may keep the list of them.
function _G.Count() api.nvim_win_call(main, function() fn.searchcount({ recompute = 1, maxcount = 0 }) end) end
function _G.Expr(name, value) _G.Hit(name, vim.v.lnum) return value end
-- Each case has only the callback that it uses: how a window without the others is drawn is part of it.
local callbacks = {
  on_start = function() Hit('on_start') end, on_buf = function() Hit('on_buf') end,
  on_win = function() Hit('on_win') end,
  on_line = function(_, _, _, row) Hit('on_line', row + 1) end,
  on_range = function(_, _, _, row) Hit('on_range', row + 1) end,
  on_end = function() Hit('on_end') end,
  conceal = function(_, _, _, row) Hit('conceal', row + 1) end,
  spell_nav = function() Hit('spell_nav') end, hl_def = function() Hit('hl_def') end,
}
local text = { 'line 1', ('LONG_LINE_WRAPS_ '):rep(6), 'line 3 mispeled', '\tline 4 (x', 'line 5', ('한글'):rep(20), 'line 7', '', 'line 9 http', 'line 10)' }
for i = 11, 40 do text[i] = i % 6 == 0 and ('word' .. i .. ' '):rep(12) or ('  '):rep(i % 3) .. 'line ' .. i end
local hooks = { 'on_start', 'on_buf', 'on_win', 'on_line', 'on_range', 'on_end', 'conceal', 'spell_nav', 'hl_def', 'statuscolumn', 'foldexpr', 'foldtext', 'statusline', 'winbar', 'tabline', 'ruler' }
local function setl(name, value) return function() api.nvim_set_option_value(name, value, { win = main, scope = 'local' }) end end
local function setb(name, value) return function() api.nvim_set_option_value(name, value, { buf = api.nvim_win_get_buf(main) }) end end
local function inwin(c) return function() api.nvim_win_call(main, function() cmd(c) end) end end
local function mark(row, opts) return function() api.nvim_buf_set_extmark(api.nvim_win_get_buf(main), ms, row, 0, vim.tbl_extend('force', { id = 7 }, opts)) end end
local function m(c) return inwin('call ' .. c) end
local changes = {
  { 'none', function() end }, { 'clear', m 'clearmatches()' }, { 'del 11', m 'matchdelete(11)' }, { 'del 12', m 'matchdelete(12)' }, { 'del 13', m 'matchdelete(13)' }, { 'del 14', m 'matchdelete(14)' }, { 'del 11 12', function() m 'matchdelete(11)'() m 'matchdelete(12)'() end },
  { 'add', m 'matchadd("DiffAdd", "e")' }, { 'add low', m 'matchadd("DiffAdd", "e", -5)' }, { 'add zero', m 'matchadd("DiffAdd", "e", 0)' }, { 'add multi', m 'matchadd("DiffAdd", "e \\\\d\\\\+\\\\nl", 20)' }, { 'add pos', m 'matchaddpos("DiffAdd", [2, [5, 2, 3], [9, 1, 2], [2, 4, 2]])' }, { 'add pos low', m 'matchaddpos("DiffAdd", [5, [2, 9, 3]], -1)' }, { 'add conceal', m 'matchadd("Conceal", "i", 30, -1, {"conceal": "+"})' }, { 'add conceal pos', m 'matchaddpos("Conceal", [[2, 1, 2], [5, 2, 3], [9, 1, 2]], 30, -1, {"conceal": "+"})' }, { 'add bad', m 'matchadd("DiffAdd", "\\\\(")' },
  { 'set', m 'setmatches(getmatches())' }, { 'set back', m 'setmatches(reverse(getmatches()))' }, { 'set one', m 'setmatches(getmatches()[:0])' }, { 'again', function() m 'matchdelete(11)'() m 'matchadd("Search", "line", 10, 11)'() end }, { 'other window', function() local w = fn.win_getid(2) if w > 0 then fn.matchadd('Error', 'l', 10, -1, { window = w }) end end }, { ':match', inwin('match DiffAdd /l/') }, { ':match none', inwin('match none') }, { ':2match', inwin('2match DiffAdd /i/') },
  { 'nohls', function() cmd('nohlsearch') end }, { 'sethls', function() cmd('set nohlsearch') end }, { 'hls', function() cmd('set hlsearch') end }, { '@/', function() fn.setreg('/', 'i') end }, { '@/ none', function() fn.setreg('/', '') end }, { 'ic', function() cmd('set ignorecase') end }, { 'search', function() fn.search('9') end }, { '/', inwin('exe "normal! /\\d\\d\\<CR>"') }, { ':s', inwin('silent! keeppatterns 5s/i/I/') }, { 'hv', function() vim.v.hlsearch = 0 end },
  { 'count', function() Count() end }, { '@/ count', function() fn.setreg('/', 'i') Count() end }, { '@/ count back', function() fn.setreg('/', 'i') Count() fn.setreg('/', 'line') end }, { 'count other', function() fn.searchcount({ pattern = 'i', recompute = 1, maxcount = 0 }) end }, { 'ic count', function() cmd('set ignorecase') Count() end }, { 'noic count', function() cmd('set noignorecase') Count() end }, { 'scs count', function() cmd('set ignorecase smartcase') Count() end }, { 'nomagic count', function() cmd('set nomagic') fn.setreg('/', 'l.ne') Count() end }, { 'cpo count', function() cmd('set cpo+=c') Count() end }, { 're count', function() cmd('set re=1') Count() end },
  { 'nohls count', function() cmd('nohlsearch') Count() end }, { 'sethls count', function() cmd('set nohlsearch') fn.setreg('/', 'i') Count() end }, { 'n', inwin('silent! normal! n') }, { '@/ n', function() fn.setreg('/', 'i') Count() inwin('silent! normal! n')() end }, { '/ count', function() inwin('exe "normal! /\\d\\d\\<CR>"')() Count() end }, { ':s count', function() inwin('silent! 5s/i/I/')() Count() end }, { 'search count', function() fn.search('9') Count() end }, { 'text count', function() api.nvim_buf_set_text(api.nvim_win_get_buf(main), 4, 0, 4, 2, { 'a li' }) Count() end }, { 'incsearch', function() fn.setreg('/', '') Count() fn.setreg('/', 'ne') Count() end },
  { 'hi', function() api.nvim_set_hl(0, 'Search', { ctermbg = 200 }) end }, { 'hi clear', function() cmd('hi clear Search') end }, { 'hi link', function() cmd('hi! link Search Error') end }, { 'hi match', function() api.nvim_set_hl(0, 'DiffText', { ctermfg = 201 }) end }, { 'hi cul', function() api.nvim_set_hl(0, 'CursorLine', { ctermbg = 202 }) end }, { 'hi Normal', function() cmd('hi Normal ctermbg=203') end }, { 'hi NonText', function() api.nvim_set_hl(0, 'NonText', { ctermbg = 204 }) end },
  { 'winhl', setl('winhighlight', 'Search:Error,CursorLine:DiffAdd,LineNr:Error') }, { 'winhl none', setl('winhighlight', '') }, { 'ns', function() api.nvim_set_hl(ms, 'Search', { ctermbg = 205 }) api.nvim_win_set_hl_ns(main, ms) end },
  { 'cul', setl('cursorline', true) }, { 'nocul', setl('cursorline', false) }, { 'culopt', setl('cursorlineopt', 'screenline') }, { 'culopt nr', setl('cursorlineopt', 'number') }, { 'cuc', setl('cursorcolumn', true) }, { 'nocuc', setl('cursorcolumn', false) }, { 'cc', setl('colorcolumn', '3,9') }, { 'cc none', setl('colorcolumn', '') }, { 'cc rel', setl('colorcolumn', '+1') }, { 'tw', setb('textwidth', 7) },
  { 'list', setl('list', true) }, { 'nolist', setl('list', false) }, { 'lcs', setl('listchars', 'eol:$,tab:>-,extends:X,precedes:Y,space:.,trail:_,lead:-,nbsp:%') }, { 'lcs none', setl('listchars', '') }, { 'lcs ms', setl('listchars', 'multispace:12,leadmultispace:ab') }, { 'fcs', setl('fillchars', 'fold:=,eob:@,foldopen:o,foldclose:c,foldsep:s,lastline:L') }, { 'fcs global', function() cmd('set fillchars=eob:g,fold:h') end }, { 'lcs global', function() cmd('set listchars=eol:g') end },
  { 'spell', setl('spell', true) }, { 'nospell', setl('spell', false) }, { 'spo', setb('spelloptions', 'camel') }, { 'spc', setb('spellcapcheck', '') }, { 'spl', setb('spelllang', '') }, { 'zg', inwin('silent! spellgood! mispeled') },
  { 'syn', setb('syntax', 'vim') }, { 'syn off', setb('syntax', 'OFF') }, { 'syn match', inwin('syn match Todo /line/') }, { 'syn clear', inwin('syn clear') }, { 'syn off all', function() cmd('syntax off') end }, { 'syn conceal', inwin('syn match Todo /ne/ conceal cchar=c') },
  { 'sign', function() fn.sign_define('S1', { text = 'S1', texthl = 'Error', linehl = 'DiffAdd', numhl = 'Error', culhl = 'DiffText' }) fn.sign_place(0, 'g', 'S1', api.nvim_win_get_buf(main), { lnum = 5 }) end }, { 'unsign', function() fn.sign_unplace('*') end }, { 'sign redefine', function() fn.sign_define('S0', { text = 'ZZ', texthl = 'DiffText', linehl = '' }) end }, { 'undefine', function() pcall(fn.sign_undefine, 'S0') end },
  { 'mark sign', mark(5, { sign_text = 'ES', sign_hl_group = 'Error', number_hl_group = 'DiffAdd', line_hl_group = 'DiffText', cursorline_hl_group = 'DiffChange' }) }, { 'mark sign low', mark(8, { sign_text = 'LO', priority = 1 }) }, { 'mark number', mark(5, { number_hl_group = 'Error' }) }, { 'mark line', mark(4, { end_row = 7, line_hl_group = 'DiffText' }) }, { 'mark eol', mark(5, { virt_text = { { 'eol', 'Error' } } }) }, { 'mark over', mark(5, { virt_text = { { 'over', 'Error' } }, virt_text_pos = 'overlay' }) }, { 'mark right', mark(5, { virt_text = { { 'right', 'Error' } }, virt_text_pos = 'right_align' }) }, { 'mark inline', mark(5, { virt_text = { { 'in', 'Error' } }, virt_text_pos = 'inline' }) }, { 'mark virt_lines', mark(5, { virt_lines = { { { 'below', 'Error' } } } }) }, { 'mark above', mark(6, { virt_lines = { { { 'above', 'Error' } } }, virt_lines_above = true }) },
  { 'mark hide', mark(5, { conceal_lines = '' }) }, { 'mark conceal', mark(4, { end_col = 3, conceal = '*' }) }, { 'mark spell', mark(2, { end_col = 9, spell = true }) }, { 'mark under', function() api.nvim_set_hl(0, 'Under', { undercurl = true, sp = 'Red', cterm = { underline = true } }) mark(4, { end_col = 4, hl_group = 'Under' })() end }, { 'unmark', function() api.nvim_buf_clear_namespace(api.nvim_win_get_buf(main), ms, 0, -1) end },
  { 'diag', function() Diag(5) end }, { 'diag two', function() Diag(5, 8) end }, { 'diag lines', function() vim.diagnostic.config({ virtual_lines = true }) Diag(5) end }, { 'diag signs', function() vim.diagnostic.config({ virtual_text = false, underline = false }) Diag(5, 8) end }, { 'diag under', function() vim.diagnostic.config({ virtual_text = false, signs = false }) Diag(5, 8) end }, { 'diag hide', function() vim.diagnostic.hide(ds) end }, { 'diag show', function() vim.diagnostic.show(ds) end }, { 'diag reset', function() vim.diagnostic.reset(ds) end }, { 'diag off', function() vim.diagnostic.enable(false) end },
  { 'cursor', function() api.nvim_win_set_cursor(main, { 6, 3 }) end }, { 'cursor 1', function() api.nvim_win_set_cursor(main, { 1, 0 }) end }, { 'visual', inwin('normal! Vj') }, { 'cole0', setl('conceallevel', 0) }, { 'cole2', setl('conceallevel', 2) }, { 'cocu', setl('concealcursor', 'nvic') }, { 'text', function() api.nvim_buf_set_lines(api.nvim_win_get_buf(main), 1, 3, true, { 'NEW line' }) end }, { 'text 5', function() api.nvim_buf_set_text(api.nvim_win_get_buf(main), 4, 0, 4, 2, { 'LI' }) end }, { 'nu', setl('number', true) }, { 'rnu', setl('relativenumber', true) }, { 'diff', setl('diff', true) }, { 'fdc', setl('foldcolumn', '2') }, { 'open folds', inwin('normal! zR') }, { 'close folds', inwin('normal! zM') }, { 'hl range', mark(1, { end_row = 6, hl_group = 'Error', hl_eol = true }) }, { 'hl line', mark(4, { line_hl_group = 'Error' }) }, { 'dy', function() cmd('set display=uhex') end }, { 'redraw', function() cmd('redraw') end }, { 'buffer', inwin('enew') }, { 'close', function() api.nvim_win_close(main, true) end },
}
local setups = {
  { 'matches', 'lua X()' }, { 'positions', 'lua P()' }, { 'one', 'call matchadd("DiffText", "line", 10, 11)' }, { 'none', '' }, { 'matches fold', 'lua X() | setl fdm=manual | 4,5fold' }, { 'multi', 'call matchadd("DiffText", "e \\\\d\\\\+\\\\n.*l", 10, 11) | call matchaddpos("DiffAdd", [[7, 1, 2]], 10, 12)' },
  { 'numbers', 'setl nu signcolumn=yes cole=2' }, { 'auto signs', 'setl nu cole=2' }, { 'marked', 'setl nu | lua M()' }, { 'diagnosed', 'setl nu cole=2 | lua Diag(3, 9)' },
  { 'hls', 'let @/ = "line" | set hlsearch' }, { 'hls counted', 'let @/ = "line" | set hlsearch | lua Count()' }, { 'hls ic', 'let @/ = "LINE" | set hlsearch ignorecase | lua Count()' }, { 'hls two', 'split | wincmd p | let @/ = "line" | set hlsearch | lua X()' }, { 'hls dot', 'let @/ = "l.ne" | set hlsearch' },
  { 'hls multi', 'let @/ = "e \\\\d\\\\+\\\\n.*l" | set hlsearch | lua X()' }, { 'conceal', 'lua X() | setl cole=2 cocu=n' }, { 'cul', 'setl cul nu cuc cc=5 | normal! 5G' }, { 'list', 'setl list lcs=eol:$,tab:>-,trail:_,lead:-,space:. | call matchadd("DiffText", " ", 10, 11)' }, { 'spell', 'setl spell' }, { 'syntax', 'syntax on | set syntax=c | lua X()' }, { 'signs', 'lua Q()' }, { 'two', 'split | wincmd p | lua X()' }, { 'narrow', 'vert 9split | lua X()' }, { 'nowrap', 'setl nowrap | lua X() | normal! 2G9l' },
}
function _G.X() fn.matchadd('Search', 'line', 10, 11) fn.matchadd('DiffText', '\\d\\+', -1, 12) fn.matchadd('Conceal', 'n', 20, 13, { conceal = '*' }) fn.matchaddpos('DiffChange', { { 2, 3, 20 }, { 6, 2, 4 }, 9 }, 0, 14) end
function _G.P() fn.matchaddpos('DiffChange', { { 2, 3, 20 }, { 6, 2, 4 }, { 2, 1, 1 }, 9 }, 0, 11) fn.matchaddpos('Search', { 3, 5, 7 }, 10, 12) end
function _G.Q() fn.sign_define('S0', { text = 'S0', texthl = 'Error', linehl = 'DiffAdd' }) for _, l in ipairs { 3, 5, 6 } do fn.sign_place(0, 'g', 'S0', '%', { lnum = l }) end vim.wo.number = true end
function _G.M() for i, o in ipairs({ { virt_lines = { { { 'vl' } } } }, { sign_text = 's' }, { virt_text = { { 'in' } }, virt_text_pos = 'inline' }, { conceal_lines = '' } }) do api.nvim_buf_set_extmark(0, ms, i * 3, 0, o) end vim.wo.cole = 2 end
local function reset()
  hook = nil api.nvim_set_decoration_provider(ns, {})
  vim.diagnostic.enable(true) vim.diagnostic.reset() vim.diagnostic.config({ virtual_text = true, virtual_lines = false, underline = true, signs = { text = { 'EE', 'WW' }, linehl = { 'Search' }, numhl = { 'ErrorMsg' } } })
  cmd('silent! tabonly | silent! only! | silent! %bwipe!') cmd('call clearmatches() | syntax clear | syntax off | set ft=') pcall(fn.sign_unplace, '*') pcall(fn.sign_undefine) api.nvim_win_set_hl_ns(0, 0) api.nvim_set_hl(ms, 'Search', {})
  cmd('set all& nofsync noswapfile hidden nomore columns=20 lines=14 shada= shm+=I sidescroll=1 noequalalways redrawtime=100000 | set laststatus=0 showtabline=0 cmdheight=2 | set laststatus=2 showtabline=1 cmdheight=1 | hi clear | let @/ = ""')
  api.nvim_buf_set_lines(0, 0, -1, true, text) vim.bo.modified = false cmd('normal! gg')
  main = api.nvim_get_current_win()
end
local function install(h)
  if callbacks[h] then api.nvim_set_decoration_provider(ns, { [h:find('^on_') and h or h == 'conceal' and '_on_conceal_line' or '_on_' .. h] = callbacks[h] }) end
  if h == 'statuscolumn' then vim.wo.statuscolumn = '%{v:lua.Expr("statuscolumn","")}%l ' end
  if h == 'foldexpr' then vim.wo.foldexpr = 'v:lua.Expr("foldexpr",v:lnum%7==2?">1":"=")' vim.wo.foldmethod = 'expr' vim.wo.foldlevel = 0 elseif vim.wo.foldmethod == 'expr' then vim.wo.foldexpr = 'v:lnum%7==2?">1":"="' end
  if h == 'foldtext' then vim.wo.foldtext = 'v:lua.Expr("foldtext","FT")' if fn.foldclosed(2) < 0 and vim.wo.foldmethod == 'manual' then cmd('silent! 2,4fold') end end
  if h == 'statusline' then vim.wo.statusline = '%{v:lua.Expr("statusline","S")}%l,%c %P' vim.o.laststatus = 2 end
  if h == 'winbar' then vim.wo.winbar = '%{v:lua.Expr("winbar","W")}%l' end
  if h == 'tabline' then vim.o.tabline = '%{v:lua.Expr("tabline","T")}' vim.o.showtabline = 2 end
  if h == 'ruler' then vim.o.laststatus = 0 vim.o.ruler = true vim.o.rulerformat = '%{v:lua.Expr("ruler","R")}%l' end
end
local function screen()
  local t = {} for r = 1, vim.o.lines do local s, a = {}, {} for c = 1, vim.o.columns do s[c] = fn.screenstring(r, c) a[c] = fn.screenattr(r, c) end t[r] = table.concat(s):gsub('%s+$', '') .. ' ' .. table.concat(a, ',') end return t
end
local function info()
  local v = {}
  for _, w in ipairs(api.nvim_list_wins()) do v[#v + 1] = api.nvim_win_call(w, function() local s = fn.winsaveview() return { fn.line('w0'), fn.line('w$'), s.topline, s.lnum, s.col, s.leftcol, s.skipcol, s.topfill, fn.winheight(0), fn.winwidth(0), fn.winline(), fn.wincol(), fn.foldclosed(5), fn.foldclosedend(13) } end) end
  return v
end
local looks = { { 'redraw', function() cmd('redraw') return {} end }, { 'redraw!', function() cmd('redraw!') return {} end } }
local n = 0
for _, s in ipairs(setups) do for _, h in ipairs(hooks) do for _, c in ipairs(changes) do for _, w in ipairs({ 'first', 'each', 'line 5', 'third' }) do for _, l in ipairs(looks) do
  n = n + 1
  local name = table.concat({ s[1], h, c[1], w, l[1] }, ' | ')
  if n > START and (always[name] or n % parts == part) and (not vim.env.ONLY or name:find(vim.env.ONLY, 1, true)) then
    F:write('at ', name, ' #', n, '\n')
    reset() local ok, err = pcall(cmd, s[2]) if not ok then F:write('  BUILD ', show(tostring(err):match('E%d+: .*') or tostring(err):sub(-150)):gsub('\\n.*',''), '\n') end
    pcall(install, h) if n % 3 > 0 then cmd('redraw') end
    fired, when, change, log = 0, w, c[2], {} hook = h
    local got = { pcall(l[2]) }
    if not got[1] then got[2] = tostring(got[2]):match('E%d+.*') or got[2] end
    F:write('  got ', show(got), '\n')
    local first = screen() pcall(cmd, 'redraw') hook = nil
    for i, x in ipairs(first) do F:write('  first ', i, ' ', x, '\n') end
    F:write('  err ', show(log), ' ', vim.v.errmsg, '\n') vim.v.errmsg = ''
    if api.nvim_win_is_valid(main) then F:write('  info ', show(info()), '\n') end
    for i, x in ipairs(screen()) do F:write('  ', i, ' ', x, '\n') end
    F:write('  fired ', fired, '\n')
  end
end end end end end
F:write('DONE\n') F:close() cmd('qa!')
"""


def run(binary: str, home: Path, part: str, only: str | None) -> dict[str, str]:
    """What each case left. An editor that dies goes on behind the case it died in."""
    home.mkdir(parents=True)
    script, out = home / "s.lua", home / "out"
    script.write_text(SCRIPT)
    out.touch()
    number, _, count = part.partition("/")
    env = {**editor_env(binary, home), "OUT": str(out), "PART": number, "PARTS": count, "ALWAYS": "\n".join(ALWAYS)}
    if only:
        env["ONLY"] = only
    start, text = "0", ""
    while not text.endswith("DONE\n"):
        command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", str(script)]
        end = subprocess.run(command, env={**env, "START": start}, stdin=subprocess.DEVNULL, capture_output=True, timeout=1800, cwd=home)
        text = out.read_text(errors="replace")
        last = re.findall(r"^at .* #(\d+)$", text, re.M)
        if not text.endswith("DONE\n"):
            if not last or last[-1] == start:
                raise SystemExit(f"{binary} ends with {end.returncode}: {end.stderr.decode(errors='replace')[-600:]}")
            start = last[-1]
            with out.open("a") as more:
                more.write(f"  DIED {end.returncode}\n")
    rows = re.split(r"^at (.*) #\d+\n", text.removesuffix("DONE\n"), flags=re.M)
    return dict(zip(rows[1::2], rows[2::2]))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--part", default="1/997")
    parser.add_argument("--only")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(2) as pool:
        ends = [
            pool.submit(run, binary, Path(folder) / name, options.part, options.only)
            for name, binary in (("a", str(Path(options.binary).absolute())), ("b", str(oracle_path())))
        ]
        ours, theirs = (end.result() for end in ends)
    failed = 0
    for name, row in ours.items():
        if "  DIED" not in row and (FREED.search(name) or row == theirs[name]):
            continue
        failed += 1
        if failed <= 12:
            print(f"FAIL {name}")
            pairs = zip(theirs[name].splitlines(), row.splitlines())
            for theirs_line, ours_line in [pair for pair in pairs if pair[0] != pair[1]][:4]:
                print(f"  nvim {theirs_line[:220]}\n  rvim {ours_line[:220]}")
            if "  DIED" in row:
                print("  rvim died")
    print(f"{len(ours)} cases, {failed} differ")
    return 1 if failed or ours.keys() != theirs.keys() else 0


if __name__ == "__main__":
    sys.exit(main())
