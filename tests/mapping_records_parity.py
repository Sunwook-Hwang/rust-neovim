#!/usr/bin/env python3
"""Mappings and abbreviations are made, listed, found, saved, written and used like in nvim: in all
modes, with every flag, with special keys and bytes, and when the mapping that runs removes itself or
its buffer.

Usage: python3 tests/mapping_records_parity.py target/release/rvi
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
local fn, api = vim.fn, vim.api
local function safe(text)
  return (tostring(text):gsub('[^ -~\n]', function(byte) return ('<%02x>'):format(byte:byte()) end))
end
local dir = fn.fnamemodify(vim.env.OUT, ':h')
vim.cmd([==[
  set noswapfile nomore cpo&vim timeoutlen=60 maxmapdepth=60
  function! Try(command)
    let v:errmsg = ''
    try
      let text = execute(a:command)
      return string([text, v:errmsg])
    catch
      return substitute(v:exception, '^Vim\%((\a\+)\)\=:', '', '')
    endtry
  endfunction
  function! Call(name, args)
    let v:errmsg = ''
    try
      return string([call(a:name, a:args), v:errmsg])
    catch
      return substitute(v:exception, '^Vim\%((\a\+)\)\=:', '', '')
    endtry
  endfunction
  function! Clear()
    mapclear | mapclear! | lmapclear | tmapclear | abclear
    mapclear <buffer> | mapclear! <buffer> | lmapclear <buffer> | tmapclear <buffer> | abclear <buffer>
  endfunction
]==])
local modes = { 'n', 'v', 'x', 's', 'o', 'i', 'c', 'l', 't', '', '!', 'ia', 'ca' }
-- Without what differs between two editors: the numbers of functions and scripts, and the directory.
local function plain(text)
  text = safe(text):gsub('<lambda>%d+', '<lambda>'):gsub('<Lua %d+: [^>]*>', '<Lua>'):gsub(vim.pesc(fn.fnamemodify(dir, ':~')), 'DIR')
  -- nvim has read more scripts before the one here.
  return (text:gsub('<SNR>%d+_(%w*) *', '<SNR>_%1 '):gsub('<80><fd>R%d+_', '<80><fd>R_'):gsub("(['\"]?sid['\"]?[:=]? =? ?)[1-9]%d*", '%1N'))
end
local function state(name)
  local rows = {}
  for _, command in ipairs({ 'map', 'map!', 'lmap', 'tmap', 'abbreviate', 'verbose map', 'map a', 'imap <buffer>', 'nmap <buffer> g', 'iabbrev <buffer>', 'unmap', 'nmap <C-i>' }) do
    rows[#rows + 1] = command .. ' ' .. plain(fn.Try(command))
  end
  rows[#rows + 1] = plain(fn.Call('maplist', {}))
  rows[#rows + 1] = plain(fn.Call('maplist', { 1 }))
  for _, mode in ipairs(modes) do
    for _, buffer in ipairs({ false, 0 }) do
      local ok, found = pcall(buffer and function(m) return api.nvim_buf_get_keymap(0, m) end or api.nvim_get_keymap, mode)
      for _, map in ipairs(ok and found or {}) do if map.callback then map.callback = map.callback() end end
      rows[#rows + 1] = mode .. plain(vim.inspect(found))
    end
  end
  fn.writefile({}, dir .. '/exrc')
  rows[#rows + 1] = plain(fn.Try('mkexrc! ' .. dir .. '/exrc'))
  local written = {}
  for _, line in ipairs(fn.readfile(dir .. '/exrc')) do
    if line:find('map') or line:find('abb') or line:find('cpo') then written[#written + 1] = line end
  end
  rows[#rows + 1] = plain(table.concat(written, '\n'))
  for at, row in ipairs(rows) do result[name .. ' ' .. at] = row end
end

-- Every command, flag and left side.
local commands = { 'map', 'nmap', 'vmap', 'xmap', 'smap', 'omap', 'map!', 'imap', 'cmap', 'lmap', 'tmap', 'noremap', 'nnoremap', 'inoremap', 'noremap!', 'tnoremap', 'iabbrev', 'cabbrev', 'abbreviate', 'noreabbrev' }
local flags = { '', '<buffer>', '<nowait>', '<silent>', '<script>', '<expr>', '<unique>', '<buffer><unique>', '<buffer> <nowait> <silent> <expr>', '<special>' }
for _, command in ipairs(commands) do
  fn.Clear()
  for at, flag in ipairs(flags) do
    local lhs = command:find('abb') and 'ab' .. at or 'g' .. at
    result['set ' .. command .. at] = safe(fn.Try(('%s %s %s <C-a>x\128<lt>y'):format(command, flag, lhs)))
  end
  -- Again, over what is there.
  for at, flag in ipairs(flags) do
    local lhs = command:find('abb') and 'ab' .. at or 'g' .. at
    result['again ' .. command .. at] = safe(fn.Try(('%s %s %s other|'):format(command, flag, lhs)))
  end
  state('state ' .. command)
end

local keys = { '<C-i>', '<Tab>', '<C-c>', '<C-m>', '<M-x>', '<C-S-Left>', '<S-F3>', '<Space>', '<Bar>', '<lt>x', '<Nul>', '<C-@>', '<Plug>(a)', '\128', '\255', '한', 'e\204\129', '<Leader>q', '<LocalLeader>q', '\22|', 'a\22 b', '\\<Tab>', '<D-a>', '<Esc>[', ('x'):rep(50), ('x'):rep(51), ('<C-i>'):rep(20), ('y'):rep(300), '<t_ab>', '<Char-0x20ac>', '<nop>', '#i', 'i#', '#', 'foo.', 'a.b', '.a', 'ab한', '<C-[>', 'x\\y' }
for _, cpo in ipairs({ 'aABceFs_', 'aAceFs_' }) do
  vim.o.cpo = cpo
  vim.g.mapleader = cpo == 'aABceFs_' and '<C-x>' or nil
  for _, prefix in ipairs({ '', 'l', 'i' }) do
    fn.Clear()
    for at, key in ipairs(keys) do
      local name = ('%s %s %d '):format(cpo, prefix, at)
      result[name .. 'map'] = safe(fn.Try(prefix .. 'map ' .. key .. ' ' .. key .. 'z'))
      result[name .. 'nop'] = safe(fn.Try(prefix .. 'map <buffer> ' .. key .. ' <Nop>'))
      if at < 24 or at > 31 then result[name .. 'abb'] = safe(fn.Try('iabbrev ' .. key .. ' long')) end
      for _, mode in ipairs({ '', 'n', 'l', 'i', 'v', 'z' }) do
        for _, name_of in ipairs({ 'maparg', 'mapcheck' }) do
          result[name .. mode .. name_of] = plain(fn.Call(name_of, { key, mode })) .. plain(fn.Call(name_of, { key, mode, 1 }))
        end
        result[name .. mode .. 'dict'] = plain(fn.Call('maparg', { key, mode, 0, 1 }))
        result[name .. mode .. 'hasmapto'] = plain(fn.Call('hasmapto', { key .. 'z', mode })) .. plain(fn.Call('hasmapto', { key }))
      end
    end
    state('keys ' .. cpo .. prefix)
    -- mapset() of what maparg() and maplist() gave.
    local saved, short = fn.maplist(), fn.maplist(1)
    fn.Clear()
    for at, map in ipairs(vim.list_extend(saved, short)) do
      result[('mapset %s%s %d'):format(cpo, prefix, at)] = plain(fn.Call('mapset', { map }))
    end
    state('mapset ' .. cpo .. prefix)
    for at, key in ipairs(keys) do
      result[('unmap %s%s %d'):format(cpo, prefix, at)] = safe(fn.Try(prefix .. 'unmap ' .. key)) .. safe(fn.Try(prefix .. 'unmap <buffer> ' .. key))
        .. safe(fn.Try('iunabbrev ' .. key)) .. safe(fn.Try(prefix .. 'unmap ' .. key .. 'z'))
    end
    state('unmapped ' .. cpo .. prefix)
  end
end
vim.g.mapleader = nil
vim.cmd('set cpo&vim')

-- Mappings of a script.
fn.Clear()
fn.writefile({ 'nnoremap <SID>a ix<Esc>', 'nnoremap <script> q <SID>a', 'nmap <silent> w <SID>a', 'imap <expr> <SID>e "x"', 'imap <script><expr> e "<SID>e"', 'iabbrev <script> ab <SID>e', 'abbreviate <buffer> cd <SID>' }, dir .. '/sid.vim')
vim.cmd.source(dir .. '/sid.vim')
state('script')
result['no script'] = safe(fn.Try('map <SID>a b')) .. safe(fn.Try('map a <SID>b')) .. plain(fn.Call('maparg', { '<SID>a' }))

-- Wrong arguments.
fn.Clear()
vim.cmd('nmap a b | iabbrev c d')
local some = { '', 'a', 1, {}, vim.empty_dict(), vim.NIL, true, 1.5 }
-- mapset() takes keys that :map refuses for their length (#709).
fn.Clear()
for _, length in ipairs({ 49, 50, 51, 63, 64, 65, 66, 130 }) do
  for _, part in ipairs({ 'q', '\u{e9}', '<F2>' }) do
    local keys = api.nvim_replace_termcodes(part, true, true, true)
    keys = keys:rep(math.ceil(length / #keys))
    for _, flags in ipairs({ 'tx', 'x' }) do
      local name = ('long %d %s %s'):format(length, part, flags)
      vim.cmd('silent %delete')
      result[name] = plain(fn.Call('mapset', { 'n', 0, { lhs = 'q', lhsraw = keys, rhs = 'ihello<Esc>', buffer = 0 } }))
      api.nvim_feedkeys(keys, flags, false)
      result[name .. ' text'] = safe(table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '\n'))
      api.nvim_feedkeys(keys:sub(1, #keys - #keys / math.ceil(length / #keys)) .. 'iz', flags, false)
      result[name .. ' part'] = safe(table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '\n'))
      fn.Clear()
    end
  end
end
for _, name in ipairs({ 'maparg', 'mapcheck', 'hasmapto', 'maplist', 'mapset' }) do
  for first, one in ipairs(some) do
    result[('%s %d'):format(name, first)] = plain(fn.Call(name, { one }))
    for second, two in ipairs(some) do
      result[('%s %d %d'):format(name, first, second)] = plain(fn.Call(name, { one, two }))
      result[('%s %d %d d'):format(name, first, second)] = plain(fn.Call(name, { one, two, vim.empty_dict() }))
      result[('%s %d %d f'):format(name, first, second)] = plain(fn.Call(name, { 'a', 'n', one, two }))
    end
  end
end
local full = fn.maparg('a', 'n', 0, 1)
for _, key in ipairs({ 'lhs', 'lhsraw', 'rhs', 'mode', 'abbr', 'sid', 'lnum', 'expr', 'noremap', 'script', 'buffer', 'desc', 'nowait', 'silent', 'replace_keycodes', 'lhsrawalt', 'callback' }) do
  for at, value in ipairs(some) do
    fn.Clear()
    local map = vim.deepcopy(full)
    map[key] = value
    result[('mapset %s %d'):format(key, at)] = plain(fn.Call('mapset', { map })) .. plain(fn.Call('mapset', { 'n', 0, map })) .. plain(fn.Call('maplist', {}))
  end
  fn.Clear()
  local map = vim.deepcopy(full)
  map[key] = nil
  result['mapset without ' .. key] = plain(fn.Call('mapset', { map })) .. plain(fn.Call('mapset', { 'i', false, map })) .. plain(fn.Call('maplist', {}))
end
-- A value of the wrong type and a missing one: which of them is told first.
for _, key in ipairs({ 'mode', 'abbr', 'lhs', 'lhsraw', 'rhs', 'lhsrawalt', 'callback', 'noremap', 'desc' }) do
  for _, missing in ipairs({ 'mode', 'abbr', 'lhs', 'lhsraw', 'rhs' }) do
    for at, value in ipairs(some) do
      local map = vim.deepcopy(full)
      map[key] = value
      if missing ~= key then map[missing] = nil end
      fn.Clear()
      result[('mapset %s %d without %s'):format(key, at, missing)] = plain(fn.Call('mapset', { map })) .. plain(fn.Call('mapset', { 'n', 0, map })) .. plain(fn.Call('maplist', {}))
    end
  end
end

-- The API. nvim does not end with a NUL in a side.
fn.Clear()
local function try(name, ...)
  local done = { pcall(...) }
  for at, value in ipairs(done) do done[at] = plain(type(value) == 'table' and vim.inspect(value) or value) end
  result['api ' .. name] = table.concat(done, ' ')
end
local called = 0
for at, options in ipairs({ {}, { noremap = true }, { expr = true, replace_keycodes = true }, { replace_keycodes = true }, { unique = true }, { desc = 'a\nb한' }, { desc = '' }, { script = true, nowait = true, silent = true }, { callback = function() called = called + 1 return '<Esc>' end }, { callback = function() end, desc = 'fun', expr = true } }) do
  for _, mode in ipairs({ 'n', '', '!', 'ia', 'ca', '!a', 'v', 'nn', 'i ', 'map', 'x' }) do
    for _, lhs in ipairs({ 'q' .. at, '', '<C-i>' .. at, ('z'):rep(51) }) do
      for _, rhs in ipairs({ 'w', '', '<Nop>', '<lt>x\128' }) do
        local name = table.concat({ at, mode, lhs, rhs }, ' ')
        try('set ' .. safe(name), api.nvim_set_keymap, mode, lhs, rhs, options)
        try('set buffer ' .. safe(name), api.nvim_buf_set_keymap, 0, mode, lhs, rhs, options)
      end
    end
  end
  try('set no buffer' .. at, api.nvim_buf_set_keymap, 999, 'n', 'a', 'b', options)
end
state('api')
for _, mode in ipairs({ 'n', 'i', '', 'ia', 'zz' }) do
  for _, lhs in ipairs({ 'q1', 'q9', 'none', '', ('z'):rep(51), '<C-i>1' }) do
    try('del ' .. mode .. lhs, api.nvim_del_keymap, mode, lhs)
    try('del buffer ' .. mode .. lhs, api.nvim_buf_del_keymap, 0, mode, lhs)
  end
end
state('api deleted')

-- Completion of left sides.
for _, line in ipairs({ 'map ', 'nmap q', 'imap <', 'unmap <buffer> ', 'iabbrev ', 'map <buffer><u', 'iunabbrev q', 'nunmap <C' }) do
  result['complete ' .. line] = safe(vim.inspect(fn.getcompletion(line, 'cmdline')))
end

-- Mappings at work.
vim.cmd([==[
  let g:log = []
  function! Log(...)
    call add(g:log, a:000 + [mode(1), v:char, line('.'), col('.')])
    return a:1
  endfunction
  function! Unmap(keys, text)
    exe 'silent! unmap' a:keys
    exe 'silent! unmap! ' a:keys
    exe 'silent! iunabbrev' a:keys
    return a:text
  endfunction
  function! Remap(keys, text)
    exe 'map!' a:keys 'new'
    exe 'map' a:keys 'inew'
    call garbagecollect(1)
    return a:text
  endfunction
  function! Wipe(text)
    bwipe!
    return a:text
  endfunction
  function! Move(text)
    call cursor(1, 1)
    return a:text
  endfunction
]==])
local runs = {
  { 'nmap x ix<Esc>', 'x' }, { 'nnoremap x ix<Esc>', 'xx' }, { 'nmap x xp', 'x' }, { 'nmap x yx', 'x' }, { 'nmap a b|nmap b a', 'a' },
  { 'imap ab X|imap abc Y', 'iab' }, { 'imap ab X|imap abc Y', 'iabc' }, { 'imap ab X|imap abc Y', 'iabd' }, { 'imap ab X|imap <buffer><nowait> a N', 'iabc' },
  { 'imap <buffer> ab L|imap ab G', 'iab' }, { 'imap <expr> q Log("한")', 'iq' }, { 'imap <expr> q "\\<Left>\\x80z"', 'iabq' },
  { 'imap <expr> q Unmap("q", "gone")', 'iqq' }, { 'imap <expr> q Remap("q", "old")', 'iqq' }, { 'nmap <expr> q Unmap("q", "ix")', 'q' },
  { 'inoremap <buffer><expr> q Wipe("w")', 'iqq' }, { 'nnoremap <buffer> q :bwipe!<CR>ix', 'q' }, { 'nmap <expr> q Move("ix")', 'Gq' },
  { 'imap <expr> q execute("throw 5")', 'iaqb' }, { 'imap <expr> q nofunction()', 'iaqb' }, { 'imap <expr> q ""', 'iaqb' }, { 'imap <expr> q 12', 'iaqb' },
  { 'cmap <expr> q nofunction()', ':let g:line = "aqb"<CR>' }, { 'cmap q <Home>\\|let g:c=1\\|<End>', ':"aqb<CR>' },
  { 'vmap q d', 'vlq' }, { 'xmap q d|smap q R', 'gh<Right>q' }, { 'vmap q dx', 'ghq' }, { 'omap q w', 'dq' }, { 'omap <expr> q Log("$")', 'cqz' },
  { 'imap <Tab> T', 'i<Tab><C-i>' }, { 'imap <C-i> T|imap <Tab> U', 'i<Tab><C-i>' }, { 'imap <C-c> C', 'i<C-c>' }, { 'imap <buffer> <C-c> C', 'i<C-c>' },
  { 'imap 한 K', 'i한글' }, { 'imap \195 BAD', 'i\195\169' }, { 'imap <M-x> M|imap <C-S-Left> L', 'i<M-x><C-S-Left>' }, { 'imap <Nul> N', 'i<C-@>' },
  { 'imap <Plug>(p) P|imap q <Plug>(p)<Plug>(none)', 'iq' }, { 'inoremap <script> q <Plug>(p)x', 'iq' }, { 'imap q <Cmd>call Log("cmd")<CR>z', 'iq' },
  { 'iabbrev ab long', 'iab ab<Esc>' }, { 'iabbrev <buffer> ab here|iabbrev ab long', 'iab.' }, { 'iabbrev <expr> ab Log("E")', 'iab ' }, { 'iabbrev <expr> ab Unmap("ab", "E")', 'iab ab ' },
  { 'iabbrev <expr> ab Wipe("E")', 'iab x' }, { 'iabbrev #i #include', 'i#i x#i ' }, { 'iabbrev 한 K', 'i한 a한 ' }, { 'iabbrev ab a<Left>b', 'ixab<CR>ab<C-]>' }, { 'inoreabbrev ab ab ab', 'iab ' },
  { 'iabbrev ab long', 'iab<C-v> ab<Left> ' }, { 'cabbrev ab let g:c = 5', ':ab<CR>' }, { 'iabbrev \128x K', 'i\128x ' }, { 'iabbrev e\204\129 K', 'ie\204\129 ' }, { 'iabbrev ab <Nop>', 'iab ' },
  { 'nmap q ix<Esc>', '3q.' }, { 'nmap q <Nop>', 'qx' }, { 'imap q <Nop>', 'iaqb' }, { 'nmap <expr> . repeat("x", 2)', '.' }, { 'nnoremap qq ix<Esc>', 'qqq' },
  { 'lmap a B|set iminsert=1', 'iaa<Esc>ra' }, { 'lmap a B|imap B C|set iminsert=1', 'ia' }, { 'lmap <expr> a Log("Z")|set iminsert=1', 'iab<Esc>fa' }, { 'set langmap=xi,한x', 'xab<Esc>한' }, { 'set langmap=ab;xy|nmap x iX<Esc>', 'a' },
  { 'let @q = "ix\\<Esc>j"', '5@q@@' }, { 'nmap w ix<Esc>', 'qrww<Esc>q@r2@r' }, { 'let @q = "\\x80\\xfd5iq\\x80kl"', '@q' }, { 'imap q \22128\22000\22u1f600', 'iq' }, { 'nmap <expr> q "\\x80kr\\x80\\xfeXx"', 'q' },
}
local lines = { 'one two three', 'ab ab', '한글 text', '\ttab', 'last' }
for at, run in ipairs(runs) do
  if vim.env.TRACE then io.stderr:write(at, ' ', run[2], '\n') end
  for _, mode in ipairs({ 'tx', 'x', 'nx', 'xi', 'txs' }) do
    vim.cmd('silent! only! | enew! | set iminsert=0 langmap= | let g:log = [] | let g:c = 0')
    fn.Clear()
    api.nvim_buf_set_lines(0, 0, -1, false, lines)
    fn.cursor(2, 1)
    local setup = {}
    for _, command in ipairs(vim.split(run[1], '|')) do setup[#setup + 1] = safe(fn.Try(command)) end
    if at == 23 then setup = safe(fn.Try(run[1])) end
    vim.v.errmsg = ''
    local ok, message = pcall(api.nvim_feedkeys, api.nvim_replace_termcodes(run[2], true, true, true), mode, true)
    local now = fn.mode(1)
    vim.cmd('stopinsert')
    result[('run %d %s'):format(at, mode)] = safe(vim.inspect({
      setup, ok, ok or message, vim.v.errmsg, now, api.nvim_buf_get_lines(0, 0, -1, false), fn.getpos('.'), vim.g.log, vim.g.c, fn.getreg('r'), fn.maparg('q', 'i'), vim.bo.modified,
    }))
    api.nvim_feedkeys(vim.keycode('<Esc><Esc>'), 'nx', true)
  end
end
result.called = called
-- A Lua function goes with its mapping.
fn.Clear()
local alive = setmetatable({}, { __mode = 'v' })
for at = 1, 4 do
  alive[at] = function() return at end
  api.nvim_set_keymap('n', 'q' .. at, '', { callback = alive[at] })
end
vim.cmd('nunmap q1|nmap q2 x')
local saved = fn.maparg('q3', 'n', 0, 1)
vim.cmd('nunmap q3')
fn.mapset(saved)
collectgarbage() collectgarbage()
result.alive = { alive[1] == nil, alive[2] == nil, alive[3] ~= nil, alive[4] ~= nil }
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    return 1 if compare(str(binary), oracle_path(), MATRIX) else 0


if __name__ == "__main__":
    sys.exit(main())
