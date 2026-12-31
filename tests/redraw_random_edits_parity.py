#!/usr/bin/env python3
"""The screen after random edits, scrolls, folds, marks and window changes is that of nvim.

A redraw reuses what a window drew before (`w_lines`): lines that moved, folds, concealed lines,
virtual lines and lines that do not fit any more. Each step is one random command; after most of
them the whole screen, and the topline, last line and height of every window, are compared.

usage: redraw_random_edits_parity.py [BIN]
"""
# mode: engine-independent core path; bare --clean (default startup mode) as users run it
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _editor_env import editor_env, oracle_path  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402
from grid_ascii_runs_regression import Session  # noqa: E402

SEEDS = 24
CASE = r"""
local seed, steps = ...
local s = seed * 7919 + 13
local function rnd(n) s = (s * 1103515245 + 12345) % 2147483648 return math.floor(s / 65536) % n + 1 end
vim.o.swapfile, vim.o.more, vim.o.laststatus, vim.o.undolevels = false, false, 2, 100
vim.o.scrolloff = rnd(3) - 1
local PARTS = { 'ab ', 'x', '\t', 'long word ', '漢字 ', '{{{', '}}}', '  ' }
local function line()
  local text = {}
  for i = 1, rnd(rnd(3) == 1 and 40 or 5) do text[i] = PARTS[rnd(#PARTS)] end
  return table.concat(text)
end
local function lines(count)
  local new = {}
  for i = 1, count do new[i] = line() end
  return new
end
local start = lines(60)
for i, text in ipairs(start) do start[i] = i .. ' ' .. text end
vim.api.nvim_buf_set_lines(0, 0, -1, true, start)
vim.cmd('syntax on')
vim.cmd('syntax match Conceal /x/ conceal')
local ns = vim.api.nvim_create_namespace('marks')
local function last() return vim.api.nvim_buf_line_count(0) end
local command
local function ex(text)
  command = text
  local ok, err = pcall(vim.cmd, 'silent ' .. text)
  if not ok then command = text .. ' ' .. tostring(err):gsub('^.-Vim', 'Vim') end
end
local function pick(list) return list[rnd(#list)] end
local MOVES = { '\5', '\25', '\4', '\21', '\6', '\2', 'zt', 'zz', 'zb', 'j', 'k', 'gj', 'gk', 'H', 'L' }
local OPTIONS = { 'wrap!', 'number!', 'relativenumber!', 'linebreak!', 'cursorline!', 'list!', 'smoothscroll!', 'foldcolumn=2',
  'foldcolumn=0', 'conceallevel=2', 'conceallevel=0', 'conceallevel=3', 'foldmethod=manual', 'foldmethod=indent',
  'foldmethod=marker', 'signcolumn=yes', 'signcolumn=auto', 'display=lastline', 'display=truncate', 'display=' }
local MARKS = { { virt_lines = { { { 'VL1' } }, { { 'VL2' } } } }, { virt_lines = { { { 'above' } } }, virt_lines_above = true },
  { virt_text = { { 'VT' } } }, { conceal_lines = '' }, { line_hl_group = 'Error' }, { sign_text = 'S>' } }
local STEPS = {
  function() ex('normal! ' .. rnd(last()) .. 'G') end,
  function() ex('normal! ' .. rnd(4) .. pick(MOVES)) end,
  function()
    local first = rnd(last())
    vim.api.nvim_buf_set_lines(0, first - 1, math.min(last(), first + rnd(4) - 2), true, lines(rnd(4) - 1))
  end,
  function() vim.fn.append(rnd(last()), lines(rnd(5))) end,
  function() if last() > 10 then ex(rnd(last()) .. 'd ' .. rnd(4)) end end,
  function() ex(rnd(last()) .. 's/ab/' .. pick({ 'zz', 'a\\rb', '' }) .. '/ge') end,
  function() ex('undo') end,
  function() ex('redo') end,
  function() ex('set ' .. pick(OPTIONS)) end,
  function()
    local first = rnd(last())
    if vim.wo.foldmethod == 'manual' then ex(first .. ',' .. math.min(last(), first + rnd(8)) .. 'fold') end
  end,
  function() ex('normal! ' .. pick({ 'zR', 'zM', 'zo', 'zc', 'zj', 'zE', 'za' })) end,
  function()
    ex(pick({ 'split', 'vsplit', 'close', 'wincmd w', 'wincmd =', 'resize ' .. rnd(12), 'vertical resize ' .. rnd(40), 'only',
      'diffthis', 'diffoff!', 'set scrollbind', 'set noscrollbind' }))
  end,
  function() vim.api.nvim_buf_clear_namespace(0, ns, 0, -1) end,
  function() pcall(vim.api.nvim_buf_set_extmark, 0, ns, rnd(last()) - 1, 0, pick(MARKS)) end,
  function() vim.fn.setreg('/', pick({ 'ab', 'x', '\\d' })) ex('set hlsearch!') end,
  function() ex(rnd(last()) .. 'move ' .. rnd(last())) end,
  function() ex('normal! ' .. rnd(last()) .. 'GV' .. rnd(3) .. 'j>') end,
}
local out = {}
for step = 1, steps do
  local kind = rnd(#STEPS)
  command = ''
  STEPS[kind]()
  if rnd(4) > 1 then
    vim.cmd('redraw')
    local state = { step .. ' (' .. kind .. ') ' .. command }
    for _, win in ipairs(vim.api.nvim_list_wins()) do
      table.insert(state, vim.fn.line('w0', win) .. '-' .. vim.fn.line('w$', win) .. ' ' .. vim.api.nvim_win_get_height(win))
    end
    for row = 1, vim.o.lines - 1 do
      local cells = {}
      for column = 1, vim.o.columns do cells[column] = vim.fn.screenstring(row, column) end
      table.insert(state, table.concat(cells))
    end
    table.insert(out, table.concat(state, '\n'))
  end
end
return out
"""


def results(binary: str) -> list[list[str]]:
    screens = []
    for seed in range(1, SEEDS + 1):
        session = Session(binary, editor_env(binary))
        try:
            session.request("nvim_ui_attach", [50, 18, {"ext_linegrid": True, "rgb": True}])
            screens.append(session.request("nvim_exec_lua", [CASE, [seed, 300]], 60))
        finally:
            session.close()
    return screens


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    got, want = results(binary), results(str(oracle_path()))
    wrong = [seed for seed in range(SEEDS) if got[seed] != want[seed]]
    for seed in wrong[:2]:
        at = next(i for i, (a, b) in enumerate(zip(got[seed], want[seed])) if a != b)
        print(f"FAIL seed {seed + 1}\n  rvim {got[seed][at]}\n  nvim {want[seed][at]}")
    print(f"screens after random edits: {sum(map(len, want))}, {len(wrong)} of {SEEDS} sequences differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
