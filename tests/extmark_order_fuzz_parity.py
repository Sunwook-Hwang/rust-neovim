#!/usr/bin/env python3
"""Extmarks at one position are listed in nvim's order after any mix of edits, undo and redo (#214).

Seeded random scripts set, move and delete marks (both gravities, ranges, invalidate, undo_restore)
and edit, undo and redo in a small buffer, so that many marks share a position. After every step the
marks, in order and with their ranges, must equal nvim's. `SEEDS` and `STEPS` widen the search.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local api = vim.api
local state
local function rnd(n)
  state = (state * 1103515245 + 12345) % 2147483648
  return math.floor(state / 65536) % n
end
local ns = api.nvim_create_namespace('order')
local words = { '', 'a', 'bc d', '한글', 'long line of text' }
local function lines(count)
  local list = {}
  for i = 1, count do list[i] = words[rnd(#words) + 1] end
  return list
end
local function position()
  local row = rnd(api.nvim_buf_line_count(0))
  return row, rnd(#api.nvim_buf_get_lines(0, row, row + 1, true)[1] + 1)
end
local function range()
  local r1, c1 = position()
  local r2, c2 = position()
  if r2 < r1 or (r2 == r1 and c2 < c1) then return r2, c2, r1, c1 end
  return r1, c1, r2, c2
end
local function flag() return rnd(2) == 0 end
local limit
local steps = {
  function()
    local r1, c1, r2, c2 = range()
    local opts = { id = rnd(limit) + 1, right_gravity = flag(), strict = false }
    if flag() then
      opts.end_row, opts.end_col, opts.end_right_gravity = r2, c2, flag()
      if rnd(3) == 0 then opts.invalidate = true end
    end
    if rnd(4) == 0 then opts.undo_restore = false end
    if rnd(4) == 0 then opts.virt_text = { { 'v' } } end
    api.nvim_buf_set_extmark(0, ns, r1, c1, opts)
  end,
  function() api.nvim_buf_del_extmark(0, ns, rnd(limit) + 1) end,
  function()
    local r1, c1, r2, c2 = range()
    api.nvim_buf_set_text(0, r1, c1, r2, c2, lines(1 + rnd(3)))
  end,
  function()
    local first = rnd(api.nvim_buf_line_count(0))
    api.nvim_buf_set_lines(0, first, first + rnd(3), false, lines(rnd(3)))
  end,
  function() vim.fn.setline(rnd(api.nvim_buf_line_count(0)) + 1, words[rnd(#words) + 1]) end,
  function() vim.cmd('silent! undo') end,
  function() vim.cmd('silent! redo') end,
  function() vim.cmd('silent! undo ' .. rnd(vim.fn.undotree().seq_last + 1)) end,
  function() vim.cmd('silent! ' .. rnd(api.nvim_buf_line_count(0)) .. 'move $') end,
  function() vim.o.undolevels = vim.o.undolevels end, -- a new undo block
}
local weights = { 1, 1, 1, 1, 2, 3, 3, 4, 5, 5, 6, 6, 6, 7, 8, 9, 10, 10, 10 }
local results = {}
local function all()
  for seed = 1, tonumber(vim.env.SEEDS) do
    vim.cmd('enew!')
    state, limit = seed * 7919 + 13, ({ 6, 20, 90 })[seed % 3 + 1]
    api.nvim_buf_set_lines(0, 0, -1, true, lines(4))
    local log = {}
    for step = 1, tonumber(vim.env.STEPS) * (limit == 90 and 3 or 1) do
      local kind = weights[rnd(#weights) + 1]
      local ok, err = pcall(steps[kind])
      local marks = {}
      for _, mark in ipairs(api.nvim_buf_get_extmarks(0, ns, 0, -1, { details = true })) do
        local detail = mark[4]
        marks[#marks + 1] = table.concat({ mark[1], '@', mark[2], ',', mark[3], detail.right_gravity and 'R' or 'L',
          detail.end_row or '', ',', detail.end_col or '', detail.end_right_gravity and 'R' or '', detail.invalid and '!' or '' })
      end
      log[step] = kind .. (ok and '' or tostring(err)) .. ': ' .. table.concat(marks, ' ')
    end
    results[seed] = log
  end
end
local ok, err = xpcall(all, debug.traceback)
vim.fn.writefile({ vim.json.encode(ok and results or err) }, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path, home: Path, seeds: int, steps: int) -> list[list[str]]:
    home.mkdir()
    script, out = home / "case.lua", home / "out.json"
    script.write_text(LUA, encoding="utf-8")
    process = subprocess.run(
        [binary, "--headless", "--clean", "-n", "-i", "NONE", "-S", script],
        env=editor_env(binary, home, OUT=str(out), SEEDS=str(seeds), STEPS=str(steps)),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=600,
    )
    assert out.exists(), (process.returncode, process.stderr.decode(errors="replace")[-2000:])
    results = json.loads(out.read_text(encoding="utf-8"))
    assert isinstance(results, list), results
    return results


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seeds", type=int, default=150)
    parser.add_argument("--steps", type=int, default=60)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as scratch:
        got = run(args.binary.resolve(), Path(scratch) / "rvim", args.seeds, args.steps)
        want = run(Path(pinned_nvim()), Path(scratch) / "nvim", args.seeds, args.steps)
    bad = 0
    for seed, (g, w) in enumerate(zip(got, want, strict=True), 1):
        step = next((i for i, pair in enumerate(zip(g, w, strict=True)) if pair[0] != pair[1]), None)
        if step is None:
            continue
        bad += 1
        if bad <= 5:
            print(f"seed {seed} step {step + 1}\n  before {w[step - 1]}\n  rvim   {g[step]}\n  nvim   {w[step]}")
    if bad:
        raise SystemExit(f"FAIL: {bad} of {len(want)} scripts list the marks differently")
    print(f"PASS: the marks equal nvim's after each of {sum(map(len, want))} steps")


if __name__ == "__main__":
    main()
