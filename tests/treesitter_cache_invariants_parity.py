#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for what the treesitter highlighter and LanguageTree keep between calls.

1. The highlights a redraw shows never depend on what an earlier redraw drew: closed folds inside an
   injected region, cursor moves through one with 'cursorline' or 'conceallevel', scrolling away an injection of the same language, an edit in one row that decides
   a query predicate for another row, and a seeded mix of folds, scrolls, edits and full redraws.
2. An asynchronous parse of a large buffer that is overtaken by a synchronous one, or by another
   asynchronous one, still parses everything its own range asks for before its callback runs.

usage: treesitter_cache_invariants_parity.py <binary>
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

PROBE = r"""
local api, ts = vim.api, vim.treesitter
vim.opt.rtp:append(vim.env.PARSER_RTP)
vim.o.columns, vim.o.lines, vim.o.scrolloff = 60, 14, 0
vim.g._ts_force_sync_parsing = true
local out = {}

local function screen()
  local rows = {}
  for row = 0, 11 do
    local cells = {}
    for col = 0, 44 do
      local cell = api.nvim__inspect_cell(1, row, col)
      cells[#cells + 1] = (cell[1] or '') .. vim.inspect(cell[2] or {}, { newline = '', indent = '' })
    end
    rows[#rows + 1] = table.concat(cells)
  end
  return vim.fn.sha256(table.concat(rows, '\n'))
end
local function has_hl(row, col)
  return next(api.nvim__inspect_cell(1, row, col)[2] or {}) ~= nil
end
local function keys(k)
  api.nvim_feedkeys(vim.keycode(k), 'ntx', false)
end
local function open(lines)
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  api.nvim_win_set_buf(0, buf)
  vim.wo.foldmethod = 'manual'
  ts.start(buf, 'lua')
  vim.cmd('redraw!')
  return buf
end

-- A closed fold inside an injected region.
open({ 'local a = 1', 'vim.cmd([[', '  let b = 1', '  let c = 1', ']])', 'local d = 1' })
local fold = { has_hl(5, 0) }
keys('3Gzfj')
vim.cmd('redraw!')
fold[2] = has_hl(4, 0)
keys('zR')
vim.cmd('redraw!')
fold[3] = has_hl(5, 0)
out.fold = fold

-- The cursor moves through an injected region and each move redraws single rows.
out.moves = {}
for _, option in ipairs({ 'cursorline', 'conceallevel=2', 'nocursorline conceallevel=0' }) do
  vim.cmd('set ' .. option)
  open({ 'local a = 1', 'vim.cmd([[', '  let b = 1', '  let c = 1', ']])', 'local d = 1', 'local e' })
  local seen = {}
  for i = 1, 6 do
    keys('j')
    vim.cmd('redraw')
    seen[i] = has_hl(5, 0)
  end
  vim.cmd('redraw!')
  seen[7] = has_hl(5, 0)
  out.moves[option] = seen
end

-- Two injections in one row, one more above them that scrolls away.
local lines = { 'vim.cmd("let a = 1")', 'local z', 'local z', 'local z', 'vim.cmd("let x = 1") vim.cmd("echo 2")' }
for i = 1, 40 do lines[#lines + 1] = 'local y = ' .. i end
open(lines)
ts.get_parser():parse(true)
vim.cmd('redraw!')
local function cell_hl(row, col) return api.nvim__inspect_cell(1, row, col)[2] end
local before = cell_hl(4, 30)
keys('4<C-e>')
vim.cmd('redraw!')
out.scroll = { next(before) ~= nil, vim.deep_equal(before, cell_hl(0, 30)) }

-- A seeded mix; every step is compared with the reference editor.
local mix = { 'vim.cmd("let a = 1") vim.cmd("echo 2")', '--[[ TODO: note', 'more', ']]' }
for i = 1, 12 do
  vim.list_extend(mix, {
    'local v' .. i .. ' = { a = "s", b = [[', 'long string', ']] }',
    'vim.cmd([[', '  let b = 1', '  if b | echo "x" | endif', '  let c = 1', ']])',
    'vim.cmd("let x = 1") vim.cmd("echo ' .. i .. '") --- @type string',
  })
end
open(mix)
local seed = 20251224
local function rand(n)
  seed = (seed * 1103515245 + 12345) % 2147483648
  return math.floor(seed / 65536) % n + 1
end
local ops = {
  function() keys(rand(#mix) .. 'G') end,
  function() keys(rand(5) .. '<C-e>') end,
  function() keys(rand(5) .. '<C-y>') end,
  function() pcall(vim.cmd, 'normal! zf' .. rand(4) .. 'j') end,
  function() pcall(vim.cmd, 'normal! zR') end,
  function() pcall(vim.cmd, 'normal! zM') end,
  function() pcall(vim.cmd, 'normal! zE') end,
  function() keys('A x<Esc>') end,
  function() keys('u') end,
  function() keys('ddp') end,
  function() ts.get_parser():parse(true) end,
  function() keys('j') end,
  function() vim.wo.cursorline = not vim.wo.cursorline end,
  function() vim.wo.conceallevel = 2 - vim.wo.conceallevel end,
}
out.mix = {}
for i = 1, 300 do
  ops[rand(#ops)]()
  vim.cmd(rand(2) == 1 and 'redraw' or 'redraw!')
  out.mix[i] = screen()
end

-- The text of one row decides, through a predicate, what another row shows.
ts.query.set('lua', 'highlights', '((function_call name: (identifier) @n'
  .. ' arguments: (arguments (string) @keyword)) (#eq? @n "foo"))')
out.predicate = {}
for _, sync in ipairs({ true, false }) do
  vim.g._ts_force_sync_parsing = sync or nil
  local buf = open({ 'foo(', '  "x")', 'foo("y")' })
  local function full_redraw()
    vim.cmd('redraw!')
    vim.wait(5000, function() return not ts.highlighter.active[buf].parsing end, 5)
    vim.cmd('redraw!')
  end
  full_redraw()
  local seen = { has_hl(1, 2) }
  for _, k in ipairs({ 'gglrx', 'u', 'gg0rg', 'u' }) do
    keys(k)
    full_redraw()
    seen[#seen + 1] = has_hl(1, 2)
  end
  table.insert(out.predicate, seen)
end

-- Asynchronous parses overtaken by other parses.
vim.g._ts_force_sync_parsing = nil
local big = {}
for i = 1, 4000 do big[i] = 'local a = { b = 1, c = "x" }' end
big[#big + 1] = 'vim.cmd("let x = 1")'
local function overtaken(by)
  local buf = api.nvim_create_buf(false, true)
  api.nvim_buf_set_lines(buf, 0, -1, false, big)
  local parser = ts.get_parser(buf, 'lua')
  local calls = {}
  parser:parse(true, function(err, trees)
    calls[#calls + 1] = {
      err or 'no error',
      trees and vim.tbl_count(trees) or 0,
      vim.tbl_keys(parser:children()),
      parser:is_valid(),
    }
  end)
  by(parser, buf)
  vim.wait(20000, function() return #calls > 0 end, 5)
  vim.wait(30)
  return calls
end
out.overtaken = {
  nothing = overtaken(function() end),
  root = overtaken(function(p) p:parse() end),
  range = overtaken(function(p) p:parse({ 0, 10 }) end),
  all = overtaken(function(p) p:parse(true) end),
  repeated = overtaken(function(p)
    for _ = 1, 20 do vim.schedule(function() p:parse() end) end
  end),
  async_range = overtaken(function(p) p:parse({ 0, 10 }, function() end) end),
  invalidated = overtaken(function(p) p:invalidate(true) p:parse() end),
  edited = overtaken(function(p, buf)
    api.nvim_buf_set_lines(buf, 0, 1, false, { 'local b = 2' })
    p:parse()
  end),
}
io.stdout:write('PROBE=' .. vim.json.encode(out) .. '\n')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts-cache-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        env = editor_env(binary, home, PARSER_RTP=str(ORACLE.parent.parent / "lib/nvim"))
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=env, cwd=home, capture_output=True, text=True, timeout=300,
        )
    for line in (result.stdout + result.stderr).splitlines():
        if "PROBE=" in line:
            return json.loads(line.split("PROBE=", 1)[1])
    raise SystemExit(f"{binary}: no result, exit {result.returncode}\n{result.stderr[-3000:]}")


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    want, got = run(ORACLE), run(binary)
    assert want["fold"] == [True, True, True], want["fold"]
    assert all(all(seen) for seen in want["moves"].values()), want["moves"]
    assert want["scroll"] == [True, True], want["scroll"]
    assert want["predicate"] == [[True, False, True, False, True]] * 2, want["predicate"]
    assert all(len(calls) == 1 and calls[0] == ["no error", 1, ["vim"], True]
               for calls in want["overtaken"].values()), want["overtaken"]
    failed = [name for name in want if name != "mix" and got[name] != want[name]]
    for name in failed:
        print(f"{name}: nvim {want[name]}\n{' ' * len(name)}  rvim {got[name]}")
    steps = [i + 1 for i, (a, b) in enumerate(zip(want["mix"], got["mix"], strict=True)) if a != b]
    if steps:
        failed.append("mix")
        print(f"mix: {len(steps)} of {len(want['mix'])} screens differ, first at step {steps[0]}")
    if failed:
        raise SystemExit(f"FAIL: {', '.join(failed)}")
    print("PASS: treesitter highlights and parses do not depend on earlier redraws and parses")


if __name__ == "__main__":
    main()
