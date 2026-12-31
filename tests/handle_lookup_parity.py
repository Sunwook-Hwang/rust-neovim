#!/usr/bin/env python3
"""Buffers and windows looked up by handle equal nvim: live, gone, never made, negative and huge handles."""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
vim.cmd('set noswapfile shada= hidden')
vim.cmd.cd(vim.fs.dirname(vim.env.OUT))
local a, f = vim.api, vim.fn
local function try(call, ...)
  local got = { pcall(call, ...) }
  if not got[1] then got[2] = tostring(got[2]):gsub('^.-:%d+: ', '') end
  return got
end
-- Everything the editor says about one handle, as a buffer and as a window.
local function ask(name, handle)
  local said = {
    buf_valid = try(a.nvim_buf_is_valid, handle),
    buf_loaded = try(a.nvim_buf_is_loaded, handle),
    buf_lines = try(a.nvim_buf_get_lines, handle, 0, -1, true),
    buf_name = try(function() return vim.fs.basename(a.nvim_buf_get_name(handle)) end),
    buf_option = try(a.nvim_get_option_value, 'buftype', { buf = handle }),
    buf_call = try(a.nvim_buf_call, handle, a.nvim_get_current_buf),
    buf_mark = try(a.nvim_buf_get_mark, handle, 'a'),
    b_scope = try(function() return vim.b[handle].changedtick ~= nil end),
    win_valid = try(a.nvim_win_is_valid, handle),
    win_cursor = try(a.nvim_win_get_cursor, handle),
    win_buf = try(a.nvim_win_get_buf, handle),
    win_option = try(a.nvim_get_option_value, 'wrap', { win = handle }),
    win_call = try(a.nvim_win_call, handle, a.nvim_get_current_win),
    w_scope = try(function() return vim.w[handle].nothing end),
    bufnr = try(f.bufnr, handle),
    bufname = try(f.bufname, handle),
    bufexists = try(f.bufexists, handle),
    bufloaded = try(f.bufloaded, handle),
    getbufline = try(f.getbufline, handle, 1),
    bufwinid = try(f.bufwinid, handle),
    getbufvar = try(f.getbufvar, handle, '&filetype', 'default'),
    win_id2win = try(f.win_id2win, handle),
    win_id2tabwin = try(f.win_id2tabwin, handle),
    winbufnr = try(f.winbufnr, handle),
    win_gettype = try(f.win_gettype, handle),
    getwinvar = try(f.getwinvar, handle, '&number', 'default'),
    win_execute = try(f.win_execute, handle, 'echo winnr()'),
  }
  for what, value in pairs(said) do result[name .. ' ' .. what] = vim.inspect(value) end
end
-- What changes the current buffer or window comes back to where it was.
local function go(name, handle)
  local buf, win = a.nvim_get_current_buf(), a.nvim_get_current_win()
  for _, step in ipairs({
    { 'win_gotoid', function() return f.win_gotoid(handle) end },
    { 'set_win', function() return a.nvim_set_current_win(handle) end },
    { 'set_buf', function() return a.nvim_set_current_buf(handle) end },
    { 'buffer', function() return vim.cmd('buffer ' .. handle) end },
    { 'win_set_buf', function() return a.nvim_win_set_buf(0, handle) end },
  }) do
    local what, call = step[1], step[2]
    local got = try(call)
    got.buf, got.win = a.nvim_get_current_buf(), a.nvim_get_current_win()
    result[name .. ' ' .. what] = vim.inspect(got)
    a.nvim_set_current_win(win)
    a.nvim_set_current_buf(buf)
  end
end

local first_buf, first_win = a.nvim_get_current_buf(), a.nvim_get_current_win()
local buf = a.nvim_create_buf(true, false)
vim.cmd('split')
local win = a.nvim_get_current_win()
a.nvim_set_current_win(first_win)
for _, handle in ipairs({
  0, first_buf, first_win, buf, win, 9999, 255, 256, -1, -2147483648, 2147483647, 2147483648, -2147483649, 4294967297,
}) do
  ask('handle ' .. handle, handle)
  go('handle ' .. handle, handle)
end

a.nvim_buf_delete(buf, { unload = true })
ask('unloaded', buf)
a.nvim_buf_delete(buf, { force = true })
a.nvim_win_close(win, true)
ask('wiped buffer', buf)
ask('closed window', win)
go('wiped buffer', buf)
go('closed window', win)
result['wiped twice'] = vim.inspect({ try(a.nvim_buf_delete, buf, {}), try(vim.cmd, 'bwipeout ' .. buf) })
result['closed twice'] = vim.inspect(try(a.nvim_win_close, win, true))

