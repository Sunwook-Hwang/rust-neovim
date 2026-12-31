#!/usr/bin/env python3
"""Each window has folds of its own, as in nvim: copied by a split, kept for a buffer that the window
leaves, and found again when it comes back.

Random sequences of splits, buffer changes, line changes, 'foldmethod' changes and z commands: level
and closed state of every line in every window after each step. The 'foldexpr' of the sequences asks
for the folds while they are computed.

usage: fold_window_copies_parity.py [BIN]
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

SEEDS = 400
CASE = r"""
local s = (...) * 6571 + 29
local function rnd(n) s = (s * 1103515245 + 12345) % 2147483648 return math.floor(s / 65536) % n + 1 end
vim.cmd('silent! only!|silent! %bwipe!|set all&') vim.o.swapfile = false vim.o.hidden = true
local asked = {}
function _G.FoldAsk()
  local line = vim.v.lnum
  table.insert(asked, line .. ':' .. vim.fn.foldlevel(line - 1) .. ':' .. vim.fn.foldclosed(line - 1))
  local text = vim.fn.getline(line)
  return ({ a = 'a1', s = 's1', ['='] = '=', ['>'] = '>1', ['<'] = '<2' })[text:sub(1, 1)] or tonumber(text:sub(1, 1)) or 0
end
local starts = { 'a', 's', '=', '>', '<', '0', '1', '2', '3' }
local function lines(count)
  local all = {}
  for _ = 1, count do
    local mark = ({ '', '', '{{{', '}}}', '{{{2' })[rnd(5)]
    table.insert(all, starts[rnd(#starts)] .. string.rep(' ', rnd(4)) .. 'x' .. mark)
  end
  return all
end
vim.fn.setline(1, lines(14))
local first = vim.fn.bufnr()
vim.cmd('enew') vim.fn.setline(1, lines(9))
local second = vim.fn.bufnr()
vim.cmd('buffer ' .. first)
local keys = { 'zo', 'zc', 'zO', 'zC', 'zR', 'zM', 'zv', 'za', 'zd', 'zD', 'zE', 'zx', 'zX', 'zr', 'zm' }
local steps = {
  function() return 'split' end,
  function() return 'wincmd w' end,
  function() return 'silent! close' end,
  function() return 'buffer ' .. first end,
  function() return 'buffer ' .. second end,
  function() return 'setlocal foldmethod=' .. ({ 'manual', 'marker', 'indent' })[rnd(3)] end,
  function() return 'setlocal foldmethod=expr foldexpr=v:lua.FoldAsk()' end,
  function() local a = rnd(8) return a .. ',' .. (a + rnd(4)) .. 'fold' end,
  function() local a = rnd(8) return a .. ',' .. (a + rnd(2) - 1) .. 'move ' .. (rnd(9) - 1) end,
  function() return rnd(8) .. 'delete' end,
  function() return rnd(8) .. 'copy ' .. (rnd(9) - 1) end,
  function() return 'silent! undo' end,
}
local out = {}
for _ = 1, 16 do
  local step = rnd(2) == 1 and ('normal! ' .. rnd(12) .. 'G' .. keys[rnd(#keys)]) or steps[rnd(#steps)]()
  if vim.fn.winnr('$') > 4 then step = 'only' end
  local ok, err = pcall(vim.cmd, step)
  vim.cmd('redraw')
  table.insert(out, step .. '\t' .. (ok and 'ok' or tostring(err)))
  for window = 1, vim.fn.winnr('$') do
    local state = vim.api.nvim_win_call(vim.fn.win_getid(window), function()
      local all = { window, vim.fn.bufnr(), vim.wo.foldlevel }
      for line = 1, vim.fn.line('$') do
        table.insert(all, vim.fn.foldlevel(line) .. ':' .. vim.fn.foldclosed(line) .. ':' .. vim.fn.foldclosedend(line))
      end
      return all
    end)
    table.insert(out, table.concat(vim.tbl_map(tostring, state), '\t'))
  end
  table.insert(out, table.concat(asked, ' ')) asked = {}
end
return out
"""


def results(binary: str) -> list[list[str]]:
    session = Session(binary, editor_env(binary))
    try:
        session.request("nvim_ui_attach", [80, 40, {"ext_linegrid": True, "rgb": True}])
        return [session.request("nvim_exec_lua", [CASE, [seed]]) for seed in range(SEEDS)]
    finally:
        session.close()


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    got, want = results(binary), results(str(oracle_path()))
    wrong = [seed for seed in range(SEEDS) if got[seed] != want[seed]]
    for seed in wrong[:3]:
        at = next(i for i, (a, b) in enumerate(zip(got[seed], want[seed])) if a != b)
        print(f"seed {seed}:\n  steps {got[seed][:at]}\n  rvim {got[seed][at]}\n  nvim {want[seed][at]}")
    if wrong:
        print(f"FAIL fold_window_copies_parity: {len(wrong)} of {SEEDS} sequences")
        return 1
    print(f"PASS fold_window_copies_parity: {SEEDS} sequences")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
