#!/usr/bin/env python3
"""Inline differences of a line that the first buffer in diff mode does not have (func-ledger #788).

The merger of the differences then gives blocks that overlap in the first buffer that has the line.
nvim 0.12.6 joins blocks up to three characters apart, overlapping ones too; rvim left those alone and
showed unchanged characters between them (DiffChange in place of DiffText).
Usage: diff_inline_missing_line_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
SEEDS = 1200

SCRIPT = r"""
local api, fn = vim.api, vim.fn
vim.o.swapfile, vim.o.hidden, vim.o.more, vim.o.columns, vim.o.lines = false, true, false, 100, 40
local state = 0
local function r(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n + 1
end
local function pick(t) return t[r(#t)] end
local words = { 'ab', 'cd ', 'a', 'b', '(', ' ', 'xy', 'é ', 'x' }
local function text(n)
  local t = {}
  for i = 1, n do t[i] = pick(words) end
  return table.concat(t)
end
local function changed(s)
  for _ = 1, r(4) do
    local at = fn.byteidx(s, r(fn.strchars(s) + 1) - 1)
    local rest = fn.strcharpart(s:sub(at + 1), r(4) - 1)
    s = s:sub(1, at) .. pick(words) .. rest
  end
  return s
end
local answers = {}
for seed = 1, tonumber(vim.env.SEEDS) do
  state = seed * 7919
  for _ = 1, 5 do r(2) end
  vim.cmd 'silent! diffoff!'
  vim.cmd 'silent! only!'
  vim.cmd 'silent! %bwipeout!'
  vim.o.diffopt = 'internal,filler,inline:' .. pick { 'char', 'word', 'char' } .. pick { '', ',iwhite', ',iwhiteall' }
  local line = text(3 + r(8))
  for buffer = 1, 3 + r(2) do
    if buffer > 1 then vim.cmd 'vnew' end
    api.nvim_buf_set_lines(0, 0, -1, false, buffer == 1 and { 'top', 'end' } or { 'top', changed(line), 'end' })
    vim.cmd 'diffthis'
  end
  local rows = { vim.o.diffopt }
  for window = 1, fn.winnr '$' do
    vim.cmd(window .. 'wincmd w')
    local shown, colors = fn.getline(2), {}
    for column = 1, #shown do colors[column] = fn.synIDattr(fn.diff_hlID(2, column), 'name'):sub(5, 5) end
    rows[#rows + 1] = shown .. ' | ' .. table.concat(colors)
  end
  answers[seed] = rows
end
fn.writefile({ vim.json.encode(answers) }, vim.env.ANSWERS)
vim.cmd 'qall!'
"""


def ask(binary: Path) -> list:
    with tempfile.TemporaryDirectory(prefix="diff-inline-") as tmp:
        home = Path(tmp)
        (home / "t.lua").write_text(SCRIPT)
        env = editor_env(binary, home, SEEDS=str(SEEDS), ANSWERS=str(home / "answers"))
        run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.lua")],
                             env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        if not (home / "answers").exists():
            raise SystemExit(f"FAIL: {binary} ended with {run.returncode}: {run.stderr[-300:]!r}")
        return json.loads((home / "answers").read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    want, got = ask(ORACLE), ask(binary)
    wrong = [(seed, *rows) for seed, rows in enumerate(zip(want, got, strict=True), 1) if rows[0] != rows[1]]
    for seed, nvim, rvim in wrong[:5]:
        print(f"FAIL seed {seed}\n  nvim {nvim}\n  rvim {rvim}")
    print(f"diff_inline_missing_line_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
