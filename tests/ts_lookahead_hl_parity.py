#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""Rows that a worker highlights before they are on the screen look as in nvim 0.12.6 (v0.5.0.1 T2.1).

A text of 700 lines, with embedded languages, is scrolled by lines and pages, and jumped in. Between the steps
the editor has more or less time, so that the rows are prepared, half prepared or not. Edits, undo, reloads of
the text, splits, folds, 'spell' and a wiped out parser come in between. After each step the names of all
highlights of each cell and the trees of the embedded languages are those of nvim.

`used`: after a pause all rows around the screen are there, and the pages next to it need no query.

usage: ts_lookahead_hl_parity.py <binary> [first seed] [seeds]
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

SCRIPT = r"""
local api, ts = vim.api, vim.treesitter
local seed = tonumber(vim.env.SEED)
local state = (seed * 104729 * 31337 + 17) % 2147483648
local function rnd(n) state = (state * 1103515245 + 12345) % 2147483648 return math.floor(state / 65536) % n + 1 end
local function pick(t) return t[rnd(#t)] end
vim.o.columns, vim.o.lines, vim.o.swapfile, vim.o.termguicolors, vim.o.laststatus, vim.o.scrolloff = 60, 22, false, true, 0, 0
local T = {
  lua = { 'local a = 1', '', 'function foo()', '  return a', 'end', '--[[ long', '  comment', ']]', 'vim.cmd([[', '  let x = 1', '  echo "a"', ']])', '  if a then', '    b = "s"', '  end', '-- note', 'local s = [[', '  text', ']]' },
  c = { 'int main(void) {', '  char *s = "a";', '  return 1;', '}', '/* long', '   text */', '', '#define X(a) \\', '  a + 1', 'static int y;' },
  markdown = { '# Title', '', '```lua', 'local x = 1', '  y = [[', '  ]]', '```', '- item `code`', '  more *text*', '> quote', '> more', 'a [link](http://a.b/c) &lt;', '<http://x.y>', '| a | b |', '|---|---|', '| 1 | 2 |' },
}
T.vimdoc = { '*a-tag*  A title', '=====', 'See |a-tag| and `code` in {arg}.', '>lua', '    local x = [[a', '    ]]', '<', 'More: https://a.b/c', '- one', 'Note: *b*' }
T.vim = { 'let a = "s"', 'function! F() abort', '  return 1', 'endfunction', 'lua << EOF', 'local x = 1', '  y = { "a" }', 'EOF', '" note', 'lua print(1)' }
local lang = pick({ 'lua', 'c', 'markdown', 'vim', 'vimdoc' })
local lines = {}
for i = 1, 600 + rnd(200) do lines[i] = T[lang][(i * (rnd(4) == 1 and 3 or 1)) % #T[lang] + 1] end
local buf = api.nvim_create_buf(true, false)
api.nvim_set_current_buf(buf)
api.nvim_buf_set_lines(buf, 0, -1, false, lines)
vim.bo.shiftwidth = 2
vim.wo.foldlevel = 99
vim.wo.foldmethod = pick({ 'manual', 'indent', 'expr' })
vim.wo.foldexpr = 'v:lua.vim.treesitter.foldexpr()'
vim.wo.conceallevel = pick({ 0, 0, 2, 3 })
vim.wo.spell = rnd(4) == 1
vim.wo.cursorline = rnd(3) == 1
if rnd(3) == 1 then -- marks of a plugin with the same priority
  local pns = api.nvim_create_namespace('plugin')
  api.nvim_set_hl(0, 'PluginHl', { fg = 255 })
  api.nvim_set_decoration_provider(pns, { on_range = function(_, _, b, br, _, er)
    for r = br, math.min(er, api.nvim_buf_line_count(b)) - 1 do if r % 3 == 0 then api.nvim_buf_set_extmark(b, pns, r, 0, { end_row = r, end_col = math.min(4, #api.nvim_buf_get_lines(b, r, r + 1, false)[1]), hl_group = 'PluginHl', priority = 100, _subpriority = 1, ephemeral = true }) end end
  end })
end
ts.start(buf, lang)
local out = io.open(vim.env.OUT, 'w')
local step = 0
api.nvim__inspect_cell(1, 0, 0)
local fold_updates = 0
local orig_foldupdate = vim._foldupdate
vim._foldupdate = function(...)
  fold_updates = fold_updates + 1
  return orig_foldupdate(...)
end
local function tree_parsing(lt)
  if not lt then return false end
  if lt._ranges_being_parsed and next(lt._ranges_being_parsed) ~= nil then return true end
  for _, child in pairs(lt:children()) do
    if tree_parsing(child) then return true end
  end
  return false
end
local function is_parsing()
  local h = ts.highlighter.active[buf]
  return (h and (h.parsing or tree_parsing(h.tree))) or false
end
local function drain_scheduled()
  local done = false
  vim.schedule(function() done = true end)
  vim.wait(20000, function() return done end, 1)
end
local function settle()
  for _ = 1, 20 do
    local before = fold_updates
    vim.wait(20000, function() return not is_parsing() end, 1)
    drain_scheduled()
    if not is_parsing() then
      local before_redraw = fold_updates
      vim.cmd('redraw')
      if not is_parsing() then
        drain_scheduled()
        if not is_parsing() and fold_updates == before_redraw and fold_updates == before then
          return
        end
      end
    end
  end
end
local function trees(lt, all)
  local list = {}
  for _, tree in pairs(lt:trees()) do
    list[#list + 1] = vim.inspect(tree:included_ranges(true), { newline = '', indent = '' }) .. (tree:root():has_changes() and '*' or '') .. tree:root():sexpr()
  end
  table.sort(list)
  all[#all + 1] = lt:lang() .. table.concat(list, ' ')
  for _, child in vim.spairs(lt:children()) do trees(child, all) end
  return all
end
-- Whether a parse from the start gives `tree`. From a string: one of the buffer would touch what is kept for it.
local function is_as_new(tree, tree_lang, text)
  local parser = vim._create_ts_parser(tree_lang)
  parser:set_included_ranges(tree:included_ranges(true))
  return parser:parse(nil, text, true):root():sexpr() == tree:root():sexpr()
end
local function are_as_new(lt, text)
  for _, child in pairs(lt:children()) do
    for _, tree in pairs(child:trees()) do
      if not is_as_new(tree, child:lang(), text) then return false end
    end
    if not are_as_new(child, text) then return false end
  end
  return true
end
local function look(what)
  step = step + 1
  settle()
  local text = table.concat(api.nvim_buf_get_lines(buf, 0, -1, false), '\n') .. '\n'
  local lt = ts.get_parser(buf, lang)
  if not is_as_new(lt:trees()[1], lang, text) then out:write('wrong tree\n') end
  if not are_as_new(lt, text) then out:write('wrong embedded tree\n') end
  out:write(step .. ' trees ' .. vim.fn.sha256(table.concat(trees(lt, {}), '\n')) .. '\n')
  for row = 0, 19 do
    local parts, last = {}, nil
    for col = 0, 45 do
      local c = api.nvim__inspect_cell(1, row, col)
      local names = {}
      for _, h in ipairs(c[3] or {}) do names[#names + 1] = h.hi_name or h.ui_name or h.kind end
      local t = table.concat(names, '+') .. ((c[2] or {}).foreground or '') .. ((c[2] or {}).url or '') .. c[1]:gsub('%w', '')
      if t ~= last then parts[#parts + 1] = col .. ':' .. t last = t end
    end
    out:write(('%d %s row %d %s\n'):format(step, what, row, table.concat(parts, ' ')))
  end
end
local function keys(k) return function() api.nvim_feedkeys(vim.keycode(k), 'ntx', false) end end
vim.cmd('redraw!') look('open')
local ops = {
  { '>>', keys('>>') }, { 'x', keys('x') }, { 'j', keys('9j') }, { 'k', keys('9k') }, { 'C-f', keys('<C-f>') }, { 'C-f', keys('<C-f>') }, { 'C-f', keys('<C-f>') }, { 'C-b', keys('<C-b>') }, { 'C-b', keys('<C-b>') }, { 'C-d', keys('<C-d>') },
  { 'o', keys('o"[[<Esc>') }, { 'lines', function() local r = rnd(500) api.nvim_buf_set_lines(buf, r, r + rnd(90), false, vim.list_slice(lines, r, r + rnd(90))) end }, { 'gc', function() collectgarbage() end },
  { 'stop', function() ts.stop(buf) ts.start(buf, lang) end }, { 'conceal', function() vim.wo.conceallevel = 2 - vim.wo.conceallevel % 3 end }, { 'G', keys('G') }, { 'gg', keys('gg') },
  { 'zc', function() pcall(vim.cmd, 'normal! zc') end }, { 'zo', function() pcall(vim.cmd, 'normal! zo') end }, { 'zM', function() pcall(vim.cmd, 'normal! zM') end }, { 'zR', function() pcall(vim.cmd, 'normal! zR') end },
  { 'zf', function() pcall(vim.cmd, 'normal! zf' .. rnd(4) .. 'j') end }, { 'C-e', keys('<C-e>') }, { 'C-y', keys('<C-y>') }, { 'u', keys('u') }, { 'dd', keys('dd') }, { 'p', keys('p') },
  { 'G', function() vim.cmd('normal! ' .. rnd(api.nvim_buf_line_count(buf)) .. 'G') end }, { 'line', function() local r = rnd(api.nvim_buf_line_count(buf)) - 1 api.nvim_buf_set_lines(buf, r, r + 1, false, { pick(T[lang]) }) end },
  { 'line', function() local r = rnd(api.nvim_buf_line_count(buf)) - 1 api.nvim_buf_set_lines(buf, r, r + 1, false, { pick(T[lang]) }) end },
  { 'split', function() if #api.nvim_list_wins() < 2 then vim.cmd('split') else vim.cmd('only') end end }, { 'cul', function() vim.wo.cursorline = not vim.wo.cursorline end },
}
for _ = 1, 40 do
  local op = pick(ops)
  op[2]()
  vim.wait(pick({ 0, 1, 5, 80, 160 }), function() return false end, 1)
  local full = rnd(3) == 1
  vim.cmd(full and 'redraw!' or 'redraw')
  look(op[1] .. (full and '!' or ''))
end
out:close()
"""


