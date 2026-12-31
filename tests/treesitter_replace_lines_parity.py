#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""All or some lines of a text with nested code blocks are replaced, as a formatter does it (#818).

A LanguageTree looks for injections also in trees that wait for their next parse. Their nodes can be outside
of the new region of the tree. Nothing was left of such an injection, and a region without ranges means the whole
buffer: each one was a parse of all lines (nvim_buf_set_lines() took 10 s, with a parse for the lines hidden by
'conceallevel'). Checked for each step, with a synchronous and an asynchronous parse:
- no injected tree has a region without ranges,
- all parses together go over the text a few times, not once for each code block,
- the colours are those that nvim 0.12.6 gives to the text when its highlighter starts after the step. (One that
  runs falls into the same hole: nvim takes minutes for these steps, and draws the additional trees.)

usage: treesitter_replace_lines_parity.py <binary>
"""

import itertools
import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
local api, ts = vim.api, vim.treesitter
vim.o.columns, vim.o.lines, vim.o.scrolloff, vim.o.conceallevel = 60, 24, 0, tonumber(vim.env.CONCEAL)
vim.g._ts_force_sync_parsing = vim.env.MODE ~= 'async' or nil
local text = {}
local function add(...) vim.list_extend(text, { ... }) end
for i = 1, 60 do
  add('# Title ' .. i .. ' with `code` and *emphasis*', '', 'A **bold** word, a [link](http://x.y/' .. i .. ')', '')
  add('```lua', 'local x' .. i .. ' = 1', 'vim.cmd([[ let g:a = ' .. i .. ' ]])', '```', '')
  add('````markdown', '# Inner *title*', '', '- item `one` ' .. i, '- item **two**', '')
  add('```vim', 'let g:b = "' .. i .. '"', '```', '````', '')
end
for i = 1, 12 do add('last **words** ' .. i) end
local buf = api.nvim_get_current_buf()
api.nvim_buf_set_lines(buf, 0, -1, false, text)
vim.bo.undolevels = vim.bo.undolevels -- the next change is another one to undo

local parsed = 0
local parser = ts.get_parser(buf, 'markdown')
parser:register_cbs({
  on_changedtree = function(_, tree)
    for _, r in ipairs(tree:included_ranges(false)) do
      parsed = parsed + math.min(r[3], api.nvim_buf_line_count(buf)) - r[1] + 1
    end
  end,
}, true)
ts.start(buf, 'markdown')
vim.cmd('split')

local function settle()
  local h = ts.highlighter.active[buf]
  vim.cmd('redraw')
  for _ = 1, 200 do
    vim.wait(5000, function() return not h.parsing end, 1)
    vim.wait(2, function() return false end, 1)
    vim.cmd('redraw')
    if not h.parsing then return end
  end
  error('the parse does not end')
end
local function empty_regions(tree, is_root)
  local n = 0
  if not is_root then
    for _, region in pairs(tree:included_regions()) do n = n + (#region == 0 and 1 or 0) end
  end
  for _, child in pairs(tree:children()) do n = n + empty_regions(child) end
  return n
end
local function screen()
  local rows = {}
  for row = 0, 21 do
    local cells = {}
    for col = 0, 59 do
      local cell = api.nvim__inspect_cell(1, row, col)
      cells[#cells + 1] = (cell[1] or '') .. vim.inspect(cell[2] or {}, { newline = '', indent = '' })
    end
    rows[#rows + 1] = table.concat(cells)
  end
  return rows
end
local out = {}
local function step(name, f)
  parsed = 0
  if vim.env.MODE == 'fresh' then
    ts.stop(buf)
    parser:invalidate(true)
  end
  f()
  if vim.env.MODE == 'fresh' then ts.start(buf, 'markdown') end
  local empty = empty_regions(parser, true)
  settle()
  empty = empty + empty_regions(parser, true)
  local now = { name = name, parsed = parsed, empty = empty, lines = api.nvim_buf_line_count(buf) }
  -- All lines from the one of the cursor on: while an asynchronous parse runs, the hidden lines are not known
  -- yet, and the first lines of the windows can be others, in nvim too.
  for _, win in ipairs(api.nvim_list_wins()) do
    vim.wo[win].conceallevel = 0
    api.nvim_win_call(win, function() vim.fn.winrestview({ topline = vim.fn.line('.') }) end)
  end
  settle()
  now.rows = screen()
  for _, win in ipairs(api.nvim_list_wins()) do vim.wo[win].conceallevel = tonumber(vim.env.CONCEAL) end
  out[#out + 1] = now
end
local function lines(first, last) return api.nvim_buf_get_lines(buf, first, last, false) end
settle()
for _, at in ipairs({ 'end', 'middle' }) do
  local go = at == 'end' and 'normal! G' or 'normal! 600Gzz'
  local function replace(first, last, before)
    return function()
      local new = lines(first, last)
      if before then table.insert(new, 1, before) end
      api.nvim_buf_set_lines(buf, first, last, false, new)
    end
  end
  step(at .. ': go', function() vim.cmd(go) end)
  step(at .. ': replace all lines', replace(0, -1))
  step(at .. ': replace all lines by one more', replace(0, -1, 'first'))
  step(at .. ': undo', function() vim.cmd('silent undo') end)
  step(at .. ': redo', function() vim.cmd('silent redo') end)
  step(at .. ': go again', function() vim.cmd(go) end)
  -- Every nested tree is there now, and none is parsed again before the lines that a window needs.
  local function all_parsed(f) return function()
    if vim.env.MODE ~= 'fresh' then parser:parse(true) end
    f()
  end end
  step(at .. ': all parsed, replace all lines', all_parsed(replace(0, -1)))
  step(at .. ': all parsed, one line more', all_parsed(replace(0, -1, 'first')))
  step(at .. ': all parsed, undo', all_parsed(function() vim.cmd('silent undo') end))
  step(at .. ': replace a part', replace(500, 700))
  step(at .. ': insert', function() api.nvim_buf_set_lines(buf, 590, 590, false, { 'new', '', '# *x* `y`' }) end)
  step(at .. ': substitute', function() vim.cmd([[silent %s/item/ITEM/]]) vim.cmd(go) end)
  step(at .. ': undo again', function() vim.cmd('silent undo') vim.cmd(go) end)
end
io.stdout:write(vim.json.encode(out))
"""


