"""What the editor computes when an option changes, not only the value of the option.

'iskeyword', 'isident', 'isfname', 'isprint' and 'lisp' fill the character tables, 'breakindentopt',
'cinoptions', 'colorcolumn', 'cursorlineopt' and 'signcolumn' fill fields of the window or the
buffer, 'fileformat', 'fileencoding', 'bomb', 'endofline' and 'endoffile' count as a change against
the saved format, 'foldmethod' computes folds again, 'swapfile' opens and closes the swap file,
'scrollbind' remembers a line, and the size options resize windows. The status line formats, the
title, 'mousescroll' and 'inccommand' are read from the screen or from the view they change. Every row is compared with nvim
0.12.6, with values that are not valid and their error texts.

Usage: option_derived_state_parity.py [rvi-binary]
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PRELUDE = r"""
local out, fn, cmd = {}, vim.fn, vim.cmd
local function add(...)
  local row = { ... }
  for i = 1, #row do row[i] = type(row[i]) == 'string' and row[i] or vim.inspect(row[i], { newline = '', indent = '' }) end
  out[#out + 1] = (table.concat(row, ' | '):gsub('\n', '\\n'))
end
local function try(command)
  local ok, err = pcall(cmd, command)
  return ok and 'ok' or (tostring(err):match('E%d+:.*') or tostring(err))
end
local function fresh(lines)
  cmd('silent! tabonly! | silent! only! | silent! %bwipeout!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines or {})
end
cmd('set updatecount=0 nomore columns=80 lines=30')
local dir = vim.env.PARITY_DIR
vim.opt.runtimepath:prepend(dir .. '/help')

"""
TABLES_AND_WINDOWS = r"""
-- Character tables.
local classes = { '\\k', '\\K', '\\i', '\\I', '\\f', '\\F', '\\p', '\\P' }
local function table_of(class)
  local set = {}
  for c = 1, 255 do if fn.match(fn.nr2char(c), '^' .. class .. '$') >= 0 then set[#set + 1] = c end end
  return table.concat(set, ',')
end
local function tables()
  local all = {}
  for i, class in ipairs(classes) do all[i] = fn.sha256(table_of(class)):sub(1, 10) end
  local widths = {}
  for c = 1, 255 do widths[c] = fn.strdisplaywidth(fn.nr2char(c)) end
  return table.concat(all, ' ') .. ' ' .. fn.sha256(table.concat(widths)):sub(1, 10) .. ' ' .. fn.strtrans('\1\127é\u{ad}')
end
local lists = {
  '@', '@,48-57,_', '@,48-57,_,192-255', '@,^a-z', 'a-z,^b', '^', '^,', '@-@', '@,^@', '48-57', '57-48', '-', '--', '--a', 'a-', 'a--', ',', ',,', '@,,',
  'a,,b', ',a', 'a,', '256', '255', '0', '1-255', '0-255', '1-256', '300-400', '^300', 'ab', '^^', '^-^', '#-43', '#,^,', '^,,a', '', ' ', 'a, b', 'é', '161-255', '999999999999',
  '1-99999999999', 'z-a', '@-z', '_,^_,_', '127-160', '~-@', '32-126',
}
for _, name in ipairs({ 'iskeyword', 'isident', 'isfname', 'isprint' }) do
  for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do
    fresh({ 'x' })
    for _, value in ipairs(lists) do
      add(set, name, value, try(set .. ' ' .. name .. '=' .. value:gsub(' ', '\\ ')), vim.o[name], vim.go[name], tables())
    end
    cmd('set ' .. name .. '&')
  end
  add(name, 'default', tables())
  for _, change in ipairs({ '+=#', '-=_', '+=-', '^=@-@', '-=nothing', '+=a-', '-=48-57', '&' }) do
    add(name .. change, try('set ' .. name .. change), vim.o[name], tables())
  end
end
fresh({ 'x' })
cmd('new')
local other = fn.bufnr('#')
for _, value in ipairs({ '@,#', '@,-', 'a-', '', '@,$' }) do
  local ok, err = pcall(vim.api.nvim_set_option_value, 'iskeyword', value, { buf = other })
  add('isk in another buffer', value, ok, ok or err, vim.bo[other].iskeyword, tables())
  cmd('wincmd p') add('there', tables()) cmd('wincmd p')
end
for _, command in ipairs({ 'set lisp', 'set isk+=#', 'set nolisp', 'setglobal lisp', 'set lisp&', 'set display=uhex', 'set display=lastline,uhex', 'set display=bad', 'set display&', 'set isk&' }) do
  add(command, try(command), tables())
end

-- 'breakindentopt', 'colorcolumn', 'cursorlineopt', 'signcolumn', 'winhighlight', 'winblend'.
local function layout()
  cmd('redraw')
  local info = fn.getwininfo(fn.win_getid())[1]
  local cells = {}
  for _, col in ipairs({ 1, 30, 60, 100, 140, 159 }) do
    local pos = fn.screenpos(0, 1, col)
    cells[#cells + 1] = pos.row .. ',' .. pos.col
  end
  -- An attribute is named by its first cell: the numbers themselves depend on the order of use.
  local text, seen, count = {}, {}, 0
  for row = 1, 6 do
    local last
    for col = 1, 50 do
      local attr = fn.screenattr(row, col)
      if not seen[attr] then count = count + 1 seen[attr] = '<' .. count .. '>' end
      text[#text + 1] = (attr ~= last and seen[attr] or '') .. fn.screenstring(row, col)
      last = attr
    end
  end
  return info.textoff .. ' ' .. table.concat(cells, ' ') .. ' ' .. table.concat(text)
end
local window_values = {
  breakindentopt = { '', 'shift:4', 'shift:-4', 'shift:-', 'shift:', 'shift:4x', 'min:5', 'min:', 'min:-3', 'min:30', 'sbr', 'sbr,', 'sbrx', 'list:2', 'list:-1', 'list:', 'list:-2',
    'column:10', 'column:', 'column:-10', 'shift:2,min:10,sbr', 'shift:2,,sbr', ',sbr', 'bad', 'shift:99999999999', 'list:-1,shift:3', 'column:7,min:4' },
  colorcolumn = { '', '10', '10,20', '+1', '-1', '+0', '+', '-', '10,', ',10', '10,,20', 'a', '10a', '0', '256', '99999999999', '+1,-2,5', '5,5,3', ' 5', '-100' },
  cursorlineopt = { 'line', 'number', 'both', 'screenline', 'screenline,number', 'line,screenline', '', 'bad', 'line,', 'number,number' },
  signcolumn = { 'no', 'yes', 'yes:1', 'yes:9', 'yes:0', 'yes:10', 'yes:', 'auto', 'auto:2', 'auto:9', 'auto:1-2', 'auto:2-1', 'auto:8-9', 'auto:1-', 'auto:1-9x', 'number', '', 'bad', 'yes:2' },
  winhighlight = { '', 'Normal:Search', 'Normal:Search,NonText:Error', 'Normal', 'Normal:', ':Search', 'Normal:Search,', ',Normal:Search', 'A:B:C', 'Normal:Search,bad', 'Normal:a b', 'EndOfBuffer:Error' },
  winblend = { '0', '30', '100', '101', '-1', 'x' },
}
local names = vim.tbl_keys(window_values)
table.sort(names)
for _, extra in ipairs({ 'textwidth=0', 'textwidth=20 number cursorline', 'nonumber relativenumber showbreak=>> textwidth=5' }) do
  for _, name in ipairs(names) do
    fresh({ '      1. ' .. ('word '):rep(30), 'two', 'three' })
    cmd('vertical resize 40 | vsplit | vertical resize 40')
    cmd('set breakindent linebreak formatlistpat=^\\\\s*\\\\d\\\\+\\\\. ' .. extra)
    fn.sign_define('S', { text = 'S>' })
    fn.sign_place(1, 'a', 'S', fn.bufnr(), { lnum = 1 })
    fn.sign_place(2, 'b', 'S', fn.bufnr(), { lnum = 1 })
    for _, value in ipairs(window_values[name]) do
      for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do
        add(extra, set, name, value, try(set .. ' ' .. name .. '=' .. value:gsub(' ', '\\ ')), vim.wo[name], vim.go[name], layout())
      end
    end
    cmd('new') add(name, 'new window', vim.wo[name], layout())
    local ok, err = pcall(vim.api.nvim_set_option_value, name, name == 'winblend' and 50 or window_values[name][4], { win = fn.win_getid(fn.winnr('#')) })
    add(name, 'other window', ok, ok or err)
    cmd('wincmd p') add(name, 'other window', layout())
    cmd('set ' .. name .. '& breakindent& linebreak& textwidth& number& relativenumber& cursorline& showbreak&')
    fn.sign_unplace('*')
  end
end
for _, value in ipairs({ 0, 40, 100, 101, -1 }) do add('pumblend', value, try('set pumblend=' .. value), vim.o.pumblend) end
fresh({ ('x'):rep(60) })
cmd('set colorcolumn=+2 | vsplit | tabnew | set colorcolumn=+2')
for _, width in ipairs({ 5, 0, 30, -1 }) do
  add('textwidth', width, try('set textwidth=' .. width), layout())
  cmd('tabnext') add('there', layout()) cmd('set textwidth=' .. math.max(width, 0)) add('and set there', layout()) cmd('tabnext')
end
cmd('set colorcolumn& textwidth&')

-- 'cinoptions', 'shiftwidth', 'tabstop' in the current and in another buffer.
local code = { 'int f(a,', 'b)', '{', 'switch (x) {', 'case 1:', 'y();', 'break;', '}', 'if (a &&', 'b)', 'z();', 'lab:', 'return (1 +', '2);', '}' }
local function indents()
  local all = {}
  for i = 1, #code do all[i] = fn.cindent(i) end
  return table.concat(all, ' ')
end
fresh(code)
cmd('set cindent shiftwidth=4')
cmd('silent! normal! gg=G')
for _, value in ipairs({ '', '(0', '(0,W4', ':0', ':0,=2', '>2s', '>.5s', '>s,e-2,n-2', '(-1s', 'l1', 'g0,t0', 'bad', '(', 'u0,U1', 'L0', '^-s', ':1.5s', 'm1,(1s', '(0,', ',,' }) do
  for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do add(set, 'cinoptions', value, try(set .. ' cinoptions=' .. value), indents()) end
end
cmd('set cinoptions& | new')
other = fn.bufnr('#')
for _, value in ipairs({ '(0', ':0', '>2s', '' }) do
  add('cinoptions in another buffer', value, pcall(vim.api.nvim_set_option_value, 'cinoptions', value, { buf = other }))
  add(vim.api.nvim_buf_call(other, indents))
end
for _, command in ipairs({ 'shiftwidth=2', 'shiftwidth=0', 'tabstop=3', 'tabstop=8', 'shiftwidth=8', 'shiftwidth=-1', 'tabstop=0', 'vartabstop=4,8', 'vartabstop=0', 'vartabstop=' }) do
  for _, set in ipairs({ 'setlocal', 'setglobal', 'set' }) do
    add(command, set, vim.api.nvim_buf_call(other, function() return try(set .. ' ' .. command) .. ' ' .. indents() end))
  end
end
cmd('set shiftwidth& tabstop& vartabstop& cinoptions& cindent&')

-- 'vartabstop' and 'varsofttabstop': the widths go with the option through new buffers, 'paste' and :retab.
local function tab_widths()
  local cells = {}
  for col = 1, 6 do cells[col] = fn.virtcol({ 1, col }) end
  vim.api.nvim_buf_set_lines(0, 1, -1, false, { '' })
  cmd('normal! G')
  vim.api.nvim_feedkeys(vim.keycode('i<Tab>x<Tab>y<BS><BS><Esc>'), 'xt', false)
  return table.concat(cells, ',') .. ' ' .. fn.strtrans(fn.getline(2)) .. ' ' .. fn.indent(1) .. ' ' .. vim.bo.vartabstop .. ' ' .. vim.bo.varsofttabstop
end
for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do
  fresh({ '\t\tx\t\ty' })
  for _, value in ipairs({ 'vartabstop=4,20,10,8', 'varsofttabstop=3,5', 'vartabstop=4,x', 'vartabstop=4,,8', 'varsofttabstop=0', 'varsofttabstop=2,9', 'vartabstop=0', 'vartabstop=7', 'expandtab', 'noexpandtab' }) do
    add(set, value, try(set .. ' ' .. value), tab_widths())
  end
  for _, command in ipairs({ 'set paste', 'new | call setline(1, "\\t\\tx\\t\\ty")', 'set nopaste', 'set paste | bwipe!', 'set nopaste', 'edit!', '1retab 3,6', '1retab! 5', '1retab! 8' }) do
    add(set, command, try(command))
    fn.setline(1, '\t\tx\t\ty')
    add(set, command, tab_widths())
  end
  cmd('set vartabstop& varsofttabstop& expandtab&')
end
-- What a buffer takes from the global options, and from where they were set: when it is made, entered with
-- "S" in 'cpoptions', shown as help, and when 'binary' and 'paste' go on and off for one buffer or for all.
local buffer_options = {}
for name, info in pairs(vim.api.nvim_get_all_options_info()) do
  if info.scope == 'buf' then buffer_options[#buffer_options + 1] = name end
end
table.sort(buffer_options)
local function buffer_state(tag)
  local values = {}
  for _, name in ipairs(buffer_options) do
    local info = vim.api.nvim_get_option_info2(name, { buf = 0 })
    values[#values + 1] = name .. '=' .. vim.inspect(vim.bo[name]) .. ':' .. info.last_set_sid .. ':' .. info.last_set_linenr
  end
  add(tag, vim.v.option_command, table.concat(values, ' '))
end
for _, cpo in ipairs({ 'aABceF', 'aABceFs', 'aABceFS', 'aABceFsS' }) do
  cmd('set cpoptions=' .. cpo)
  cmd('setglobal textwidth=33 wrapmargin=4 modeline expandtab autoindent softtabstop=3 varsofttabstop=2,5 vartabstop=6,9')
  cmd('setglobal iskeyword=@,48-57 comments=:# spellcapcheck=x spelllang=de fileformats=dos,unix fileencoding=latin1')
  cmd('setglobal undolevels=77 keywordprg=foo formatprg=bar tagcase=match backupcopy=yes completeopt=menu nomodifiable')
  for _, command in ipairs({ 'new', 'setlocal textwidth=5 iskeyword=a-z tabstop=3', 'noswapfile new', 'wincmd p', 'wincmd p',
    'setlocal binary', 'setlocal binary', 'setlocal nobinary', 'set binary', 'setglobal nobinary', 'set nobinary', 'set paste',
    'set textwidth=8 varsofttabstop=4', 'set paste', 'new', 'set nopaste', 'wincmd p', 'set nopaste', 'badd xx | buffer xx',
    'help parity-topic | setlocal textwidth=12', 'edit! yy', 'help parity-topic', 'silent! only! | silent! %bwipe!' }) do
    add(cpo, command, try(command))
    buffer_state(command)
    add('global', vim.go.textwidth, vim.go.wrapmargin, vim.go.modeline, vim.go.expandtab, vim.go.varsofttabstop, vim.go.softtabstop, vim.go.ruler, vim.go.smarttab)
  end
end
cmd('set all& | set cpoptions&')
-- A text object looks for its own pairs and leaves 'matchpairs' alone; :syntax iskeyword and 'spellcapcheck'.
for _, value in ipairs({ '', '<:>', '(:)', '{:},「:」' }) do
  fresh({ 'a (b [c <d {e} f> g] h) i' })
  add('matchpairs', value, try('setlocal matchpairs=' .. value))
  for _, keys in ipairs({ 'yib', 'yi[', 'ya<', 'yiB', 'viby', 'yi(' }) do
    cmd("let @\" = '' | silent! normal! 0fe" .. keys)
    add(keys, fn.getreg('"'), vim.bo.matchpairs, fn.searchpair('(', '', ')', 'bnW'))
  end
end
fresh({ 'one.  two one', 'three' })
for _, value in ipairs({ '', '[.?!]\\_[\\])\'"\t ]\\+', '\\(', 'one' }) do
  local ok, err = pcall(vim.api.nvim_set_option_value, 'spellcapcheck', value, { buf = 0 })
  add('spellcapcheck', value, ok, ok or err, vim.bo.spellcapcheck)
end
cmd('new | bwipe! | set spellcapcheck& matchpairs&')

-- What a buffer remembers of the windows that showed it: their options and folds go to the next window.
local local_options = { 'arabic', 'breakindentopt', 'colorcolumn', 'concealcursor', 'conceallevel', 'cursorbind', 'cursorline', 'cursorlineopt', 'diff', 'eventignorewin', 'fillchars',
  'foldcolumn', 'foldenable', 'foldexpr', 'foldignore', 'foldlevel', 'foldmarker', 'foldmethod', 'foldminlines', 'foldnestmax', 'foldtext', 'linebreak', 'list', 'listchars', 'number',
  'numberwidth', 'previewwindow', 'relativenumber', 'rightleft', 'rightleftcmd', 'scroll', 'scrollbind', 'scrolloff', 'showbreak', 'sidescrolloff', 'signcolumn', 'smoothscroll', 'spell',
  'statuscolumn', 'statusline', 'virtualedit', 'winbar', 'winblend', 'winfixbuf', 'winfixheight', 'winfixwidth', 'winhighlight', 'wrap' }
local function of_windows()
  local all = {}
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    local row = { fn.bufname(vim.api.nvim_win_get_buf(win)) }
    for _, name in ipairs(local_options) do row[#row + 1] = tostring(vim.wo[win][name]) end
    vim.api.nvim_win_call(win, function() for line = 1, 9 do row[#row + 1] = fn.foldclosed(line) end end)
    all[#all + 1] = table.concat(row, ' ')
  end
  return table.concat(all, ' || ')
end
local changes = {
  "setlocal number cursorline foldcolumn=2 | setlocal statusline=one winbar=two showbreak=>> listchars=tab:ab fillchars=eob:x | setlocal list",
  "setlocal foldmethod=manual | 2,3fold | 5,7fold | setlocal foldlevel=1 | 5foldopen",
  "setlocal foldmethod=marker foldmarker=l3,l5 foldtext=getline(1) foldexpr=1 foldignore=x foldminlines=0 foldnestmax=2",
  "diffthis | setlocal winfixheight winfixbuf | setlocal nowinfixbuf",
  "diffthis | diffoff",
  "diffthis",
  "setlocal scrolloff=3 sidescrolloff=4 conceallevel=2 concealcursor=n virtualedit=all winhighlight=Normal:Search signcolumn=yes:2 numberwidth=6 | setlocal nowrap spell scrollbind",
  "setlocal previewwindow winblend=20 eventignorewin=WinEnter statuscolumn=%l colorcolumn=3,+2 cursorlineopt=number breakindentopt=shift:2",
}
local moves = {
  { 'enew', 'buffer #' }, { 'split', 'enew', 'close', 'buffer one' }, { 'new', 'wincmd p', 'close', 'buffer one' }, { 'tabnew', 'buffer one', 'tabclose', 'buffer one' },
  { 'vsplit', 'setlocal nonumber scrolloff=9', 'close', 'enew', 'buffer one' }, { 'new two', 'wincmd p', 'buffer two', 'buffer one' }, { 'new', 'only', 'sbuffer one', 'only' },
  { 'call nvim_open_win(bufnr("one"), 1, #{relative: "editor", row: 1, col: 2, width: 20, height: 5, style: "minimal"})', 'close', 'enew', 'buffer one' },
  { 'call nvim_open_win(bufnr("one"), 1, #{relative: "editor", row: 1, col: 2, width: 20, height: 5, style: "minimal"})', 'wincmd p', 'enew', 'wincmd p', 'setlocal number', 'close', 'buffer one' },
  { 'setglobal number scrolloff=2 statusline=global', 'split two', 'buffer one', 'enew', 'buffer one', 'set number& scrolloff& statusline&' }, { 'enew', 'bdelete one', 'buffer one' },
}
for _, change in ipairs(changes) do
  for _, move in ipairs(moves) do
    fresh()
    cmd('silent! bwipeout! one | silent! bwipeout! two')
    cmd('file one | call setline(1, map(range(1, 9), {_, v -> "l" .. v})) | set hidden')
    add(change, try(change), of_windows())
    for _, command in ipairs(move) do add(command, try(command), of_windows(), fn.line('.'), #fn.getchangelist('%')) end
  end
end

-- The saved format: what counts as a change, and what is written.
local function state()
  return ('%s %s %s %s %s %s %s'):format(vim.bo.modified, vim.bo.fileformat, vim.bo.fileencoding, vim.bo.bomb, vim.bo.endofline, vim.bo.endoffile, vim.go.fileformat)
end
local contents = { 'a\nb\n', 'a\r\nb\r\n', 'a\rb\r', 'a\nb', 'a\r\nb\n', '\239\187\191a\n', '', 'a\n\26', 'caf\233\n' }
for i, text in ipairs(contents) do
  local name = dir .. '/f' .. i
  for _, formats in ipairs({ 'unix,dos,mac', 'dos', 'unix', '', 'mac,unix', 'bad', 'unix,' }) do
    local file = assert(io.open(name, 'wb')) file:write(text) file:close()
    fresh()
    add(i, 'fileformats', formats, try('set fileformats=' .. formats), vim.o.fileformats, vim.go.fileformat)
    cmd('silent edit! ' .. name)
    add(i, 'read', state(), fn.getline(1, '$'))
    for _, command in ipairs({ 'fileformat=dos', 'fileformat=unix', 'fileformat=mac', 'fileformat=', 'fileformat=bad', 'fileformat=dos', 'nomodified', 'fileformat=unix', 'fileformat=dos', 'modified',
      'fileformat&', 'nomodified', 'bomb', 'nobomb', 'noendofline', 'endofline', 'endoffile', 'noendoffile', 'fileencoding=latin1', 'nomodified', 'fileencoding=utf-8', 'fileencoding=latin1',
      'fileencoding=a,b', 'fileencoding=', 'nomodified', 'fileencoding=' }) do
      add(i, command, try('setlocal ' .. command), state())
    end
    cmd('setlocal fileformat=dos fileencoding=latin1')
    add('write', try('silent write!'), state(), fn.readblob(name))
    add('change', try('setlocal fileformat=mac'), state(), try('silent undo'), state(), try('silent edit!'), state())
    add('read with ++ff', try('silent edit! ++ff=mac ++enc=utf-8'), state(), try('silent read ' .. name), state())
  end
end
cmd('set fileformats& fileformat& fileencoding&')

-- Folds after 'foldmethod' and the options that it reads, in several windows and tab pages.
local function folds()
  local all = {}
  for i = 1, fn.line('$') do all[i] = fn.foldlevel(i) .. (fn.foldclosed(i) > 0 and 'c' .. fn.foldclosed(i) or '') end
  return table.concat(all, ' ')
end
local function all_folds()
  local all = {}
  for _, win in ipairs(vim.api.nvim_list_wins()) do all[#all + 1] = vim.api.nvim_win_call(win, folds) end
  return all
end
local lines = {}
for i = 1, 24 do lines[i] = (' '):rep((i * 7) % 9) .. ({ 'a', '{{{ b', '#c', '}}}', 'd {{{2', '<< e', '>> f' })[i % 7 + 1] end
local file = dir .. '/folds'
fn.writefile(lines, file)
fresh()
cmd('silent edit! ' .. file .. ' | setlocal foldmethod=manual shiftwidth=2 | 3,6fold | 10,20fold | 12,14fold')
cmd('split | setlocal foldmethod=indent | tabnew | silent edit! ' .. file .. ' | setlocal foldmethod=marker')
for _, command in ipairs({ 'foldmethod=indent', 'foldminlines=0', 'foldminlines=3', 'foldnestmax=1', 'foldnestmax=20', 'foldignore=', 'foldignore=#', 'shiftwidth=4', 'shiftwidth=0', 'tabstop=2',
  'foldmethod=marker', 'foldmarker=<<,>>', 'foldmarker=bad', 'foldmarker={{{,}}}', 'foldlevel=1', 'foldlevel=0', 'foldmethod=manual', 'foldmethod=expr', 'foldexpr=v:lnum%3', "foldexpr=getline(v:lnum)=~'a'",
  'foldmethod=syntax', 'foldnestmax=2', 'foldmethod=diff', 'diff', 'nodiff', 'foldmethod=bad', 'foldmethod=', 'foldmethod=indent', 'nofoldenable', 'foldenable', 'foldmethod=manual', 'foldmethod=marker' }) do
  for _, set in ipairs({ 'setlocal', 'setglobal', 'set' }) do add(set, command, try(set .. ' ' .. command), all_folds()) end
end
cmd('setlocal foldmethod=indent')
for _, command in ipairs({ 'silent edit!', 'silent edit! ++ff=dos', 'silent edit!' }) do add(command, try(command), all_folds()) end
fn.writefile(vim.list_extend({ '    new', '    {{{' }, lines), file)
vim.uv.fs_utime(file, 1000, 1000)
cmd('set autoread') add('checktime', try('silent checktime'), fn.line('$'), all_folds())
cmd('set foldmethod& foldminlines& foldnestmax& foldignore& foldexpr& foldmarker& foldlevel& shiftwidth& tabstop& autoread&')

-- The top line with 'scrolloff', 'diff' and 'scrollbind'.
local left, right = {}, {}
for i = 1, 90 do left[i] = 'line ' .. i right[#right + 1] = 'line ' .. i if i % 13 == 0 then for j = 1, 4 do right[#right + 1] = 'more ' .. i .. j end end end
fresh(left)
cmd('vnew')
vim.api.nvim_buf_set_lines(0, 0, -1, false, right)
local function views()
  local all = {}
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    local view = vim.api.nvim_win_call(win, fn.winsaveview)
    all[#all + 1] = view.topline .. '+' .. view.topfill .. '@' .. view.lnum
  end
  return table.concat(all, ' ')
end
for _, mode in ipairs({ 'windo set scrollbind', 'windo diffthis', 'windo set noscrollbind', 'windo set scrollbind foldmethod=manual' }) do
  add(mode, try(mode), views())
  for _, option in ipairs({ 'set scrolloff=0', 'set scrolloff=5', 'setlocal scrolloff=2', 'set scrolloff=999', 'set scrolloff=-3', 'set scrolloff=0 | setlocal scrolloff=-1' }) do
    add(option, try(option), views())
    for _, keys in ipairs({ 'gg', '30G', 'zt', '3\5', '\25', 'zb', '\6', 'G', '\2', 'H', 'L', '14Gzt', '\5', ':setlocal scrollbind!', '4\5', ':setlocal scrollbind!', '4\5', ':syncbind', '6\25' }) do
      if keys:sub(1, 1) == ':' then add(keys, try(keys:sub(2))) else cmd('normal! ' .. keys) end
      cmd('redraw')
      add(fn.keytrans(keys), views())
    end
  end
end
cmd('windo set scrollbind& scrolloff& diff& foldmethod&')

-- Window sizes.
local function sizes()
  local all = {}
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do all[#all + 1] = vim.api.nvim_win_get_height(win) .. 'x' .. vim.api.nvim_win_get_width(win) end
  return table.concat(all, ' ')
end
for _, layout_of in ipairs({ '', 'split', 'split | split', 'vsplit', 'vsplit | split | wincmd l | vsplit', 'setlocal buftype=help | split' }) do
  for _, command in ipairs({ 'winheight=10', 'winheight=20', 'winheight=0', 'winheight=999', 'winheight=1', 'winwidth=30', 'winwidth=70', 'winwidth=0', 'winwidth=999', 'winwidth=1', 'helpheight=15', 'helpheight=0',
    'helpheight=-1', 'winminheight=3', 'winminheight=99', 'winminwidth=9', 'noequalalways', 'winheight=12', 'equalalways', 'winfixheight', 'noequalalways', 'winwidth=50', 'equalalways', 'laststatus=0', 'laststatus=3',
    'laststatus=2', 'cmdheight=4', 'cmdheight=1', 'winbar=x', 'winbar=', 'colorcolumn=3' }) do
    fresh({ 'x' })
    if layout_of ~= '' then cmd(layout_of) end
    add(layout_of, command, try('set ' .. command), sizes())
    cmd('split') add('and :split', sizes()) cmd('close') add('and :close', sizes())
  end
  cmd('set winheight& winwidth& winminheight& winminwidth& helpheight& equalalways& winfixheight& laststatus& cmdheight& winbar& colorcolumn& buftype&')
end

for _, layout_of in ipairs({ '', 'split', 'vsplit | split', 'setlocal winfixheight | split | vsplit' }) do
  local function row(name, action)
    fresh({ 'x' })
    if layout_of ~= '' then cmd(layout_of) end
    local ok, err = pcall(action)
    add(layout_of, name, ok, ok or tostring(err):match('E%d+:.*') or tostring(err):gsub('^.-: ', ''), sizes())
  end
  for _, command in ipairs({ 'resize 5', 'resize +3', 'resize -30', 'resize', 'resize 99', '2resize 4', 'vertical resize 9', 'vertical resize +7', 'vertical resize', '2vertical resize 11', 'normal! 7\23_', 'normal! 12\23|',
    'copen', 'copen 4', 'copen 4 | cclose', 'vertical copen 13', 'copen 5 | wincmd p | copen 9', 'botright copen 3', 'topleft lopen 3', 'cwindow 3', 'help parity-topic', 'set helpheight=9 | help parity-topic', 'set helpheight=0 | help parity-topic',
    'sbuffer', '5split', '9vsplit', 'wincmd =', 'horizontal wincmd =', 'vertical wincmd =' }) do row(command, function() cmd(command) end) end
  for _, size in ipairs({ 1, 6, 0, -4, 500 }) do
    for _, call in ipairs({ 'nvim_win_set_height', 'nvim_win_set_width' }) do
      row(call .. size, function() vim.api[call](0, size) end)
      row(call .. size .. ' other', function() vim.api[call](fn.win_getid(fn.winnr('$')), size) end)
    end
    row('config' .. size, function() vim.api.nvim_win_set_config(0, { height = size, width = size + 8 }) end)
    row('split' .. size, function() vim.api.nvim_open_win(0, true, { split = 'left', width = size }) end)
    row('float' .. size, function()
      local float = vim.api.nvim_open_win(0, true, { relative = 'editor', row = 1, col = 1, width = 9, height = 3, border = 'shadow' })
      vim.api.nvim_win_set_height(float, size) vim.api.nvim_win_set_width(float, size) cmd('resize +2')
    end)
  end
end
cmd('set helpheight&')

-- The swap file.
fresh()
cmd('set updatecount=200 directory=' .. dir .. ' swapfile')
local function swap()
  local name = fn.swapname('%')
  return name:gsub('.*/', '') .. ' ' .. tostring(name ~= '' and fn.filereadable(name) == 1)
end
cmd('silent edit! ' .. dir .. '/swapped') add('swap', swap())
for _, command in ipairs({ 'setlocal noswapfile', 'setlocal swapfile', 'setglobal noswapfile', 'set noswapfile', 'set swapfile', 'set updatecount=0', 'setlocal swapfile', 'setlocal noswapfile', 'setlocal swapfile',
  'set updatecount=100', 'setlocal swapfile' }) do add(command, try(command), swap()) end
cmd('silent! %bwipeout!')

"""
FORMATS_AND_MOUSE = r"""
-- The formats of the status lines, every way to set one.
local formats = { '', '%f', '%f\\ %l', '%!1+1', '%', '%%', '%i', '%\\001', '%-', '%0', '%-20(', '%20(%l%)', '%(',
  '%)', '%(%f%)', '%{1}', '%{1', '%{%\\"a\\"%}', '%{%1', '%{%1}', '%{%1}%}', '%{%', '%{%}', '%{%{}%}', '%Tx', '%1Tx', '%#Error#x', '%#Error', '%*', '%1*a', '%9*a%*',
  '%=a%=b', '%<abc', '%-30.40f', '%5.f', '%.5f', '%@Fn@x%X', '%@Fn', '%s', '%C%s%l', '%=%l', '%é', '%j', '%&', 'plain',
  '%-9(%l%)', '%3(%l,%c%)', '%0(%l%)', '%99(x%)', '%-(x%)', '%99', '%3(%i%)', '%99(%l' }
for _, name in ipairs({ 'statusline', 'tabline', 'winbar', 'rulerformat', 'statuscolumn', 'titlestring', 'iconstring' }) do
  for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do
    fresh({ 'one', 'two' })
    cmd('set laststatus=2 showtabline=2 ruler title')
    for _, value in ipairs(formats) do
      local answer = try(set .. ' ' .. name .. '=' .. value)
      add(set, name, value, answer, try('redraw'), vim.go[name], vim.o[name], fn.winheight(0), fn.getwininfo(fn.win_getid())[1].textoff)
    end
    for _, command in ipairs({ name .. '&', name .. '<', name .. '=', name .. '+=x', name .. '-=x', name .. '^=y',
      name .. '?', 'no' .. name, name .. '!', name .. '&vim' }) do
      add(set, command, try(set .. ' ' .. command), vim.go[name], vim.o[name])
    end
    cmd('set ' .. name .. '&')
  end
  for _, value in ipairs({ '%i', '%{', '%(', 'ok %f', '%!1', '' }) do
    for _, how in ipairs({ {}, { scope = 'local' }, { scope = 'global' }, { win = 0 }, { buf = 0 } }) do
      local ok, err = pcall(vim.api.nvim_set_option_value, name, value, how)
      add('api', name, value, how, ok, ok or err, vim.go[name], vim.o[name])
    end
    local ok, err = pcall(function() vim.o[name] = value end)
    add('vim.o', name, value, ok, ok or tostring(err):match('E%d+:.*') or 'other', vim.o[name])
    add('let', name, value, try('let &' .. name .. ' = ' .. fn.string(value)), vim.o[name])
    local drawn, text = pcall(vim.api.nvim_eval_statusline, value, { maxwidth = 40 })
    add('eval', value, drawn, drawn and text or tostring(text))
    fn.writefile({ 'x', 'vim: set ' .. name .. '=' .. value:gsub('[ :]', '\\%0') .. ':' }, dir .. '/line')
    fresh()
    cmd('set modeline modelineexpr')
    add('modeline', name, value, try('edit ' .. dir .. '/line'), vim.o[name])
  end
  cmd('set ' .. name .. '&')
end
-- Every route to the check of a format gives the whole message.
local function message(ok, err) return ok or tostring(err):match('E%d+:.*') or tostring(err) end
for _, name in ipairs({ 'statusline', 'tabline', 'winbar', 'rulerformat', 'statuscolumn', 'titlestring' }) do
  for _, value in ipairs({ '%', '%i', 'a%\1', '%é', '%{', '%(', '%5!x', '%-!%i', '%!%i', '%5(%i%)' }) do
    local set = name .. '=' .. value
    for _, route in ipairs({
      { 'set twice', function() cmd('set ' .. name .. '=%i ' .. set) end },
      { 'set +=', function() cmd('set ' .. name .. '+=' .. value) end },
      { 'sandbox', function() cmd('sandbox set ' .. set) end },
      { 'silent!', function() vim.v.errmsg = '' cmd('silent! set ' .. set) error(vim.v.errmsg, 0) end },
      { 'OptionSet', function() cmd('autocmd OptionSet cmdheight ++once set ' .. set) cmd('set cmdheight=2') end },
      { 'let l:', function() cmd('let &l:' .. name .. ' = ' .. fn.string(value)) end },
      { 'let g:', function() cmd('let &g:' .. name .. ' .= ' .. fn.string(value)) end },
      { 'setwinvar', function() fn.setwinvar(0, '&' .. name, value) end },
      { 'setbufvar', function() fn.setbufvar('%', '&' .. name, value) end },
      { 'vim.go', function() vim.go[name] = value end },
      { 'vim.wo', function() vim.wo[name] = value end },
      { 'vim.opt', function() vim.opt[name] = value end },
      { 'nvim_set_option', function() vim.api.nvim_set_option(name, value) end },
      { 'nvim_win_set_option', function() vim.api.nvim_win_set_option(0, name, value) end },
      { 'nvim_exec2', function() vim.api.nvim_exec2('set ' .. set, {}) end },
      { 'nvim_cmd', function() vim.api.nvim_cmd({ cmd = 'set', args = { set } }, {}) end },
      { 'NUL', function() vim.api.nvim_set_option_value(name, 'a\0' .. value, {}) end },
    }) do
      cmd('set cmdheight=1')
      add('route', route[1], name, value, message(pcall(route[2])), vim.go[name], vim.o[name])
      cmd('set ' .. name .. '&')
    end
  end
end
cmd('set cmdheight&')
for _, value in ipairs({ 'a\0%i', '%\0', '%!\0%i', '\0', '%{\0}', '%\1', '%!%i', 'ab%l' }) do
  local ok, drawn = pcall(vim.api.nvim_eval_statusline, value, {})
  add('eval', (value:gsub('%z', '<NUL>')), ok, ok and drawn or tostring(drawn))
end
-- What the lines show.
fresh({ 'one', 'two', 'three' })
cmd('set laststatus=2 showtabline=2 ruler title')
local function row(at)
  local text = {}
  for column = 1, vim.o.columns do text[column] = fn.screenstring(at, column) end
  return (table.concat(text):gsub('%s+$', ''))
end
for _, command in ipairs({ 'set statusline=A%l/%L', 'setlocal statusline=B%=%c', 'setlocal statusline=', 'set tabline=T%N',
  'set tabline=%!2+3', 'set winbar=W%f', 'set winbar=%i', 'set winbar=', 'set statuscolumn=%l%s', 'set statuscolumn=%=%l|',
  'set statuscolumn=', 'set statusline&', 'set laststatus=0 rulerformat=%30(R%l%)', 'set rulerformat=%-9(r%l%)',
  'set rulerformat=%i', 'set rulerformat=%l,%c', 'set rulerformat&' }) do
  local answer = try(command)
  add('screen', command, answer, try('redraw!'), row(1), row(2), row(3), row(vim.o.lines - 1), row(vim.o.lines))
end
cmd('set laststatus& showtabline& tabline& winbar& statuscolumn& title&')
local float = vim.api.nvim_open_win(0, true, { relative = 'editor', row = 3, col = 3, width = 20, height = 3, style = 'minimal' })
for _, command in ipairs({ 'setlocal statusline=F%l', 'set statusline=G%l', 'setlocal statusline=', 'set statusline=' }) do
  local answer = try(command)
  add('float', command, answer, try('redraw!'), vim.wo.statusline, row(6), row(7), row(8))
end
vim.api.nvim_win_close(float, true)

-- The mouse wheel.
local steps = { 'ver:3,hor:6', 'ver:1', 'hor:2', 'ver:0', 'ver:0,hor:0', 'hor:0', '', 'ver:', 'ver', 'ver:x', 'hor:x', 'ver:-1',
  'ver:1,ver:2', 'ver:1,hor:2,ver:3', 'foo:1', 'ver:5,foo', 'hor:1,', ',ver:1', 'ver:99999999999999', 'ver:7,hor:9', 'ver:1x' }
fresh()
for i = 1, 200 do fn.setline(i, ('%3d '):format(i) .. ('abcdefghij'):rep(30)) end
cmd('set nowrap mouse=a')
local function wheel()
  local seen = {}
  for _, way in ipairs({ 'down', 'right', 'up', 'left' }) do
    vim.api.nvim_input_mouse('wheel', way, '', 0, 2, 5)
    cmd('call feedkeys("", "x")')
    while fn.getchar(1) ~= 0 do cmd('call feedkeys("\\<Ignore>", "x")') end
    local view = fn.winsaveview()
    seen[#seen + 1] = view.topline .. ',' .. view.leftcol
  end
  return table.concat(seen, ' ')
end
for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do
  for _, value in ipairs(steps) do
    add(set, 'mousescroll', value, try(set .. ' mousescroll=' .. value), vim.o.mousescroll, vim.go.mousescroll, wheel())
  end
  for _, command in ipairs({ 'mousescroll&', 'mousescroll<', 'mousescroll+=hor:3', 'mousescroll-=hor:3', 'mousescroll?' }) do
    add(set, command, try(set .. ' ' .. command), vim.o.mousescroll, wheel())
  end
end
for _, value in ipairs(steps) do
  local ok, err = pcall(vim.api.nvim_set_option_value, 'mousescroll', value, {})
  add('api mousescroll', value, ok, ok or err, vim.o.mousescroll, wheel())
end
cmd('set mousescroll& mouse& wrap&')

-- 'inccommand' and 'highlight'.
for _, name in ipairs({ 'inccommand', 'highlight', 'autochdir', 'icon' }) do
  local initial = vim.o[name]
  for _, set in ipairs({ 'set', 'setlocal', 'setglobal' }) do
    for _, value in ipairs({ 'split', 'nosplit', '', 'Split', 'splits', 'split,nosplit', 'nosplit,', 'x', '8:SpecialKey' }) do
      add(set, name, value, try(set .. ' ' .. name .. '=' .. value), vim.o[name] == initial or vim.o[name])
    end
    for _, command in ipairs({ name, 'no' .. name, name .. '!', name .. '&', name .. '<', name .. '+=x', name .. '-=x' }) do
      add(set, command, try(set .. ' ' .. command), vim.o[name] == initial or vim.o[name])
    end
  end
  for _, value in ipairs({ initial, 'split', 'x', '', true, 1 }) do
    local ok, err = pcall(vim.api.nvim_set_option_value, name, value, {})
    add('api', name, value == initial or value, ok, ok or err, vim.o[name] == initial or vim.o[name])
  end
  cmd('set ' .. name .. '&')
end

-- A child with a screen: its title, its icon and the preview of a command.
local socket = dir .. '/s'
cmd('enew')
local child = fn.jobstart({ vim.v.progpath, '--clean', '-n', '-i', 'NONE', '--listen', socket },
  { term = true, env = { VIMRUNTIME = vim.env.VIMRUNTIME } })
local term, channel = vim.api.nvim_get_current_buf(), 0
vim.wait(10000, function()
  local ok, id = pcall(fn.sockconnect, 'pipe', socket, { rpc = true })
  channel = ok and id or 0
  return channel ~= 0
end, 20)
local function ask(...) return vim.rpcrequest(channel, ...) end
local function shown()
  local last, since = nil, vim.uv.now()
  vim.wait(3000, function()
    local now = table.concat(vim.api.nvim_buf_get_lines(term, 0, -1, false), '/') .. '|' .. tostring(vim.b[term].term_title)
    if now ~= last then last, since = now, vim.uv.now() end
    return vim.uv.now() - since > 200
  end, 10)
  return last
end
ask('nvim_command', 'set title noswapfile | call setline(1, ["one two", "two three", "four"])')
shown()
for _, command in ipairs({ 'set titlestring=T%l', 'set titlestring=plain', 'set titlestring=%i', 'set titlestring=%(',
  'set titlestring=%{1+2}%%', 'set titlestring=%!2+3', 'setlocal titlestring=loc%L', 'set titlestring=', 'set notitle',
  'set title titlestring=again', 'set icon iconstring=I%l', 'set iconstring=%i', 'set noicon', 'set titlelen=5' }) do
  local ok, err = pcall(ask, 'nvim_command', command)
  add('title', command, ok, ok or tostring(err):match('E%d+:.*'), shown():match('|(.*)$'))
end
for _, value in ipairs({ 'split', 'nosplit', '' }) do
  ask('nvim_command', 'set inccommand=' .. value)
  ask('nvim_input', ':%s/two/XX')
  add('preview', value, (shown():gsub('|.*', '')))
  ask('nvim_input', '<C-r>=execute("set inccommand=nosplit")<CR>')
  add('set in the preview', value, (shown():gsub('|.*', '')))
  ask('nvim_input', '<Esc><Esc>')
  add('after', value, ask('nvim_get_option_value', 'inccommand', {}), (shown():gsub('|.*', '')))
end
fn.chanclose(channel)
fn.jobstop(child)
fn.jobwait({ child }, 5000)
cmd('silent! only! | enew! | set laststatus& ruler&')

"""
FINISH = r"""
fn.writefile(out, vim.env.PARITY_OUT)
cmd('qa!')
"""


def run(binary: Path, tmp: Path, tag: str, rows: str) -> list[str]:
    probe = tmp / "probe.lua"
    probe.write_text(PRELUDE + rows + FINISH, encoding="utf-8")
    out = tmp / f"{tag}.out"
    work = tmp / "work"
    (work / "help/doc").mkdir(parents=True)
    (work / "help/doc/parity.txt").write_text("*parity.txt* A page\n\n*parity-topic* text\n", encoding="utf-8")
    (work / "help/doc/tags").write_text("parity-topic\tparity.txt\t/*parity-topic*\n", encoding="utf-8")
    # Not `-l`: nvim 0.12.6 crashes when it draws the status lines after a message in that mode.
    done = subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out), PARITY_DIR=str(work)),
        cwd=tmp, timeout=300, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    shutil.rmtree(work)
    if not out.exists():
        return [f"<no output, {done.returncode}: {done.stderr.decode(errors='replace')[-600:]}>"]
    return out.read_text(encoding="utf-8", errors="replace").splitlines()


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = [], []
        for number, rows in enumerate((TABLES_AND_WINDOWS, FORMATS_AND_MOUSE)):
            got += run(rvi, tmp, f"rvi{number}", rows)
            want += run(ORACLE, tmp, f"nvim{number}", rows)
    bad = [i for i, (g, w) in enumerate(zip(got, want)) if g != w]
    for i in bad[:8]:
        print(f"  rvi:  {got[i][:700]}\n  nvim: {want[i][:700]}")
    if len(got) != len(want):
        print(f"  rows: rvi {len(got)}, nvim {len(want)}")
    if len(want) < 2000:
        print("  nvim stopped early:", want[-1][:700])
    print(f"option_derived_state_parity: {len(want) - len(bad)}/{len(want)} answers match")
    return 1 if bad or len(got) != len(want) or len(want) < 2000 else 0


if __name__ == "__main__":
    sys.exit(main())