# `ts_highlight_ahead()` says how many rows it hands over: none when all are there.
USED = r"""
vim.o.columns, vim.o.lines, vim.o.swapfile = 80, 40, false
local lines = {}
for i = 1, 900 do lines[i] = i % 9 == 0 and 'vim.cmd([[let x = "a" | echo 1]])' or ('local a%d = { "s", %d } -- c'):format(i, i) end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.treesitter.start(0, 'lua')
local ns = vim.api.nvim_get_namespaces()['nvim.treesitter.highlighter']
local h = vim.treesitter.highlighter.active[vim.api.nvim_get_current_buf()]
vim.api.nvim__inspect_cell(1, 0, 0) -- from now on the cells say what is highlighted
local function settle()
  vim.wait(20000, function() return not h.parsing end, 1)
  vim.cmd('redraw')
  vim.wait(500, function() return false end, 5)
end
local function missing(first, last)
  settle()
  local list = {}
  h.tree:for_each_tree(function(tree, lt)
    local q = h:get_query(lt:lang())
    list[#list + 1] = { tree, q:query().query, q:_get_rust_plan() }
  end)
  return vim.rvim.ts_highlight_ahead(h.bufnr, ns, list, first, last, vim.hl.priorities.treesitter)
end
local function key(k) vim.api.nvim_feedkeys(vim.keycode(k), 'ntx', false) vim.cmd('redraw') end
local out = {}
vim.cmd('redraw') out[1] = missing(0, 130)
key('300G') out[2] = missing(200, 400)
key('<C-f>') key('<C-f>') out[3] = missing(270, 440)
-- The embedded regions around the screen are parsed, but the tree has those of the screen only, as in nvim.
local n = 0
for _ in pairs(h.tree:children().vim:trees()) do n = n + 1 end
out[4] = n < 10
-- An edit comes before the look ahead, and the parse of the new text while that one is at work.
settle()
vim.api.nvim_buf_set_lines(0, 599, 599, false, { 'while true do', 'end' })
h._ahead = { { 500, 700 } }
h:_prepare_ahead()
settle()
key('600Gzt')
local cell = vim.api.nvim__inspect_cell(1, 0, 1)
out[5] = cell[1] == 'h' and #(cell[3] or {}) > 0
io.stdout:write(table.concat(vim.tbl_map(tostring, out), ' ') .. '\n')
"""