-- A number is given again: ":edit" takes over an empty buffer, a dummy buffer gives its number back.
vim.cmd('enew')
local empty = a.nvim_get_current_buf()
vim.cmd('edit reused_name')
result['empty buffer reused'] = vim.inspect({ a.nvim_get_current_buf() - empty, a.nvim_buf_is_valid(empty) })
f.writefile({ 'needle' }, 'found_1')
f.writefile({ 'other' }, 'found_2')
local before = a.nvim_create_buf(false, true)
vim.cmd('silent! vimgrep /needle/j found_1 found_2')
local after = a.nvim_create_buf(false, true)
result['numbers around vimgrep'] = vim.inspect({ after - before, #f.getqflist(), f.getqflist()[1].bufnr - before })
for handle = before, after + 1 do ask('around vimgrep ' .. handle, handle) end

-- Many numbers, every second one gone.
local many = {}
for i = 1, 1200 do
  many[i] = a.nvim_create_buf(false, true)
  if i % 2 == 0 then a.nvim_buf_delete(many[i], { force = true }) end
end
result['many buffers'] = vim.inspect({ vim.tbl_map(a.nvim_buf_is_valid, many), #a.nvim_list_bufs() })
local windows = {}
for i = 1, 300 do
  windows[i] = a.nvim_open_win(0, false, { relative = 'editor', row = 1, col = 1, width = 1, height = 1 })
  if i % 3 ~= 0 then a.nvim_win_close(windows[i], true) end
end
result['many windows'] = vim.inspect({ vim.tbl_map(a.nvim_win_is_valid, windows), #a.nvim_list_wins() })
for i = 3, 300, 3 do a.nvim_win_close(windows[i], true) end

-- The handle that an event is about, asked from inside the event.
local group = a.nvim_create_augroup('handles', {})
for _, event in ipairs({ 'BufAdd', 'BufEnter', 'BufLeave', 'BufWinLeave', 'BufHidden', 'BufUnload', 'BufDelete', 'BufWipeout' }) do
  a.nvim_create_autocmd(event, { group = group, callback = function(args)
    result['in ' .. event] = vim.inspect({
      valid = a.nvim_buf_is_valid(args.buf), loaded = a.nvim_buf_is_loaded(args.buf), nr = f.bufnr(args.buf) == args.buf,
      lines = try(a.nvim_buf_get_lines, args.buf, 0, -1, true), current = args.buf == a.nvim_get_current_buf(),
    })
  end })
end
for _, event in ipairs({ 'WinNew', 'WinEnter', 'WinLeave', 'WinClosed' }) do
  a.nvim_create_autocmd(event, { group = group, callback = function(args)
    local handle = event == 'WinClosed' and tonumber(args.match) or a.nvim_get_current_win()
    result['in ' .. event] = vim.inspect({
      valid = a.nvim_win_is_valid(handle), nr = f.win_id2win(handle), cursor = try(a.nvim_win_get_cursor, handle),
      buf = try(function() return a.nvim_win_get_buf(handle) == args.buf end), current = handle == a.nvim_get_current_win(),
    })
  end })
end
vim.cmd('new event_name')
win = a.nvim_get_current_win()
vim.cmd('bwipeout!')
result['after the events'] = vim.inspect({ a.nvim_win_is_valid(win), f.win_id2win(win) })
a.nvim_clear_autocmds({ group = group })

-- A hidden buffer gets a window of its own for a call; the handle ends with the call.
local hidden, seen = a.nvim_create_buf(false, true), nil
a.nvim_buf_call(hidden, function()
  seen = a.nvim_get_current_win()
  result['autocommand window'] = vim.inspect({ a.nvim_win_is_valid(seen), a.nvim_get_current_buf() == hidden, f.win_gettype() })
end)
ask('autocommand window later', seen)
a.nvim_buf_call(hidden, function()
  result['autocommand window again'] = vim.inspect({ a.nvim_get_current_win() - seen, a.nvim_win_is_valid(seen) })
end)

-- Wiping the buffer and closing the window from inside a call on them.
local doomed = a.nvim_create_buf(true, false)
result['wiped in its call'] = vim.inspect({
  try(a.nvim_buf_call, doomed, function() a.nvim_buf_delete(doomed, { force = true }) return a.nvim_buf_is_valid(doomed) end),
  a.nvim_buf_is_valid(doomed),
})
vim.cmd('split')
win = a.nvim_get_current_win()
a.nvim_set_current_win(first_win)
result['closed in its call'] = vim.inspect({
  try(a.nvim_win_call, win, function() a.nvim_win_close(win, true) return a.nvim_win_is_valid(win) end),
  a.nvim_win_is_valid(win), #a.nvim_list_wins(),
})
vim.cmd('tabnew')
win = a.nvim_get_current_win()
vim.cmd('tabclose')
ask('window of a closed tab page', win)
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
