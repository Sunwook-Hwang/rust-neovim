#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the screen after edits near lines hidden by 'conceal_lines' (#751).

nvim_buf_set_lines moves the marks that hide lines without asking for a redraw of them. What the
window then draws depends on the lines that it remembers: a line that a mark hides now can stay on the
screen, but the line below it must not go missing.

usage: conceal_lines_edit_above_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local api, fn = vim.api, vim.fn
vim.o.lines, vim.o.columns = 14, 30
local ns = api.nvim_create_namespace('t')
local function screen()
  vim.cmd('redraw')
  local rows = {}
  for row = 1, 12 do
    local cells = {}
    for col = 1, 12 do cells[col] = fn.screenstring(row, col) end
    rows[row] = table.concat(cells)
  end
  return rows
end
local seed = 7
local function random(n)
  seed = (seed * 16807) % 2147483647
  return seed % n
end
local out = {}
for _, option in ipairs({ 'nonumber', 'number', 'relativenumber', 'wrap', 'foldmethod=manual' }) do
  for run = 1, 40 do
    vim.cmd('enew! | setlocal nowrap nonumber norelativenumber conceallevel=2 | setlocal ' .. option)
    local lines = {}
    for i = 1, 5 + random(12) do lines[i] = 'L' .. i .. (i % 5 == 0 and (' long'):rep(9) or '') end
    api.nvim_buf_set_lines(0, 0, -1, false, lines)
    if run == 1 then
      api.nvim_buf_set_extmark(0, ns, 1, 0, { conceal_lines = '' })
    else
      for _ = 1, 1 + random(3) do
        local row = random(#lines)
        api.nvim_buf_set_extmark(0, ns, row, 0, { end_row = math.min(row + random(3), #lines - 1), conceal_lines = '' })
      end
    end
    if option:find('fold') then vim.cmd('silent! 3,4fold') end
    local steps = { screen() }
    for step = 1, run == 1 and 1 or 6 do
      local count = api.nvim_buf_line_count(0)
      local first = run == 1 and 0 or random(count)
      local last = run == 1 and 3 or math.min(first + random(4), count)
      local new = {}
      for i = 1, run == 1 and 3 or random(4) do new[i] = ('N%d.%d'):format(step, i) end
      api.nvim_buf_set_lines(0, first, last, false, new)
      steps[#steps + 1] = screen()
    end
    out[('%s, run %d'):format(option, run)] = steps
  end
end
fn.writefile({ vim.json.encode(out) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with same_directory() as home:
        script = home / "script.lua"
        script.write_text(SCRIPT, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True,
            timeout=120,
        )
        out = home / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    want, got = run(oracle_path()), run(Path(sys.argv[1]).resolve())
    failed = [name for name in want if want[name] != got[name]]
    for name in failed[:3]:
        step = next(i for i, (a, b) in enumerate(zip(want[name], got[name], strict=True)) if a != b)
        print(f"--- {name}, step {step}\nnvim {want[name][step]}\nrvim {got[name][step]}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ: {'; '.join(failed[:40])}")
    print(f"PASS: edits near concealed lines draw what nvim draws ({len(want)} runs)")


if __name__ == "__main__":
    main()