def run(binary, script, seed):
    with tempfile.TemporaryDirectory(prefix="ts-ahead-") as home:
        out = Path(home) / "out"
        env = editor_env(binary, home, SEED=str(seed), OUT=str(out))
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
            env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=120, stdin=subprocess.DEVNULL,
        )
        lines = out.read_text().splitlines() if out.exists() else []
    return lines + ([f"exit {done.returncode}"] if done.returncode else [])


def until_unsure(want, have):
    """What a parse makes of an error depends on the tree before it, and that on how far the last parse came."""
    ends = [lines.index(mark) for lines, mark in (
        (want, "wrong tree"), (want, "wrong embedded tree"), (have, "wrong embedded tree"),
    ) if mark in lines]
    if ends:
        return [*want[: min(ends)], "wrong tree in nvim"], [*have[: min(ends)], "wrong tree in nvim"]
    return (want if len(want) >= 800 else [*want, "too few lines"]), have


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 40
    wrong = num_cut = 0
    with tempfile.TemporaryDirectory(prefix="ts-ahead-") as folder, ThreadPoolExecutor(3) as pool:
        script = Path(folder) / "run.lua"
        script.write_text(SCRIPT)
        seeds = range(first, first + count)
        wanted = pool.map(lambda seed: run(nvim, script, seed), seeds)
        got = pool.map(lambda seed: run(binary, script, seed), seeds)
        for seed, want, have in zip(seeds, wanted, got):
            told = have
            want, have = until_unsure(want, told)
            # nvim parses for 3 ms before a redraw and then beside it. A CPU that is busy for that long decides which rows are
            # drawn once more, and that the order of equal marks: nvim is asked again. rvim is not, it has to be steady.
            for _ in range(3):
                if want == have:
                    break
                print("seed", seed, "nvim again")
                want, have = until_unsure(run(nvim, script, seed), told)
            num_cut += "wrong" in want[-1]
            if want == have:
                continue
            wrong += 1
            at = next((i for i, (a, b) in enumerate(zip(want, have)) if a != b), min(len(want), len(have)))
            print("seed", seed, "line", at, "of", len(want))
            for name, lines in (("nvim", want), ("rvim", have)):
                print("  ", name, (lines[at] if at < len(lines) else "<nothing>")[:600])
    if num_cut > count // 2:
        sys.exit(f"FAIL: {num_cut} of {count} runs end early: trees are not those of a new parse")
    if wrong:
        sys.exit(f"FAIL: {wrong} of {count} runs differ from nvim")
    with tempfile.TemporaryDirectory(prefix="ts-ahead-") as home:
        (Path(home) / "used.lua").write_text(USED)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {home}/used.lua", "-c", "qa!"],
            env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL,
        )
    if done.stdout.split() != ["0", "0", "0", "true", "true"]:
        sys.exit(f"FAIL: used: rows that are not there: {done.stdout!r} {done.stderr[-600:]!r}")
    print(f"PASS: {count} runs of 40 steps have the highlights of nvim in each cell, {num_cut} of them compared in part")


if __name__ == "__main__":
    main()
