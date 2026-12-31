#!/usr/bin/env python3
"""Every scroll command over lines hidden by an extmark's `conceal_lines` leaves the window as in nvim
0.12.6: topline, filler, 'skipcol', cursor, last line and the rows on the screen, for <C-e> <C-y>
<C-d> <C-u> <C-f> <C-b> zt zz zb z+ z^, the mouse wheel, winrestview() and motions, with
'scrolloff', 'smoothscroll', 'nowrap', 'concealcursor', folds and virtual lines mixed.

    conceal_lines_scroll_parity.py <editor binary> [<number of windows> [<seed>]]
"""
from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

COMMANDS = [
    "<C-y>", "2<C-y>", "5<C-y>", "<C-e>", "2<C-e>", "5<C-e>", "<C-u>", "<C-d>", "3<C-u>", "3<C-d>", "<C-f>", "<C-b>",
    "2<C-f>", "2<C-b>", "zt", "zz", "zb", "z+", "z^", "gg", "G", "4G", "7Gzt", "9Gzb", "12Gzz", "j", "k", "3j", "3k",
    "gj", "gk", "H", "M", "L", "<ScrollWheelUp>", "<ScrollWheelDown>", "<S-ScrollWheelUp>", "<S-ScrollWheelDown>",
    "i<C-x><C-y><Esc>", "i<C-x><C-e><Esc>", "V<C-y><Esc>", "view 2", "view 6", "view 11",
]  # fmt: skip
OPTIONS = {
    "wrap": [True, True, False],
    "smoothscroll": [False, False, True],
    "scrolloff": [0, 0, 1, 2, 99],
    "conceallevel": [2, 2, 3, 1],
    "concealcursor": ["", "", "n", "nvi"],
    "number": [False, True],
}
SCRIPT = """
local ns = vim.api.nvim_create_namespace('hidden')
vim.o.lines, vim.o.columns = 24, 50
local out = {}
for line in io.lines(vim.env.CASES) do
  local case = vim.json.decode(line)
  vim.cmd('silent! only! | silent! bwipeout! | silent! enew! | split | resize ' .. case.height)
  vim.o.scrolloff = 0
  vim.api.nvim_buf_set_lines(0, 0, -1, false, case.lines)
  for name, value in pairs(case.options) do
    vim.api.nvim_set_option_value(name, value, {win = 0})
  end
  vim.wo.foldmethod = 'manual'
  for _, range in ipairs(case.folds) do vim.cmd(('%d,%dfold'):format(range[1], range[2])) end
  for _, range in ipairs(case.hidden) do
    vim.api.nvim_buf_set_extmark(0, ns, range[1], 0, {end_row = range[2], conceal_lines = ''})
  end
  for _, mark in ipairs(case.virtual) do
    local rows = {}
    for i = 1, mark[3] do rows[i] = {{'v' .. i}} end
    vim.api.nvim_buf_set_extmark(0, ns, mark[1], 0, {virt_lines = rows, virt_lines_above = mark[2]})
  end
  vim.cmd('redraw')
  local states = {}
  for _, command in ipairs(case.commands) do
    local top = command:match('^view (%d+)')
    if top then
      vim.fn.winrestview({topline = tonumber(top), lnum = tonumber(top) + 1})
    else
      vim.g.keys = vim.keycode(command)
      vim.cmd("silent! call feedkeys(g:keys, 'xt')")
    end
    local before = vim.fn.winsaveview()
    vim.cmd('redraw')
    local view, rows = vim.fn.winsaveview(), {}
    for row = 1, vim.fn.winheight(0) do
      rows[row] = vim.fn.screenstring(row, 1) .. vim.fn.screenstring(row, 4) .. vim.fn.screenstring(row, 6)
    end
    states[#states + 1] = table.concat({before.topline, before.lnum, view.topline, view.topfill, view.skipcol, view.lnum,
      view.col, vim.fn.line('w$'), vim.fn.winline(), vim.fn.getcurpos()[5], table.concat(rows, '/')}, ' ')
  end
  out[#out + 1] = table.concat(states, '\\t')
end
vim.fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def window(rng: random.Random) -> dict:
    count = rng.choice([8, 8, 14, 30])
    lengths = rng.choice([[1], [120], [3, 20, 60, 120], [3, 3, 3, 3, 170]])
    lines = [(chr(97 + i % 26) * rng.choice(lengths)) for i in range(count)]

    def ranges(base: int, most: int) -> list[list[int]]:
        starts = sorted(rng.sample(range(count), rng.randint(0, most)))
        return [[start + base, min(start + rng.choice([0, 0, 1, 2, 5]), count - 1) + base] for start in starts]

    folds = [r for r in ranges(1, 2) if r[0] < r[1]] if rng.random() < 0.3 else []
    folds = [r for i, r in enumerate(folds) if i == 0 or r[0] > folds[i - 1][1]]
    virtual = rng.sample(range(count), rng.randint(1, 2)) if rng.random() < 0.3 else []
    return {
        "lines": lines,
        "height": rng.choice([1, 3, 3, 5, 10]),
        "options": {name: rng.choice(values) for name, values in OPTIONS.items()},
        "hidden": ranges(0, 3) or [[1, 2]],
        "folds": folds,
        "virtual": [[line, rng.random() < 0.5, rng.randint(1, 3)] for line in virtual],
        "commands": ["%dG%s" % (rng.randint(1, count), rng.choice(["", "zt", "zb"]))] + rng.choices(COMMANDS, k=8),
    }


def run(binary: Path, cases: list[dict]) -> list[list[str]]:
    with tempfile.TemporaryDirectory() as home:
        script, listed, out = (Path(home, name) for name in ("t.lua", "cases", "out"))
        script.write_text(SCRIPT)
        listed.write_text("".join(json.dumps(case) + "\n" for case in cases))
        env = {**editor_env(binary, home), "OUT": str(out), "CASES": str(listed)}
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script)]
        done = subprocess.run(command, env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        assert out.exists(), f"{binary}: no answer, {done.returncode} {done.stderr[-400:]!r}"
        return [line.split("\t") for line in out.read_text(errors="replace").splitlines()]


def main() -> int:
    if len(sys.argv) not in (2, 3, 4):
        print(__doc__, file=sys.stderr)
        return 2
    amount, seed = map(int, (sys.argv[2:] + ["1500", "613"][len(sys.argv) - 2 :])[:2])
    rng = random.Random(seed)
    cases = [window(rng) for _ in range(amount)]
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())), (cases,) * 2)
    assert len(actual) == len(expected) == amount
    failures = [(case, a, e) for case, a, e in zip(cases, actual, expected) if a != e]
    print_order = sorted(failures, key=lambda f: sum(map(len, (f[0]["hidden"], f[0]["folds"], f[0]["virtual"]))))
    for case, a, e in print_order[:5]:
        step = next(i for i, (x, y) in enumerate(zip(a, e)) if x != y)
        shown = {**case, "lines": [len(line) for line in case["lines"]], "commands": case["commands"][: step + 1]}
        print(f"{json.dumps(shown)}\n  editor {a[step]}\n  oracle {e[step]}\n  before {e[step - 1] if step else ''}")
    print(f"{'FAIL' if failures else 'PASS'} {amount} windows, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
