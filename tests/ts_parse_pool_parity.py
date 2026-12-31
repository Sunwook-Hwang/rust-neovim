#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""Tree-sitter parses of several buffers at once, on snapshots of their text, end as in nvim 0.12.6 (v0.5.0.1 T2.1).

- order: a short text that is asked for after a long one is ready before it.
- texts: what a worker reads of a buffer: NUL, letters of several bytes, long lines, an empty text, no line break
  at the end, 'fileformat' dos, embedded languages. Each node of each tree is that of nvim, and that of a parse
  in the main thread.
- gc: the garbage collector runs in full, again and again, while nobody but the parse has the parser.
- change: the text changes in the middle of the parse, also in the block that the parse reads now, and goes back.
- random: buffers are made, shown, hidden, changed, undone, parsed, unloaded and wiped out in a random order.

On Linux all of them run a second time with one CPU, where all parses share one worker.

usage: ts_parse_pool_parity.py <binary> [case...]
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
vim.o.swapfile, vim.o.hidden, vim.o.redrawtime = false, true, 100000
local api = vim.api
local out = {}
local function put(...)
  local t = { ... }
  for i = 1, select('#', ...) do t[i] = tostring(t[i]) end
  out[#out + 1] = table.concat(t, ' ')
end
local pending = vim.rvim and vim.rvim.ts_parse_async_pending_count or function() return 0 end
local make = {
  lua = function(n)
    local lines = {}
    for i = 1, n do lines[i] = ('local x%d = {a = %d, b = "%d 한글 \0 é"} -- c'):format(i, i, i + 1) end
    return lines
  end,
  vim = function(n)
    local lines = {}
    for i = 1, n / 4 do vim.list_extend(lines, { 'let x' .. i .. ' = "a"', 'lua print(' .. i .. ', "é")', '" c', '' }) end
    return lines
  end,
  markdown = function(n)
    local lines = {}
    for i = 1, n / 7 do vim.list_extend(lines, { '# H' .. i, '', '*a* `b`', '```lua', 'local a = ' .. i, '```', '' }) end
    return lines
  end,
  c = function(n)
    local lines = {}
    for i = 1, n / 2 do vim.list_extend(lines, { 'int f' .. i .. '(void) { return ' .. i .. '; }', '#define A' .. i .. ' "\\' }) lines[#lines] = '// ' .. i end
    return lines
  end,
}
local function buf(lines, shown)
  local b = api.nvim_create_buf(true, false)
  api.nvim_buf_set_lines(b, 0, -1, false, lines)
  if shown then vim.cmd('sbuffer ' .. b) vim.cmd('wincmd =') end
  return b
end
-- Each node with its place, over all trees of a parser.
local function digest(p)
  local all = {}
  local function node(n)
    all[#all + 1] = n:type() .. table.concat({ n:range(true) }, ',') .. (n:has_error() and '!' or '')
    for child in n:iter_children() do node(child) end
  end
  local function walk(lt, name)
    all[#all + 1] = name
    local trees = {}
    for _, tree in pairs(lt:trees()) do trees[#trees + 1] = tree end
    table.sort(trees, function(a, b)
      local x, y = { a:root():range(true) }, { b:root():range(true) }
      return x[3] ~= y[3] and x[3] < y[3] or x[6] < y[6]
    end)
    for _, tree in ipairs(trees) do
      for _, r in ipairs(tree:included_ranges(true)) do all[#all + 1] = table.concat(r, ',') end
      node(tree:root())
    end
    for lang, child in vim.spairs(lt:children()) do walk(child, name .. '/' .. lang) end
  end
  walk(p, p:lang())
  return #all .. ' ' .. vim.fn.sha256(table.concat(all, '\n'))
end
local function wait(f) put('waited', (vim.wait(60000, f, 1))) end
local C = {}

function C.order()
  local ended = {}
  local long, short = buf(make.lua(60000), true), buf(make.lua(2500), true)
  for name, b in vim.spairs({ long = long, short = short }) do
    vim.treesitter.get_parser(b, 'lua'):parse(false, function(err) ended[#ended + 1] = name .. tostring(err) end)
  end
  wait(function() return #ended == 2 end)
  put(ended[1], ended[2])
end
function C.texts()
  local many = {}
  local function add(lang, lines, options)
    for _, shown in ipairs({ true, false }) do
      local b = buf(lines, shown and #many < 8)
      for name, value in pairs(options or {}) do vim.bo[b][name] = value end
      many[#many + 1] = { b = b, lang = lang }
    end
  end
  local empty = {}
  for i = 1, 2100 do empty[i] = '' end
  local wide = make.lua(2100)
  wide[1000] = 'local w = "' .. ('0123456789é'):rep(3000) .. '"'
  add('lua', make.lua(3000))
  add('lua', make.lua(3000), { fileformat = 'dos' })
  add('lua', make.lua(3000), { binary = true, endofline = false })
  add('lua', make.lua(3000), { fixendofline = false, endofline = false })
  add('lua', wide)
  add('lua', empty)
  add('vim', make.vim(4000))
  add('markdown', make.markdown(4000))
  add('c', make.c(4000))
  local ended = 0
  for _, one in ipairs(many) do
    one.p = vim.treesitter.get_parser(one.b, one.lang)
    one.p:parse(true, function(err) one.err = err ended = ended + 1 end)
  end
  wait(function() return ended == #many end)
  for i, one in ipairs(many) do
    local fresh = vim.treesitter.languagetree.new(one.b, one.lang)
    fresh:parse(true)
    put(i, one.lang, one.err, digest(one.p), digest(one.p) == digest(fresh))
  end
end
function C.gc()
  local ended, bufs = {}, {}
  for i = 1, 5 do
    bufs[i] = buf(make[i % 2 == 0 and 'vim' or 'lua'](8000), i < 3)
    vim.treesitter.languagetree.new(bufs[i], i % 2 == 0 and 'vim' or 'lua'):parse(true, function(err, trees)
      ended[#ended + 1] = i .. tostring(err) .. tostring(trees and trees[1]:root():child_count())
    end)
  end
  wait(function() collectgarbage() return #ended == 5 end)
  table.sort(ended)
  put(table.concat(ended, ' '))
end
function C.change()
  for _, shown in ipairs({ true, false }) do
    for _, lang in ipairs({ 'lua', 'vim' }) do
      local b = buf(make[lang](9000), shown)
      local p = vim.treesitter.get_parser(b, lang)
      local ended = 0
      p:parse(true, function(err) put('ended', err) ended = ended + 1 end)
      for i = 1, 40 do
        local row = i * 200
        api.nvim_buf_set_lines(b, row, row + 3, false, i % 3 == 0 and {} or make[lang](8))
        api.nvim_buf_set_text(b, 0, 0, 0, 0, { ' ' })
        if i % 2 == 0 then api.nvim_buf_call(b, function() vim.cmd('silent undo') end) end
        if i % 5 == 0 then p:parse(true, function() ended = ended + 1 end) end
        vim.wait(i % 4)
      end
      wait(function() return ended == 9 end)
      put(lang, digest(p), vim.fn.sha256(table.concat(api.nvim_buf_get_lines(b, 0, -1, false), '\n')))
    end
  end
end
for seed = 1, 3 do
  C['random_' .. seed] = function()
    local state = seed * 7919
    local function pick(n) state = (state * 1103515245 + 12345) % 2147483648 return math.floor(state / 65536) % n + 1 end
    local bufs, langs = {}, { 'lua', 'vim', 'markdown', 'c' }
    local steps = {
      function() local lang = langs[pick(4)] bufs[#bufs + 1] = { b = buf(make[lang](1500 + pick(4000)), false), lang = lang } end,
      function(one) vim.cmd('silent! only') vim.cmd('sbuffer ' .. one.b) end,
      function(one) one.p = vim.treesitter.get_parser(one.b, one.lang) one.p:parse(true, function() end) end,
      function(one) one.p = vim.treesitter.get_parser(one.b, one.lang) one.p:parse({ 10, 60 }, function() end) end,
      function(one) api.nvim_buf_set_lines(one.b, math.min(pick(900), api.nvim_buf_line_count(one.b)), pick(900) + 900, false, make[one.lang](pick(80) + 8)) end,
      function(one) local row = math.min(pick(900), api.nvim_buf_line_count(one.b)) - 1 api.nvim_buf_set_text(one.b, row, 0, row, 0, { '(' }) end,
      function(one) api.nvim_buf_call(one.b, function() vim.cmd('silent undo') end) end,
      function() collectgarbage() end,
      function() vim.wait(pick(12)) end,
      function(_, i) if #bufs > 3 then api.nvim_buf_delete(bufs[i].b, { force = true }) table.remove(bufs, i) end end,
      function(one) vim.treesitter.start(one.b, one.lang) vim.cmd('redraw') end,
    }
    steps[1]() steps[1]()
    for _ = 1, 250 do
      local step = #bufs < 8 and pick(#steps) or 1 + pick(#steps - 1)
      local i = pick(#bufs)
      steps[step](bufs[i], i)
    end
    for i, one in ipairs(bufs) do
      local p = vim.treesitter.get_parser(one.b, one.lang)
      -- How the parser gets over an error depends on the trees before, and which there were depends on the time.
      p:invalidate(true)
      p:parse(true)
      put(i, one.lang, digest(p))
    end
  end
end

if vim.env.CASE == 'list' then io.stdout:write(table.concat(vim.tbl_keys(C), ' ')) return end
local ok, err = xpcall(C[vim.env.CASE], debug.traceback)
if not ok then put('CASE FAILED', err) end
-- Nothing is left of the parses when nobody has a parser any more.
if vim.env.CASE ~= 'order' then
  vim.cmd('silent! only | silent! %bwipeout!')
  put('left', vim.wait(20000, function() collectgarbage() return pending() == 0 end, 5))
end
io.stdout:write(table.concat(out, '\n') .. '\n')
"""


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    parsers = str(Path(nvim).parent.parent / "lib/nvim")

    def run(editor, script, case, one_cpu=False):
        cpu = (lambda: os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})) if one_cpu else None
        with tempfile.TemporaryDirectory(prefix="ts-pool-") as home:
            done = subprocess.run(
                [editor, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
                env=editor_env(editor, home, CASE=case, PARSER_RTP=parsers), preexec_fn=cpu,
                cwd=home, capture_output=True, text=True, errors="replace", timeout=240, stdin=subprocess.DEVNULL,
            )
        return done.stdout.splitlines() + ([] if done.returncode == 0 else [f"exit {done.returncode}"])

    with tempfile.TemporaryDirectory(prefix="ts-pool-") as folder:
        script = Path(folder) / "cases.lua"
        script.write_text(SCRIPT)
        cases = sys.argv[2:] or sorted(run(nvim, script, "list")[0].split())
        with ThreadPoolExecutor(2) as pool:
            wanted = dict(zip(cases, pool.map(lambda case: run(nvim, script, case), cases)))
            runs = [(case, False) for case in cases]
            if hasattr(os, "sched_setaffinity"):
                # With one worker the long parse, which began first, ends first.
                runs += [(case, True) for case in cases if case != "order"]
            got = pool.map(lambda one: run(binary, script, *one), runs)
            results = list(zip(runs, got))
    wrong = 0
    for (case, one_cpu), have in results:
        want = wanted[case]
        if want == have and not any("CASE FAILED" in line or "left false" in line for line in want):
            continue
        wrong += 1
        print(case, "with one CPU" if one_cpu else "")
        for name, lines in (("nvim", want), ("rvim", have)):
            print("  ", name, " | ".join(lines)[:1500])
    if wrong:
        sys.exit(f"FAIL: {wrong} of {len(results)} runs differ from nvim")
    print(f"PASS: {len(results)} runs equal nvim")


if __name__ == "__main__":
    main()
