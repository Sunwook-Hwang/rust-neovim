#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the sign column after lines are added, removed or moved.

The buffer keeps a count of rows by number of signs, and the automatic sign column (with
'statuscolumn', or 'signcolumn' auto:N) takes its width from it. Every edit that moves a sign to
another row must keep that count: the screen is compared after each edit, undo and redo, for signs
placed by :sign, by extmarks, two in one row and one over a range, and after a seeded mix of edits.

usage: signcolumn_line_change_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

PROBE = r"""
local api = vim.api
vim.o.columns, vim.o.lines, vim.o.swapfile = 40, 16, false
vim.cmd('sign define A text=>>\nsign define B text=!!')
local ns = api.nvim_create_namespace('t')

local function screen()
  vim.cmd('redraw')
  local rows = {}
  for row = 1, 13 do
    local cells = {}
    for col = 1, 24 do cells[col] = vim.fn.screenstring(row, col) end
    rows[row] = table.concat(cells)
  end
  return table.concat(rows, '\n')
end

local signs = {
  one = function() vim.cmd('sign place 1 line=4 name=A') end,
  two = function() vim.cmd('sign place 1 line=4 name=A\nsign place 2 line=4 name=B') end,
  extmarks = function()
    api.nvim_buf_set_extmark(0, ns, 3, 0, { sign_text = 'x' })
    api.nvim_buf_set_extmark(0, ns, 3, 0, { sign_text = 'y', invalidate = true })
    api.nvim_buf_set_extmark(0, ns, 7, 0, { sign_text = 'z', invalidate = true })
  end,
  range = function()
    api.nvim_buf_set_extmark(0, ns, 3, 0, { sign_text = 'r', end_row = 6, invalidate = true })
    vim.cmd('sign place 1 line=5 name=A')
  end,
}
local options = {
  { statuscolumn = '%s%l|', signcolumn = 'auto' },
  { statuscolumn = '%l|', signcolumn = 'number' },
  { statuscolumn = '%C%s%=%l ', signcolumn = 'auto:3' },
  { statuscolumn = '', signcolumn = 'auto:3' },
  { statuscolumn = '', signcolumn = 'auto:1-2' },
  { statuscolumn = '', signcolumn = 'auto' },
}
local function set_lines(first, last, lines)
  return function() api.nvim_buf_set_lines(0, first, last, false, lines) end
end
local edits = {
  dd = '1normal! dd', d3j = '1normal! d3j', dG = '4normal! dG', dgg = '4normal! dgg',
  J = '1normal! J', J4 = '2normal! 4J', O = '1normal! Onew', o = '4normal! onew',
  m_down = '1move 6', m_up = '9move 0', m_sign = '4move $', m_range = '3,5move 0',
  t = '1,2t 5', join = '2,5join', split = [[4s/n/\r/]], g_d = 'g/[1379]/d', g_m = 'g/./move 0',
  g_J = 'g/[27]/join', put = '1,2yank | 2put', P = [[1,2yank | exe "normal! ggP"]],
  sort = 'sort!', filter = '2,6!sort -r', read = '1read !echo x', delete = '%delete',
  block = [[exe "normal! gg\<C-V>jd"]], visual = 'normal! 2GVjd',
  buf_del = set_lines(0, 1, {}), buf_ins = set_lines(0, 0, { 'a', 'b' }),
  buf_swap = set_lines(1, 6, { 'a' }), buf_all = set_lines(0, -1, { 'a', 'b', 'c', 'd', 'e' }),
  buf_text = function() api.nvim_buf_set_text(0, 1, 2, 3, 1, { 'p', 'q', 'r', 's' }) end,
  move_mark = function()
    for _, mark in ipairs(api.nvim_buf_get_extmarks(0, ns, 0, -1, {})) do
      api.nvim_buf_set_extmark(0, ns, 1, 0, { id = mark[1], sign_text = 'm' })
    end
  end,
  unplace = function()
    vim.cmd('1delete | sign unplace *')
    api.nvim_buf_clear_namespace(0, ns, 0, -1)
  end,
}
local function run(edit)
  if type(edit) == 'function' then edit() else vim.cmd('silent ' .. edit) end
end
local function start(place, opts)
  vim.cmd('enew!')
  local lines = {}
  for i = 1, 9 do lines[i] = 'line' .. i end
  local undolevels = vim.bo.undolevels
  vim.bo.undolevels = -1
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.bo.undolevels = undolevels
  vim.o.number = true
  for name, value in pairs(opts) do vim.wo[name] = value end
  place()
  return screen()
end

local out = {}
for sign, place in pairs(signs) do
  for i, opts in ipairs(options) do
    for name, edit in pairs(edits) do
      local seen = { start(place, opts) }
      run(edit)
      seen[2] = screen()
      vim.cmd('silent! undo')
      seen[3] = screen()
      vim.cmd('silent! redo')
      seen[4] = screen()
      vim.cmd('bwipe!')
      out[('%s, %s, option set %d'):format(name, sign, i)] = seen
    end
  end
end

local names = vim.tbl_keys(edits)
table.sort(names)
local seed = 7
local function random(n)
  seed = (seed * 16807) % 2147483647
  return seed % n + 1
end
for i, opts in ipairs(options) do
  local seen = { start(signs.range, opts) }
  signs.two()
  for step = 1, 80 do
    local kind = random(6)
    if kind == 1 then vim.cmd('silent! undo')
    elseif kind == 2 then vim.cmd('silent! redo')
    elseif kind == 3 then
      vim.fn.sign_place(0, '', 'A', '', { lnum = random(vim.fn.line('$')) })
    else pcall(run, edits[names[random(#names)]]) end
    seen[#seen + 1] = screen()
  end
  out['mix, option set ' .. i] = seen
end
vim.fn.writefile({ vim.json.encode(out) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="signcolumn-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=300,
        )
        out = Path(home) / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    want, got = run(oracle_path()), run(binary)
    shown = want["dd, one, option set 1"][1].splitlines()[2]
    assert shown.startswith(">>"), f"the probe shows no sign: {shown!r}"
    failed = []
    for name, screens in want.items():
        for step, (a, b) in enumerate(zip(screens, got[name], strict=True)):
            if a != b:
                failed.append(name)
                if len(failed) <= 3:
                    print(f"--- {name}, screen {step}\nnvim:\n{a}\nrvim:\n{b}")
                break
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ: {'; '.join(failed[:40])}")
    print(f"PASS: the sign column follows every line change ({len(want)} sequences)")


if __name__ == "__main__":
    main()