def run(binary, script, mode, conceal):
    with tempfile.TemporaryDirectory(prefix="ts-replace-") as home:
        env = editor_env(binary, home, MODE=mode, CONCEAL=conceal)
        command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"]
        try:
            done = subprocess.run(
                command, env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=150,
                stdin=subprocess.DEVNULL,
            )
        except subprocess.TimeoutExpired:
            sys.exit(f"FAIL: {binary} {mode}, 'conceallevel' {conceal}: no end after 150 s")
    try:
        return json.loads(done.stdout)
    except ValueError:
        sys.exit(f"FAIL: {binary} {mode}: exit {done.returncode} {done.stdout[-300:]} {done.stderr[-800:]}")


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    wrong = []
    with tempfile.TemporaryDirectory(prefix="ts-replace-") as folder:
        script = Path(folder) / "steps.lua"
        script.write_text(SCRIPT)
        with ThreadPoolExecutor(3) as pool:
            jobs = {
                (which, mode, conceal): pool.submit(run, which, script, mode, conceal)
                for conceal in ("0", "2")
                for which, mode in ((nvim, "fresh"), (binary, "sync"), (binary, "async"))
            }
        for conceal, mode in itertools.product(("0", "2"), ("sync", "async")):
            wanted = jobs[nvim, "fresh", conceal].result()
            for want, have in zip(wanted, jobs[binary, mode, conceal].result(), strict=True):
                name = f"{mode}, 'conceallevel' {conceal}, {have['name']}"
                if have["empty"]:
                    wrong.append(f"{name}: {have['empty']} injected regions without ranges")
                if have["parsed"] > 10 * have["lines"]:
                    wrong.append(f"{name}: {have['parsed']} lines parsed, the text has {have['lines']}")
                rows = [i for i, (a, b) in enumerate(zip(want["rows"], have["rows"])) if a != b]
                if rows:
                    wrong.append(f"{name}: the screen differs in rows {rows}")
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong[:40]))
    print(f"PASS: {4 * len(wanted)} steps equal nvim, no injected region is without ranges")


if __name__ == "__main__":
    main()
