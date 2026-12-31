#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for treesitter parses that are overtaken while they are in flight (#241, #240).

A LanguageTree is parsed in steps, and between two steps an edit or another parse can replace the
regions a suspended step was working on. Afterwards parse(true) must give what a new parser gives
for the same text: no embedded region without a tree, none with the tree of another region.

The clock and vim.schedule() are replaced, so every parse is suspended after a few calls and the test
decides after which step the edit arrives; nothing here depends on the speed of the machine.

usage: treesitter_parse_in_flight_parity.py <binary>
"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

EDITS = ["none", "paste_mid", "delete", "char", "tail", "head", "undo"]
ALONE, SHARED = ["none", "range", "sync"], ["arange", "arange2"]
GROUPS = [
    {"doc": "vim", "size": 2400, "edits": ["none", "paste_mid", "tail"], "others": ["none"], "steps": [2, 30]},
    {"doc": "vim", "size": 300, "edits": EDITS, "others": ALONE, "steps": [2, 15]},
    {"doc": "lua", "size": 300, "edits": EDITS, "others": ALONE, "steps": [15]},
    {"doc": "vimdoc", "size": 300, "edits": EDITS, "others": ["none"], "steps": [15]},
    {"doc": "markdown", "size": 300, "edits": EDITS, "others": ["none"], "steps": [15]},
    {"doc": "markdown_long", "size": 1500, "edits": ["none", "char", "delete"], "others": ["none"], "steps": [2, 4]},
]
# nvim 0.12.6 itself can lose regions here:
# - two asynchronous parses of different ranges replace each other's list of regions, and a parser that
#   stopped in the middle of one region goes on with it when it is asked for another region;
# - an edit drops the regions of a grandchild that were not parsed yet, and the child between them stays
#   valid, so nothing looks for them again (markdown > vim > lua).
RVIM_ONLY = [
    {"doc": "vim", "size": 2400, "edits": ["none", "paste_mid", "tail"], "others": SHARED, "steps": [2, 30]},
    {"doc": "vim", "size": 300, "edits": EDITS[:4], "others": SHARED, "steps": [15]},
    {"doc": "lua", "size": 300, "edits": EDITS[:4], "others": SHARED, "steps": [15]},
    {"doc": "vimdoc", "size": 300, "edits": EDITS[:4], "others": SHARED, "steps": [15]},
    {"doc": "markdown", "size": 300, "edits": EDITS[:4], "others": SHARED, "steps": [15]},
    {"doc": "markdown_long", "size": 1500, "edits": ["none", "char", "delete"], "others": SHARED, "steps": [2, 4]},
    {"doc": "markdown", "size": 400, "edits": ["char", "undo"], "others": ["none", "arange"], "steps": list(range(60, 130, 10))},
]

