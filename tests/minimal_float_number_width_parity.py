#!/usr/bin/env python3
"""The width of the number column of a float is the one of nvim 0.12.6 when its options change after it
was opened: `style=minimal` over a window with 'statuscolumn', then 'number', 'relativenumber',
'numberwidth', 'signcolumn' or 'statuscolumn', with virtual lines, wrapped lines, folds and buffers
longer and shorter than the float.

    minimal_float_number_width_parity.py <editor binary>
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local ns, out = vim.api.nvim_create_namespace('a'), {}
vim.o.lines, vim.o.columns = 24, 60
local outer = {'stc=%l\\ ', 'stc=%l\\  nu', 'stc=%s%=%l\\  rnu nuw=6', 'nu', '', 'stc=%C%l nu scl=number'}
local after = {'nu', 'rnu', 'nu rnu nuw=2', 'stc=%l| nu', 'nu scl=number', 'fdc=2 nu'}
local marks = {'none', 'above', 'below', 'above 3'}
local views = {{'abc', 8, 1}, {'abc', 8, 6}, {('w'):rep(70), 12, 1}, {('w'):rep(200), 120, 100}, {'abc', 3, 2}, {'a\tb', 1200, 1200}}
local places = {{enter = true}, {enter = false}, {enter = true, late = true}, {enter = true, split = true}}
for _, options in ipairs(outer) do for _, mark in ipairs(marks) do for _, view in ipairs(views) do
  for p, place in ipairs(places) do for a, later in ipairs(after) do
    vim.cmd('silent! only! | silent! fclose! | silent! bwipeout! | silent! enew! | set stc& nu& rnu& nuw& scl& fdc& stl&')
    local lines = {}
    for i = 1, view[2] do lines[i] = i % 3 == 1 and view[1] or 'x' .. i end
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    if mark ~= 'none' then
      local rows = {}
      for i = 1, mark == 'above 3' and 3 or 1 do rows[i] = {{'v'}} end
      vim.api.nvim_buf_set_extmark(0, ns, view[3] - 1, 0, {virt_lines = rows, virt_lines_above = mark ~= 'below'})
    end
    vim.cmd('setl ' .. options)
    vim.api.nvim_win_set_cursor(0, {view[3], 0})
    vim.cmd('redraw')
    local config = {relative = 'editor', row = 9, col = 20, width = 30, height = 5}
    if place.split then config = {split = 'below', height = 5} end
    if not place.late then config.style = 'minimal' end
    local win = vim.api.nvim_open_win(0, place.enter, config)
    if place.late then
      vim.cmd('redraw')
      vim.api.nvim_win_set_config(win, {style = 'minimal'})
    end
    if a % 2 == 1 then vim.cmd('redraw') end
    local seen = {}
    local function look()
      seen[#seen + 1] = vim.fn.getwininfo(win)[1].textoff
      vim.cmd('redraw')
      local at = vim.api.nvim_win_get_position(win)
      seen[#seen + 1] = vim.fn.getwininfo(win)[1].textoff
      for row = 1, 3 do
        local cells = {}
        for column = 1, 9 do cells[column] = vim.fn.screenstring(at[1] + row, at[2] + column) end
        seen[#seen + 1] = table.concat(cells)
      end
    end
    vim.api.nvim_win_call(win, function() vim.cmd('setl ' .. later) end)
    look()
    vim.api.nvim_buf_set_lines(0, -1, -1, false, {'one', 'more'})
    look()
    out[#out + 1] = table.concat({options, mark, #view[1] .. 'x' .. view[2], p, later, table.concat(seen, '~')}, '\t')
  end end
end end end
vim.fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script, out = Path(home, "t.lua"), Path(home, "out")
        script.write_text(SCRIPT)
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script)]
        env = {**editor_env(binary, home), "OUT": str(out)}
        done = subprocess.run(command, env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        assert out.exists(), f"{binary}: no answer, {done.returncode} {done.stderr[-600:]!r}"
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())))
    assert len(actual) == len(expected), f"{len(actual)} answers, the oracle has {len(expected)}"
    failures = [(a, e) for a, e in zip(actual, expected) if a != e]
    for a, e in failures[:6]:
        print(f"  editor {a}\n  oracle {e}")
    print(f"{'FAIL' if failures else 'PASS'} {len(expected)} windows, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
