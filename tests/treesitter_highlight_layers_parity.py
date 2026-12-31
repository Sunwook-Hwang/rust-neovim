#!/usr/bin/env python3
# mode: positional-binary (binary under test is argv[1])
"""Each highlight of a cell is laid once, and in the order of nvim 0.12.6 (#944).

nvim reads one capture ahead and lays it before its row is drawn. rvim keeps what the query gave for a row,
and laid it again for such a row, above the marks that a plugin had laid with the same priority: the colour
changed after `1G>>`. The attributes of a cell do not show a highlight that is there twice, so this compares
the names of all its highlights (what a UI with ext_hlstate gets) while random edits, folds of each method,
scrolls, splits, 'spell', 'conceallevel' and 'cursorline' change which rows are drawn and which are left out.
A run is compared up to the first wrong tree of nvim: `dd` of a line that was edited before can tell it too many
deleted bytes (#770). The tree of rvim has to be that of a parse from the start after each step (#833).

usage: treesitter_highlight_layers_parity.py <binary> [first seed] [seeds]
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
vim.g._ts_force_sync_parsing = true
local T = {
  lua = { 'local a = 1', '', 'function foo()', '  return a', 'end', '--[[ long', '  comment', ']]', 'vim.cmd([[', '  let x = 1', '  echo "a"', ']])', '  if a then', '    b = "s"', '  end', '-- note', 'local s = [[', '  text', ']]' },
  c = { 'int main(void) {', '  char *s = "a";', '  return 1;', '}', '/* long', '   text */', '', '#define X(a) \\', '  a + 1', 'static int y;' },
  markdown = { '# Title', '', '```lua', 'local x = 1', '  y = [[', '  ]]', '```', '- item `code`', '  more *text*', '> quote', '> more', '| a | b |', '|---|---|', '| 1 | 2 |' },
}
local lang = pick({ 'lua', 'lua', 'c', 'markdown' })
local lines = {}
for i = 1, 14 + rnd(30) do lines[i] = T[lang][(i * (rnd(4) == 1 and 3 or 1)) % #T[lang] + 1] end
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
local function look(what)
  step = step + 1
  local fresh = ts.languagetree.new(buf, lang)
  if ts.get_parser(buf, lang):trees()[1]:root():sexpr() ~= fresh:parse()[1]:root():sexpr() then out:write('wrong tree\n') end
  fresh:destroy()
  for row = 0, 19 do
    local parts, last = {}, nil
    for col = 0, 45 do
      local c = api.nvim__inspect_cell(1, row, col)
      local names = {}
      for _, h in ipairs(c[3] or {}) do names[#names + 1] = h.hi_name or h.ui_name or h.kind end
      local t = table.concat(names, '+') .. ((c[2] or {}).foreground or '')
      if t ~= last then parts[#parts + 1] = col .. ':' .. t last = t end
    end
    out:write(('%d %s row %d %s\n'):format(step, what, row, table.concat(parts, ' ')))
  end
end
local function keys(k) return function() api.nvim_feedkeys(vim.keycode(k), 'ntx', false) end end
vim.cmd('redraw!') look('open')
local ops = {
  { '>>', keys('>>') }, { '<<', keys('<<') }, { 'x', keys('x') }, { 'j', keys('j') }, { 'k', keys('k') }, { '3j', keys('3j') },
  { 'zc', function() pcall(vim.cmd, 'normal! zc') end }, { 'zo', function() pcall(vim.cmd, 'normal! zo') end }, { 'zM', function() pcall(vim.cmd, 'normal! zM') end }, { 'zR', function() pcall(vim.cmd, 'normal! zR') end },
  { 'zf', function() pcall(vim.cmd, 'normal! zf' .. rnd(4) .. 'j') end }, { 'C-e', keys('<C-e>') }, { 'C-y', keys('<C-y>') }, { 'u', keys('u') }, { 'dd', keys('dd') }, { 'p', keys('p') },
  { 'G', function() vim.cmd('normal! ' .. rnd(api.nvim_buf_line_count(buf)) .. 'G') end }, { 'line', function() local r = rnd(api.nvim_buf_line_count(buf)) - 1 api.nvim_buf_set_lines(buf, r, r + 1, false, { pick(T[lang]) }) end },
  { 'line', function() local r = rnd(api.nvim_buf_line_count(buf)) - 1 api.nvim_buf_set_lines(buf, r, r + 1, false, { pick(T[lang]) }) end },
  { 'split', function() if #api.nvim_list_wins() < 2 then vim.cmd('split') else vim.cmd('only') end end }, { 'cul', function() vim.wo.cursorline = not vim.wo.cursorline end },
}
for _ = 1, 40 do
  local op = pick(ops)
  op[2]()
  local full = rnd(3) == 1
  vim.cmd(full and 'redraw!' or 'redraw')
  look(op[1] .. (full and '!' or ''))
end
out:close()
"""


def run(binary, script, seed):
    with tempfile.TemporaryDirectory(prefix="ts-layers-") as home:
        out = Path(home) / "out"
        env = editor_env(binary, home, SEED=str(seed), OUT=str(out))
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
            env=env, cwd=home, capture_output=True, text=True, errors="replace", timeout=120, stdin=subprocess.DEVNULL,
        )
        lines = out.read_text().splitlines() if out.exists() else []
    return lines + ([f"exit {done.returncode}"] if done.returncode else [])


def main():
    binary, nvim = str(Path(sys.argv[1]).resolve()), str(pinned_nvim())
    first = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 40
    wrong = 0
    with tempfile.TemporaryDirectory(prefix="ts-layers-") as folder, ThreadPoolExecutor(3) as pool:
        script = Path(folder) / "run.lua"
        script.write_text(SCRIPT)
        seeds = range(first, first + count)
        wanted = pool.map(lambda seed: run(nvim, script, seed), seeds)
        got = pool.map(lambda seed: run(binary, script, seed), seeds)
        for seed, want, have in zip(seeds, wanted, got):
            if "wrong tree" in want and "wrong tree" not in have:
                right = want.index("wrong tree")
                want, have = want[:right], have[:right]
            elif len(want) < 800:
                want.append("too few lines")
            if want == have:
                continue
            wrong += 1
            at = next((i for i, (a, b) in enumerate(zip(want, have)) if a != b), min(len(want), len(have)))
            print("seed", seed, "line", at, "of", len(want))
            for name, lines in (("nvim", want), ("rvim", have)):
                print("  ", name, (lines[at] if at < len(lines) else "<nothing>")[:600])
    if wrong:
        sys.exit(f"FAIL: {wrong} of {count} runs differ from nvim")
    print(f"PASS: {count} runs of 40 steps have the highlights of nvim in each cell")


if __name__ == "__main__":
    main()
