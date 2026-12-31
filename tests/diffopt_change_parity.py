#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for windows in diff mode when 'diffopt' changes.

Each new value takes effect at once: folds, filler lines and highlights of both windows after every
:set, for each 'diffopt' item, in one and in two tab pages, and after a value that is an error.

usage: diffopt_change_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

PROBE = r"""
local api, fn = vim.api, vim.fn
vim.o.columns, vim.o.lines = 100, 40
local left, right = {}, {}
for i = 1, 60 do left[i], right[i] = 'line ' .. i, 'line ' .. i end
left[20], right[20] = 'some words here', 'some other words'
right[40] = 'Line  40'
table.insert(right, 50, 'added')
vim.cmd('edit a')
api.nvim_buf_set_lines(0, 0, -1, false, left)
vim.cmd('diffthis | vnew b')
api.nvim_buf_set_lines(0, 0, -1, false, right)
vim.cmd('diffthis | redraw!')

local function state()
  vim.cmd('redraw')
  local seen = {}
  for _, win in ipairs(api.nvim_tabpage_list_wins(0)) do
    api.nvim_win_call(win, function()
      local folds, lnum = {}, 1
      while lnum <= fn.line('$') do
        local last = fn.foldclosedend(lnum)
        if last > 0 then folds[#folds + 1] = lnum .. '-' .. last end
        lnum = math.max(last, lnum) + 1
      end
      local fill, hl = {}, {}
      for i = 1, fn.line('$') + 1 do
        fill[i] = fn.diff_filler(i)
        for col = 1, 16, 3 do hl[#hl + 1] = fn.synIDattr(fn.diff_hlID(i, col), 'name') end
      end
      seen[#seen + 1] = { folds, table.concat(fill), table.concat(hl, ','), vim.wo.foldcolumn,
                          fn.line('w0'), fn.line('w$') }
    end)
  end
  return seen
end

local values = {
  'internal,filler,context:2', 'internal,filler,context:8', 'internal,filler,context:4',
  'internal,context:0', 'internal,context:4', 'internal,filler', 'internal,filler,context:99999999999',
  'internal,filler,context:3,foldcolumn:4', 'internal,filler,context:x', 'filler,internal,icase,context:3',
  'internal,filler,iwhite,context:1', 'internal,filler,context:1,linematch:60',
  'internal,filler,context:5,algorithm:patience', 'internal,filler,context:2,inline:word',
  'internal,filler,context:9,inline:none', 'internal,filler,horizontal,vertical,context:4', '',
}
local out = {}
local function sweep(where)
  for i, value in ipairs(values) do
    local ok, err = pcall(vim.cmd, 'set diffopt=' .. value)
    out[('%s %d diffopt=%s'):format(where, i, value)] = { ok and '' or err, state() }
  end
  vim.cmd('set diffopt=internal,filler,context:2')
  for _, change in ipairs({ '+=context:7', '-=context:7', '+=context:3', '-=filler', '&' }) do
    vim.cmd('set diffopt' .. change)
    out[where .. ' diffopt' .. change] = state()
  end
end
sweep('one tab')
vim.cmd('set diffopt=internal,filler,foldcolumn:3 | diffoff! | diffthis | wincmd p | diffthis')
out['foldcolumn of a new diff'] = state()
vim.cmd('tab split | tabnew | edit c')
sweep('hidden')
vim.cmd('tabfirst')
out['seen from the first tab'] = state()
sweep('first of three tabs')
fn.writefile({ vim.json.encode(out) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="diffopt-") as home:
        probe = Path(home) / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-c", f"luafile {probe}", "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=120,
        )
        out = Path(home) / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    want, got = run(oracle_path()), run(binary)
    narrow, wide = (want[f"one tab {i} diffopt=internal,filler,context:{n}"][1][0][0]
                    for i, n in ((1, 2), (2, 8)))
    assert narrow and wide and narrow != wide, (narrow, wide)
    failed = [name for name in want if got[name] != want[name]]
    for name in failed[:3]:
        print(f"{name}:\n  nvim {json.dumps(want[name])[:900]}\n  rvim {json.dumps(got[name])[:900]}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ: {'; '.join(failed)}")
    print(f"PASS: a new 'diffopt' takes effect at once ({len(want)} states)")


if __name__ == "__main__":
    main()
