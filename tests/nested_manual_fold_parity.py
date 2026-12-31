#!/usr/bin/env python3
"""Manual folds made around, inside and across other folds are closed and open as in nvim.

`:fold` after `zR` closes the containing folds to the depth of 'foldlevel' first and the new fold
last; the other way round the new one stayed open when it held a deeper fold. Random sequences of
`:fold` and of the z commands: level and closed state of every line after each step.

usage: nested_manual_fold_parity.py [BIN]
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

SEEDS = 600
CASE = r"""
local s = (...) * 7919 + 13
local function rnd(n) s = (s * 1103515245 + 12345) % 2147483648 return math.floor(s / 65536) % n + 1 end
local keys = { 'zo', 'zc', 'zO', 'zC', 'zR', 'zM', 'zn', 'zN', 'zv', 'za', 'zd', 'zr', 'zm' }
vim.cmd('silent! only!|set all&') vim.cmd('enew!') vim.o.swapfile = false
vim.fn.setline(1, vim.fn.range(1, 12))
local out = {}
for _ = 1, 14 do
  local first, step = rnd(12)
  if rnd(3) > 1 then
    step = first .. ',' .. math.min(12, first + rnd(5) - 1) .. 'fold'
  else
    step = 'normal! ' .. first .. 'G' .. keys[rnd(#keys)]
  end
  local ok, err = pcall(vim.cmd, step)
  local state = { step, ok or tostring(err), vim.wo.foldlevel }
  for line = 1, 12 do table.insert(state, vim.fn.foldlevel(line) .. ':' .. vim.fn.foldclosed(line)) end
  table.insert(out, table.concat(vim.tbl_map(tostring, state), '\t'))
end
return out
"""


def results(binary: str) -> list[list[str]]:
    session = Session(binary, editor_env(binary))
    try:
        session.request("nvim_ui_attach", [80, 24, {"ext_linegrid": True, "rgb": True}])
        return [session.request("nvim_exec_lua", [CASE, [seed]]) for seed in range(SEEDS)]
    finally:
        session.close()


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    got, want = results(binary), results(str(oracle_path()))
    wrong = [seed for seed in range(SEEDS) if got[seed] != want[seed]]
    for seed in wrong[:3]:
        at = next(i for i, (a, b) in enumerate(zip(got[seed], want[seed])) if a != b)
        steps = " | ".join(line.split("\t")[0] for line in want[seed][:at])
        print(f"FAIL seed {seed} step {at}, after {steps}\n  rvim {got[seed][at]}\n  nvim {want[seed][at]}")
    print(f"nested manual folds: {SEEDS} sequences, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