PROBE = r"""
-- fake clock: every reading is 1 ms later, so a parse step runs out of its 3 ms slice after a few calls
local now = 0
vim.uv.hrtime = function() now = now + 1000000 return now end
vim.o.redrawtime = 2000000000
vim.o.swapfile = false
vim.opt.runtimepath:append(vim.env.PARSER_RTP)
local queue, real_schedule, held = {}, vim.schedule, false
vim.schedule = function(f) if held then queue[#queue + 1] = f else real_schedule(f) end end
local pending = vim.rvim and vim.rvim.ts_parse_async_pending_count or function() return 0 end
local function drain(n) -- run n queued steps (all when nil); a background parse delivers through the loop
  local done = 0
  while not n or done < n do
    if #queue == 0 then
      vim.wait(20000, function() return #queue > 0 or pending() == 0 end, 1)
      if #queue == 0 then return done end
    end
    table.remove(queue, 1)()
    done = done + 1
  end
  return done
end
local function rep(n, f) local t = {} for i = 1, n do vim.list_extend(t, f(i)) end return t end
local starts, real_start = 0, vim.rvim and vim.rvim.ts_parse_async_start
if real_start then vim.rvim.ts_parse_async_start = function(...) starts = starts + 1 return real_start(...) end end
local docs = {
  -- two regions that take several real time slices each, then small ones
  markdown_long = function(n)
    local function block(i) return vim.list_extend(vim.list_extend({ '```lua' }, rep(n, function(j) return { ('local v%d_%d = { %d, "s", f(%d) }'):format(i, j, j, j) } end)), { '```', '' }) end
    return vim.list_extend(vim.list_extend(block(1), block(2)), rep(20, function(i) return { '*a*', '', '```lua', 'local z = ' .. i, '```', '' } end))
  end,
  vim = function(n) return rep(math.floor(n / 6), function(i) return { '" c' .. i, 'function! s:F' .. i .. '(a) abort', '  let l:x = "s"', '  lua print("hi", ' .. i .. ')', 'endfunction', '' } end) end,
  lua = function(n) return rep(math.floor(n / 4), function(i) return { 'local x' .. i .. ' = ' .. i, 'vim.cmd([[lua print(' .. i .. ')]])', 'vim.cmd("set nowrap")', '-- c' } end) end,
  markdown = function(n) return rep(math.floor(n / 8), function(i) return { '# H' .. i, '', 'some *text* `x`', '', '```vim', 'lua print(' .. i .. ')', '```', '' } end) end,
  vimdoc = function(n) return rep(math.floor(n / 5), function(i) return { 'Text ' .. i .. ' *tag' .. i .. '*', '>lua', '    local a = ' .. i, '<', '' } end) end,
}
local function snap(p)
  local out = {}
  local function walk(lt, path)
    for i, tree in pairs(lt:trees()) do
      local rs = {}
      for _, r in ipairs(tree:included_ranges(false)) do rs[#rs + 1] = table.concat(r, ',') end
      out[path .. ' ' .. table.concat(rs, ';')] = tree:root():sexpr()
    end
    for lang, c in pairs(lt:children()) do walk(c, path .. '/' .. lang) end
  end
  walk(p, p:lang())
  return out
end
local function diff(a, f)
  local miss, extra, other = {}, {}, {}
  for k, v in pairs(f) do if a[k] == nil then miss[#miss + 1] = k elseif a[k] ~= v then other[#other + 1] = k end end
  for k in pairs(a) do if f[k] == nil then extra[#extra + 1] = k end end
  if #miss + #extra + #other == 0 then return end
  table.sort(miss) table.sort(extra)
  return ('missing %d (%s) extra %d (%s) other %d'):format(#miss, tostring(miss[1]):sub(1, 40), #extra, tostring(extra[1]):sub(1, 40), #other)
end
local acts = {
  none = function() end,
  paste_mid = function(b, l, base) vim.api.nvim_buf_set_lines(b, l, l, false, vim.list_slice(base, 1, 120)) end,
  delete = function(b, l) vim.api.nvim_buf_set_lines(b, l, l + 120, false, {}) end,
  char = function(b, l) vim.api.nvim_buf_set_text(b, l, 0, l, 0, { ' ' }) end,
  tail = function(b, l, base) vim.api.nvim_buf_set_lines(b, -1, -1, false, vim.list_slice(base, 1, 120)) end,
  head = function(b, l, base) vim.api.nvim_buf_set_lines(b, 0, 0, false, vim.list_slice(base, 1, 120)) end,
  undo = function(b, l, base) vim.cmd('silent undo') end,
}
local more = {
  none = function() end,
  range = function(p, l) p:parse({ l, l + 60 }) end,
  arange = function(p, l) p:parse({ l, l + 60 }, function() end) end,
  arange2 = function(p, l) p:parse({ 0, 40 }, function() end) p:parse({ l, l + 60 }, function() end) end,
  sync = function(p) p:parse(true) end,
}
local wrong, count, snapshots = {}, 0, 0
for _, group in ipairs(vim.json.decode(vim.env.GROUPS)) do
  local base = docs[group.doc](group.size)
  local lang = group.doc:match('^%l+')
  for _, act in ipairs(group.edits) do for _, other in ipairs(group.others) do for _, order in ipairs({ 'before', 'after' }) do for _, k in ipairs(group.steps) do
    vim.cmd('enew!')
    local b = vim.api.nvim_get_current_buf()
    vim.api.nvim_buf_set_lines(b, 0, -1, false, base)
    vim.cmd('let &ul=&ul')
    vim.api.nvim_buf_set_lines(b, 8, 16, false, {})
    held, queue, starts = true, {}, 0
    local p = vim.treesitter.get_parser(b, lang)
    local l = math.floor(#base / 2)
    local finished = 0
    if order == 'before' then more[other](p, l) end
    p:parse(true, function(err, trees) finished = finished + ((err or not trees) and 100 or 1) end)
    drain(k)
    if order == 'after' then more[other](p, l) drain(3) end
    acts[act](b, l, base)
    drain(2)
    if order == 'before' then more[other](p, l) end
    drain()
    local ok, err = pcall(p.parse, p, true)
    held = false
    snapshots = math.max(snapshots, starts)
    local fresh = require('vim.treesitter.languagetree').new(b, lang)
    fresh:parse(true)
    local d = ok and diff(snap(p), snap(fresh)) or not ok and err or nil
    if finished ~= 1 then d = (d or '') .. ' callback ' .. finished end
    count = count + 1
    if d then wrong[#wrong + 1] = table.concat({ group.doc, group.size, act, other, order, k }, ' ') .. ': ' .. d end
    vim.cmd('bwipe! ' .. b)
  end end end end
end
-- A redraw after a jump parses the embedded regions on screen itself: a background parse would show the
-- new lines without their colours first (#240).
local jump = 0
for _, doc in ipairs({ 'vim', 'markdown', 'vimdoc', 'lua' }) do
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, docs[doc](3000))
  local p = vim.treesitter.get_parser(0, doc)
  p:parse()
  starts = 0
  local finished = false
  p:parse({ 1500, 1560 }, function() finished = true end)
  vim.wait(20000, function() return finished end, 1)
  jump = jump + starts
end
io.stdout:write('PROBE=' .. vim.json.encode({ count = count, wrong = wrong, snapshots = snapshots, jump = jump }) .. '\n')
vim.cmd('qa!')
"""


