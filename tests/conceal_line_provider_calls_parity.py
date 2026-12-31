#!/usr/bin/env python3
"""The provider of concealed lines is asked about the same lines as in nvim 0.12.6 (func-ledger #787).

nvim asks whether a line is hidden before it looks for its filler lines in a window in diff mode. rvim
left that out for lines at no change, so `_on_conceal_line` was called less often, and
nvim_win_text_height() counted a line that the provider hides with the first call.
Usage: conceal_line_provider_calls_parity.py [rvi-binary]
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
SEEDS = 150

SCRIPT = r"""
local api, fn = vim.api, vim.fn
vim.o.swapfile, vim.o.hidden, vim.o.more, vim.o.shortmess = false, true, false, 'aAIsFWcqtToO'
local ns = api.nvim_create_namespace 'p'
local asked, marks, answers, state = {}, false, {}, 0
api.nvim_set_decoration_provider(ns, {
  _on_conceal_line = function(_, win, buf, row)
    asked[#asked + 1] = win .. ':' .. row
    if marks and row % 5 == 3 then
      pcall(api.nvim_buf_set_extmark, buf, ns, row, 0, { id = row + 1000, conceal_lines = '' })
    end
  end,
})
local function r(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n + 1
end
local function pick(t) return t[r(#t)] end
local function case(seed)
  state, marks = seed * 7919, false
  vim.cmd 'silent! diffoff!'
  vim.cmd 'silent! only!'
  vim.cmd 'silent! %bwipeout!'
  vim.o.columns, vim.o.lines = 60, 8 + r(12)
  marks = r(2) == 1
  local text = {}
  for i = 1, 8 + r(30) do text[i] = pick({ 'ab ', 'x', '日本 ', '\tq ' }):rep(r(30)) end
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  vim.wo.wrap, vim.wo.conceallevel, vim.wo.scrolloff = r(2) == 1, pick { 2, 2, 3, 1 }, pick { 0, 2 }
  vim.wo.smoothscroll, vim.wo.number = r(4) == 1, r(4) == 1
  vim.o.diffopt = pick { 'internal,filler', 'internal,filler,linematch:40', 'internal' }
  if r(3) == 1 then vim.cmd '3,5fold' end
  if r(3) > 1 then
    vim.cmd 'vnew'
    for _ = 1, 3 do
      table.remove(text, r(#text))
      table.insert(text, r(#text), 'new')
    end
    api.nvim_buf_set_lines(0, 0, -1, false, text)
    vim.wo.conceallevel = pick { 2, 0 }
    vim.cmd 'windo diffthis'
    vim.wo.foldenable = r(2) == 1
  end
  if r(3) == 1 then
    api.nvim_buf_set_extmark(0, ns, r(6), 0, { virt_lines = { { { 'VL' } }, { { 'V2' } } }, virt_lines_above = r(2) == 1 })
  end
  vim.cmd 'redraw'
  asked = {}
  for step = 1, 10 do
    local last, kind, did = fn.line '$', r(9), nil
    if kind <= 2 then
      local first, to = r(last), r(last)
      if first > to then first, to = to, first end
      did = { 'height', first, to, api.nvim_win_text_height(0, { start_row = first - 1, end_row = to - 1 }) }
    elseif kind <= 4 then
      did = { pick { 'redraw', 'redraw!' } }
      vim.cmd(did[1])
    elseif kind == 5 then
      fn.cursor(r(last), r(20))
      did = { 'screenpos', fn.screenpos(0, r(last), 1) }
    elseif kind == 6 then
      local line = r(last)
      api.nvim_buf_set_lines(0, line - 1, line, false, r(2) == 1 and { 'changed', 'more' } or { 'changed' })
      did = { 'edit', line }
    else
      local key = pick { '\5', '\25', '\4', '\21', '\6', '\2', 'j', 'k', 'G', 'gg', 'zt', 'zb', 'zz', 'L', 'H', 'dd', '3\5' }
      vim.cmd('silent! normal! ' .. key)
      did = { 'key', fn.keytrans(key) }
    end
    local rows = table.concat(asked, ' ')
    local view = { fn.winsaveview(), fn.winline(), fn.line 'w0', fn.line 'w$' }
    answers[#answers + 1] = { seed, step, did, rows, view }
    asked = {}
  end
end
for seed = 1, tonumber(vim.env.SEEDS) do case(seed) end
fn.writefile({ vim.json.encode(answers) }, vim.env.ANSWERS)
vim.cmd 'qall!'
"""


def ask(binary: Path) -> list:
    with tempfile.TemporaryDirectory(prefix="conceal-calls-") as tmp:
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
    if not any(row[3] for row in want):
        raise SystemExit("FAIL: the provider was never asked")
    wrong = [(nvim, rvim) for nvim, rvim in zip(want, got, strict=True) if nvim != rvim]
    for nvim, rvim in wrong[:5]:
        print(f"FAIL seed {nvim[0]} step {nvim[1]}\n  nvim {nvim[2:]}\n  rvim {rvim[2:]}")
    print(f"conceal_line_provider_calls_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
