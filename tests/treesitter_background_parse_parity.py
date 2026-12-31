#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""LanguageTree:parse(range, callback) on large buffers, which rvim parses on a thread, is that of nvim (#895).

What nvim 0.12.6 decides by the time that a parse takes is asked with a 'redrawtime' that is far below or
far above it. The cases: the error 'TIMEOUT' and what is left of the trees then, the next parse after it,
parse(false), parse(true) and parse(ranges), several callers for one or for different ranges, the order of
the callbacks, a callback that raises or parses again, a change of the text and a wiped, unloaded or
invalidated buffer in the middle, and small texts, which are parsed before parse() returns.

usage: treesitter_background_parse_parity.py <binary> [case...]
"""

import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
vim.opt.runtimepath:append(vim.env.PARSER_RTP)
vim.o.swapfile = false
local api, uv = vim.api, vim.uv
if vim.env.SHIM then dofile(vim.env.SHIM) end
local out = {}
local function put(...)
  local t = { ... }
  for i = 1, select('#', ...) do t[i] = type(t[i]) == 'string' and t[i] or vim.inspect(t[i], { newline = '', indent = '' }) end
  out[#out + 1] = table.concat(t, ' ', 1, select('#', ...))
end
local function lua_lines(n)
  local lines = {}
  for i = 1, n do lines[i] = ('local x%d = {a = %d, b = "%d"} -- c'):format(i, i, i + 1) end
  return lines
end
local function vim_lines(n)
  local lines = {}
  for i = 1, n / 3 do vim.list_extend(lines, { 'let x' .. i .. ' = 1', 'lua print(' .. i .. ', "a")', '" c' }) end
  return lines
end
local function buf(lines)
  local b = api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(b, 0, -1, false, lines)
  return b
end
-- What a parser has: the number of trees, and how much they and those of its children cover.
local function state(p)
  local all = {}
  local function walk(lt, name)
    local n, last = 0, 0
    for _, tree in pairs(lt:trees()) do
      n = n + 1
      last = math.max(last, (select(3, tree:root():range())))
    end
    all[#all + 1] = ('%s %d %d %s'):format(name, n, last, tostring(lt:is_valid(true)))
    for lang, child in vim.spairs(lt:children()) do walk(child, name .. '/' .. lang) end
  end
  walk(p, p:lang())
  return table.concat(all, ', ')
end
local LONG, SHORT = 100000, 15
local big, middle = 60000, 9000
local function note(name, more)
  return function(err, trees)
    put('callback', name, err, trees and vim.tbl_count(trees))
    if more then more(err, trees) end
  end
end
local function wait(f, ms) put('waited', (vim.wait(ms or 30000, f, 1))) end
local function count(n) local was = #out return function() local k = 0 for i = was + 1, #out do if out[i]:find('^callback') then k = k + 1 end end return k >= n end end
local C = {}

for name, range in pairs({ no = false, all = true, one = { 10, 20 }, list = { { 0, 5 }, { 100, 200 } } }) do
  C['timeout_' .. name] = function()
    vim.o.redrawtime = SHORT
    local p = vim.treesitter.get_parser(buf(lua_lines(big)), 'lua')
    local done = count(1)
    p:parse(range, note('a'))
    wait(done) put(state(p))
    -- The time of the next one begins at 0.
    vim.o.redrawtime = LONG
    done = count(1)
    put('returned', (p:parse(range, note('b'))))
    wait(done) put(state(p))
    put(vim.tbl_count(p:parse(true))) put(state(p))
  end
  C['long_' .. name] = function()
    vim.o.redrawtime = LONG
    for _, lines in ipairs({ lua_lines(middle), vim_lines(middle) }) do
      local p = vim.treesitter.get_parser(buf(lines), lines[1]:match('^let') and 'vim' or 'lua')
      local done = count(1)
      put('returned', (p:parse(range, note('a'))))
      wait(done) put(state(p))
      put('again', vim.tbl_count(p:parse(range, note('b')) or {}))
      put(state(p))
    end
  end
end
-- nvim goes on with a parse that ran out of time: enough of them get to the end.
function C.goes_on()
  vim.o.redrawtime = 6
  local p = vim.treesitter.get_parser(buf(lua_lines(big)), 'lua')
  local ended, tries = false, 0
  while not ended and tries < 2000 do
    local came = false
    p:parse(false, function(err) came, ended = true, err == nil end)
    vim.wait(30000, function() return came end, 1)
    tries = tries + 1
  end
  put(ended, tries > 1, state(p))
end
function C.sync_after_timeout()
  vim.o.redrawtime = SHORT
  local p = vim.treesitter.get_parser(buf(lua_lines(big)), 'lua')
  local done = count(1)
  p:parse(true, note('a')) wait(done)
  put(vim.tbl_count(p:parse(true)), state(p))
end
function C.edit_after_timeout()
  vim.o.redrawtime = SHORT
  local b = buf(lua_lines(big))
  local p = vim.treesitter.get_parser(b, 'lua')
  local done = count(1)
  p:parse(false, note('a')) wait(done)
  api.nvim_buf_set_lines(b, 5, -1, false, { 'local y = 1' })
  done = count(1)
  p:parse(false, note('b')) wait(done) put(state(p))
end
function C.same_range()
  vim.o.redrawtime = LONG
  local p = vim.treesitter.get_parser(buf(lua_lines(middle)), 'lua')
  local done = count(5)
  for i = 1, 5 do put('returned', (p:parse(false, note(i)))) end
  wait(done) put(state(p))
end
function C.same_range_timeout()
  vim.o.redrawtime = SHORT
  local p = vim.treesitter.get_parser(buf(lua_lines(big)), 'lua')
  local done = count(5)
  for i = 1, 5 do p:parse(true, note(i)) end
  wait(done) put(state(p))
end
-- Which of several ranges ends first is up to the time of the steps: sorted. Only without children: nvim
-- can lose regions of them here, see treesitter_parse_in_flight_parity.py.
local function several(redrawtime, lines, lang)
  return function()
    vim.o.redrawtime = redrawtime
    local p = vim.treesitter.get_parser(buf(lines), lang)
    local n = 0
    for i, range in ipairs({ false, true, { 0, 9 }, { 50, 90 }, { { 1, 2 }, { 600, 700 } } }) do
      put('returned', (p:parse(range, function(err, trees) n = n + 1 out[#out + 1] = ('ended %d %s %s'):format(i, tostring(err), tostring(trees and vim.tbl_count(trees))) end)))
    end
    wait(function() return n == 5 end)
    table.sort(out)
    put(state(p))
  end
end
C.several = several(LONG, lua_lines(middle), 'lua')
C.several_timeout = several(SHORT, lua_lines(big), 'lua')
function C.callback_raises()
  vim.o.redrawtime = LONG
  local p = vim.treesitter.get_parser(buf(lua_lines(middle)), 'lua')
  local q = vim.treesitter.get_parser(buf(lua_lines(middle)), 'lua')
  local done = count(2)
  p:parse(false, note('a', function() error('from the callback', 0) end))
  q:parse(false, note('b'))
  p:parse(false, note('c'))
  wait(done, 5000) vim.wait(50)
  table.sort(out)
  local text = vim.fn.execute('messages')
  put(text:gsub('\nstack traceback.*', ''):gsub('[^\n]*/', ''))
  put('later', p:parse(false, note('d')) ~= nil, state(p), state(q))
end
function C.callback_parses()
  vim.o.redrawtime = LONG
  local p = vim.treesitter.get_parser(buf(vim_lines(middle)), 'vim')
  local done = count(3)
  p:parse(false, note('a', function()
    put('inner', p:parse(false, note('b')) ~= nil)
    p:parse(true, note('c'))
  end))
  wait(done) put(state(p))
end
function C.edit_in_callback()
  vim.o.redrawtime = LONG
  local b = buf(lua_lines(middle))
  local p = vim.treesitter.get_parser(b, 'lua')
  local done = count(2)
  p:parse(false, note('a', function() api.nvim_buf_set_lines(b, 0, 3000, false, {}) p:parse(false, note('b')) end))
  wait(done) put(state(p))
end
local edits = {
  char = function(b) api.nvim_buf_set_text(b, 5, 0, 5, 0, { ' ' }) end,
  cut = function(b) api.nvim_buf_set_lines(b, 100, -1, false, {}) end,
  paste = function(b) api.nvim_buf_set_lines(b, 50, 50, false, lua_lines(500)) end,
  empty = function(b) api.nvim_buf_set_lines(b, 0, -1, false, {}) end,
  wipe = function(b) api.nvim_buf_delete(b, { force = true }) end,
  unload = function(b) api.nvim_buf_delete(b, { force = true, unload = true }) end,
  stop = function(b) vim.treesitter.stop(b) end,
  invalidate = function(_, p) p:invalidate() end,
  reload = function(_, p) p:invalidate(true) end,
  destroy = function(_, p) p:destroy() end,
  sync = function(_, p) put('sync', vim.tbl_count(p:parse())) end,
  others = function(_, p) p:parse(true, function() end) p:parse({ 3, 4 }, function() end) end,
}
for name, edit in pairs(edits) do
  for _, attached in ipairs({ true, false }) do
    C[(attached and 'middle_' or 'alone_') .. name] = function()
      vim.o.redrawtime = LONG
      local b = buf(lua_lines(middle))
      local p = attached and vim.treesitter.get_parser(b, 'lua') or vim.treesitter.languagetree.new(b, 'lua')
      local before = #out
      p:parse(false, note('a'))
      put('at once', #out > before)
      put('edit', (pcall(edit, b, p)))
      vim.wait(name == 'wipe' and 300 or 5000, count(1), 1)
      vim.wait(20)
      if api.nvim_buf_is_loaded(b) then
        if not attached then put(vim.tbl_count(p:trees()), p:is_valid(true)) else put(state(p)) end
      end
    end
  end
end
-- parse() has the tree before it returns if the parse needs no more than 3 ms.
function C.small()
  vim.o.redrawtime = LONG
  local lines = {}
  for i = 1, 2100 do lines[i] = '' end
  lines[1] = 'local a = 1'
  local b = buf(lines)
  local p = vim.treesitter.get_parser(b, 'lua')
  put('returned', vim.tbl_count(p:parse(false, note('a')) or {}))
  for i = 1, 1100 do lines[i] = i % 10 == 0 and 'a=1' or '' end
  p = vim.treesitter.get_parser(buf(lines), 'lua')
  p:parse()
  api.nvim_buf_set_lines(p:source(), 20, 20, false, vim.list_slice(lines, 1, 70))
  put('returned', vim.tbl_count(p:parse(false, note('b')) or {}))
end
function C.zero()
  vim.o.redrawtime = 0
  local p = vim.treesitter.get_parser(buf(lua_lines(big)), 'lua')
  local done = count(1)
  p:parse(false, note('a')) wait(done) put(state(p))
  vim.g._ts_force_sync_parsing = true
  put(vim.tbl_count(p:parse(false, note('b')) or {}), state(p))
end

if vim.env.CASE == 'list' then
  io.stdout:write(table.concat(vim.tbl_keys(C), ' '))
  return
end
local ok, err = xpcall(C[vim.env.CASE], debug.traceback)
if not ok then put('CASE FAILED', err) end
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    parsers = str(Path(nvim).parent.parent / "lib/nvim")
    extra = {"SHIM": os.environ["TS_SHIM"]} if "TS_SHIM" in os.environ else {}

    def run(editor, script, case):
        with tempfile.TemporaryDirectory(prefix="ts-background-") as home:
            done = subprocess.run(
                [editor, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
                env=editor_env(editor, home, CASE=case, PARSER_RTP=parsers, **(extra if editor == binary else {})),
                cwd=home, capture_output=True, text=True, errors="replace", timeout=120, stdin=subprocess.DEVNULL,
            )
        end = "" if done.returncode == 0 else f"exit {done.returncode}"
        return (done.stdout + end).splitlines()

    with tempfile.TemporaryDirectory(prefix="ts-background-") as folder:
        script = Path(folder) / "cases.lua"
        script.write_text(SCRIPT)
        cases = sys.argv[2:] or sorted(run(nvim, script, "list")[0].split())
        with ThreadPoolExecutor(2) as pool:
            wanted = pool.map(lambda case: run(nvim, script, case), cases)
            got = pool.map(lambda case: run(binary, script, case), cases)
            results = list(zip(cases, wanted, got))
    wrong = 0
    for case, want, have in results:
        if want == have and not any("CASE FAILED" in line for line in want):
            continue
        wrong += 1
        print(case)
        for name, lines in (("nvim", want), ("rvim", have)):
            print("  ", name, " | ".join(lines)[:700])
    if wrong:
        sys.exit(f"FAIL: {wrong} of {len(cases)} cases differ from nvim")
    print(f"PASS: {len(cases)} cases equal nvim")


if __name__ == "__main__":
    main()