def run(binary: Path, groups: list) -> dict:
    with tempfile.TemporaryDirectory(prefix="ts-in-flight-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        env = editor_env(binary, home, GROUPS=json.dumps(groups),
                         PARSER_RTP=str(ORACLE.parent.parent / "lib/nvim"))
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "--cmd", f"luafile {probe}", "-c", "cquit"],
            env=env, cwd=home, capture_output=True, text=True, timeout=300,
        )
    for line in (result.stdout + result.stderr).splitlines():
        if "PROBE=" in line:
            return json.loads(line.split("PROBE=", 1)[1])
    raise SystemExit(f"{binary}: no result, exit {result.returncode}\n{result.stderr[-3000:]}")


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    is_oracle = binary == ORACLE.resolve()
    got = run(binary, GROUPS + ([] if is_oracle else RVIM_ONLY))
    for line in got["wrong"][:20]:
        print(line[:240])
    if got["wrong"]:
        raise SystemExit(f"FAIL: {len(got['wrong'])} of {got['count']} parses overtaken in flight lost or mixed up regions")
    # A background parse copies the whole buffer: one for the root per (re)start, none per small region.
    if got["snapshots"] > 6:
        raise SystemExit(f"FAIL: {got['snapshots']} copies of the buffer for one parse")
    if got["jump"]:
        raise SystemExit(f"FAIL: {got['jump']} background parses for the embedded regions of one screen")
    print(f"PASS: {got['count']} parses overtaken in flight, copies of the buffer per parse <= {got['snapshots']}")


if __name__ == "__main__":
    main()
