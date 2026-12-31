#!/usr/bin/env python3
"""The histories hold the same lines at the same numbers as in nvim: histadd() to histnr(), :history,
'history' that changes, the command line and its window walking through them, and ShaDa files.

Usage: python3 tests/history_lines_parity.py target/release/rvi
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
local fn = vim.fn
local kinds = { 'cmd', 'search', 'expr', 'input', 'debug' }
local state = 7
local function random(limit)
  state = (state * 48271) % 2147483647
  return state % limit
end
local function call(name, ...)
  if skips and name ~= 'histadd' and select(2, ...) == -2147483648 then return { true, name == 'histget' and '' or 0 } end
  local ok, value = pcall(fn[name], ...)
  return { ok, ok and value or tostring(value):gsub('^.-E(%d+)', 'E%1') }
end
local function dump(depth)
  local all = {}
  for _, kind in ipairs(kinds) do
    local row = { fn.histnr(kind), fn.histget(kind) }
    for index = -depth, depth do row[#row + 1] = fn.histget(kind, index) end
    all[kind] = row
  end
  all.list = fn.execute('history all')
  return all
end
local function clear()
  for _, kind in ipairs(kinds) do fn.histdel(kind) end
end

-- Names, prefixes, characters and wrong types.
for _, name in ipairs({ 'cmd', 'c', 'CMD', 'cmdx', ':', '/', '?', '=', '@', '>', '', 'all', 'se', 'x', 5, 1.5, {}, vim.empty_dict() }) do
  local key = 'name ' .. vim.inspect(name) .. ' '
  result[key .. 'add'] = call('histadd', name, 'text')
  result[key .. 'nr'] = call('histnr', name)
  result[key .. 'get'] = call('histget', name)
  result[key .. 'get 1'] = call('histget', name, 1)
  result[key .. 'del 1'] = call('histdel', name, 1)
  result[key .. 'del'] = call('histdel', name)
end
for _, item in ipairs({ 0, 1, -1, 99, -99, 2147483647, -2147483647, -2147483648, 4294967297, 1.5, '', 'a', '[', 'a\\|b', '\\%[', {}, true, vim.empty_dict() }) do
  clear()
  for _, text in ipairs({ 'a', 'b', 'c', 'a', 'x[y' }) do fn.histadd(':', text) end
  local key = 'item ' .. vim.inspect(item) .. ' '
  result[key .. 'get'] = call('histget', ':', item)
  result[key .. 'del'] = call('histdel', ':', item)
  result[key .. 'after'] = dump(6)
  result[key .. 'add'] = call('histadd', ':', item)
  result[key .. 'then'] = dump(6)
end

-- The last line goes by number, by pattern and as a whole: the numbers of the next lines differ.
for name, delete in pairs({
  number = function() return fn.histdel('/', -1) end,
  pattern = function() return fn.histdel('/', 'one') end,
  both = function() return fn.histdel('/', -1) + fn.histdel('/', 'one') end,
  bad = function() fn.histdel('/', -1) return call('histdel', '/', '\\(') end,
  whole = function() return fn.histdel('/') end,
}) do
  clear()
  fn.histadd('/', 'one')
  result['last ' .. name] = delete()
  result['last ' .. name .. ' gone'] = dump(3)
  fn.histadd('/', 'two')
  result['last ' .. name .. ' next'] = dump(3)
end

-- `//` in a range gives the last pattern with length zero: the whole pattern is looked up in the
-- history, but only that many bytes are added when the history does not have it.
for _, command in ipairs({ "1;//p", "1;\\/p", "1;\\&p", "$;??p", "1;/a/;//p", "keeppatterns 1;//p" }) do
  for _, known in ipairs({ false, true }) do
    clear()
    vim.api.nvim_buf_set_lines(0, 0, -1, true, { "a", "b", "a", "c", "a" })
    fn.cursor(1, 1)
    vim.cmd("let @/ = \"\" | s/a/a/")
    if not known then fn.histdel("/") end
    fn.histadd("/", "other")
    local key = "range " .. command .. tostring(known)
    result[key] = tostring(pcall(vim.cmd, command))
    -- :history of nvim shows a byte of the pattern behind the end of a line that is empty.
    result[key .. " lines"] = dump(3)
    if not known then result[key .. " lines"].list = nil end
  end
end

-- A long run of random changes, with a ring that is full, partly full, longer, shorter and empty.
clear()
local lengths = { 5, 8, 3, 0, 4, 12, 1, 2, 7 }
vim.o.history = 6
for step = 1, 700 do
  local kind = kinds[1 + random(2)]
  local action = random(12)
  local text = ('line%d'):format(random(14))
  local done
  if action < 6 then done = fn.histadd(kind, text)
  elseif action < 8 then done = fn.histdel(kind, random(30) - 10)
  elseif action < 9 then done = fn.histdel(kind, text .. '$')
  elseif action < 10 then done = fn.histdel(kind, 'line[' .. random(5) .. '-9]')
  elseif action < 11 and random(4) == 0 then vim.o.history = lengths[1 + random(#lengths)] fn.histadd('@', 'tick' .. step)
  elseif random(25) == 0 then done = fn.histdel(kind) end
  result['random ' .. step] = { done or 'none', dump(13) }
end

-- :history with every kind of range and argument.
vim.o.history = 20
clear()
for index = 1, 9 do
  for _, kind in ipairs(kinds) do fn.histadd(kind, kind .. index .. ('w'):rep(index * index * 2)) end
end
fn.histdel(':', 4)
for _, argument in ipairs({ '', 'cmd', 'c', ': 3', ': 3,5', ': -3,', ': ,3', ': -3,-2', ': -99,', ': 5,2', '/ 2', '? 2', 'all', 'all -1,',
  'a', 'al 2,3', '3,5', '-2,', 'xx', ': x', ': 3 x', 'cmd3', '= -1', '@', '>', ': 0', ': 0,-1', ': 99999999999' }) do
  for _, prefix in ipairs({ '', 'filter /w5/ ', 'filter! /5/ ' }) do
    result['list ' .. prefix .. argument] = { pcall(fn.execute, prefix .. 'history ' .. argument) }
  end
end
vim.o.history = 0
fn.histadd(':', 'none')
result['list zero'] = { pcall(fn.execute, 'history') }

-- The command line walks through the lines.
vim.o.history = 12
vim.cmd([[
  function! Record()
    call add(g:seen, [getcmdtype(), getcmdline(), getcmdpos()])
    return getcmdline()
  endfunction
  function! Change()
    call histadd(':', 'added') | call histdel(':', 2)
    return ''
  endfunction
]])
local walks = {
  '<Up>#', '<Up>#<Up>#', '<Up><Up><Up>#<Down>#', 'ec<Up>#<Up>#<Up>#<Down>#', 'zz<Up>#', '<Up><Down>#', 'ab<Left><Up>#<Down>#',
  'ab<S-Up>#<S-Up>#<S-Down>#<S-Down>#', '<C-p>#<C-p>#<C-n>#<C-n>#', '<PageUp>#<PageDown>#', '<Up><Up><Up><Up><Up><Up><Up><Up><Up>#<Down>#',
  '<Up><Up><C-R>=Change()<CR>#<Up>#<Down>#<Down>#', '<Down>#',
}
for _, kind in ipairs({ ':', '/', '?' }) do
  for index, walk in ipairs(walks) do
    clear()
    for _, text in ipairs({ 'echo 1', 'let x = 2', 'echo 3', 'a/b?c\\/d\\?e', 'echo 1' }) do
      fn.histadd(':', text)
    end
    vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'one two a/b?c three', 'four' })
    for _, search in ipairs({ '/two', '?a\\/b?', '/four/e', '?thr\\?ee', '/one' }) do
      pcall(fn.feedkeys, vim.keycode(search .. '<CR>'), 'tx')
    end
    vim.g.seen = {}
    pcall(fn.feedkeys, vim.keycode(kind .. walk:gsub('#', '<C-\\>eRecord()<CR>') .. '<Esc>'), 'tx')
    result['walk ' .. kind .. index] = { vim.g.seen, dump(9) }
  end
end
for _, kind in ipairs({ ':', '/', '?' }) do
  vim.g.window = {}
  pcall(fn.feedkeys, vim.keycode('q' .. kind .. [[:let g:window = getline(1, '$')<CR>:q<CR>]]), 'tx')
  result['window ' .. kind] = vim.g.window
end

-- Searches of a mapping: only the last one is kept. :keeppatterns adds none.
clear()
vim.cmd('nnoremap <F2> /one<CR>/two<CR>/four<CR>')
vim.cmd('nnoremap <F3> :s/one/one/<CR>:s/two/two/<CR>')
for index, keys in ipairs({ '<F2>', '<F2><F2>', '/three<CR><F2>', '<F3>', '<F2><F3><F2>', ':keeppatterns s/one/one/<CR>', ':s/one/one/<CR>', ':g/two/<CR>', '*', '#', 'n' }) do
  pcall(fn.feedkeys, vim.keycode(keys), 'mtx')
  result['mapping ' .. index] = dump(9)
end
fn.histdel('/', -1)
pcall(fn.feedkeys, vim.keycode('<F2>'), 'mtx')
result['mapping after delete'] = dump(9)

-- Lines of a ShaDa file, with fields that no version knows, merged by time with those of the editor.
local directory = vim.fs.dirname(vim.env.OUT)
vim.cmd([==[
  function! WriteEntries(path, entries)
    let bytes = 0z
    for [time; item] in a:entries
      let body = msgpackdump([item], 'B')
      let bytes += msgpackdump([4, time, len(body)], 'B') + body
    endfor
    call writefile(bytes, a:path)
  endfunction
  function! ReadEntries(path)
    let [rows, all] = [[], msgpackparse(readblob(a:path))]
    for index in range(0, len(all) - 1, 4)
      if all[index] == 4
        call add(rows, string([all[index + 1] > 5000 ? 'now' : all[index + 1], all[index + 3]]))
      endif
    endfor
    return rows
  endfunction
]==])
local entries = {
  { 10, 0, 'old' }, { 20, 0, 'shared', 'extra', { 1, 2 } }, { 30, 0, 'later', { a = 1 } }, { 25, 0, 'between' },
  { 30, 0, 'later' }, { 11, 1, 'slash', 47 }, { 12, 1, 'question', 63, 'more' }, { 13, 1, 'mine', 47 },
  { 4000, 0, ('long'):rep(300) }, { 14, 3, 'input' }, { 15, 2, '1+1' }, { 16, 0, '' }, { 17, 9, 'kind' },
}
vim.o.shada = "'10,:7,/7,@7"
for _, limit in ipairs({ 3, 7, 20 }) do
  for _, bang in ipairs({ '', '!' }) do
    vim.o.history = limit
    clear()
    fn.histadd(':', 'mine')
    fn.histadd(':', 'shared')
    fn.histadd('/', 'mine')
    fn.WriteEntries(directory .. '/old.shada', entries)
    local key = 'shada ' .. limit .. bang .. ' '
    result[key .. 'read'] = { pcall(fn.execute, 'rshada' .. bang .. ' ' .. directory .. '/old.shada') }
    result[key .. 'lines'] = dump(9)
    fn.delete(directory .. '/new.shada')
    vim.cmd('wshada! ' .. directory .. '/new.shada')
    result[key .. 'written'] = fn.ReadEntries(directory .. '/new.shada')
    result[key .. 'kept'] = dump(9)
    fn.histadd(':', 'after')
    fn.histadd(':', 'old')
    fn.WriteEntries(directory .. '/new.shada', entries)
    vim.cmd('wshada ' .. directory .. '/new.shada')
    result[key .. 'merged'] = fn.ReadEntries(directory .. '/new.shada')
    result[key .. 'end'] = dump(9)
  end
end
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    skips = "false"
    if sys.platform == "linux":
        # The answers of nvim on macOS stand in call().
        print("history_lines_parity: nvim is not asked for the history number -2147483648, which overflows and ends it on x86")
        skips = f"vim.v.progpath == [[{Path(oracle_path()).resolve()}]]"
    return 1 if compare(str(binary), oracle_path(), f"local skips = {skips}\n{MATRIX}") else 0


if __name__ == "__main__":
    sys.exit(main())
