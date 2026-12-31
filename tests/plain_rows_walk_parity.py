#!/usr/bin/env python3
"""The bottom line of a window and the row of the cursor are where nvim 0.12.6 has them.

Both are found by a walk over the lines of the window. When neither folds nor filler lines nor concealed
lines give a line its height, what the walk needs of the window and its options is looked up once before
it. This compares the answers of random steps over windows with and without what makes that wrong:
'wrap', 'list', 'linebreak', 'smoothscroll', a skipped part of the first line, folds of each method (also
before they are computed), conceal, virtual lines, inline text, diff filler, columns beside the text. The
windows get any height, also none at all.

Usage: plain_rows_walk_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
local seed = 7
local function random(n) seed = (seed * 48271) % 2147483647 return seed % n + 1 end
local function one(of) return of[random(#of)] end
local pieces = { 'word ', '\t', '\237\149\156', 'e\204\129', '\1', ('x'):rep(70), '  ', 'long text of a line, ', '{{{', '}}}', '' }
local function line()
  local parts = {}
  for i = 1, random(9) - 1 do parts[i] = one(pieces) end
  return table.concat(parts)
end
local space = vim.api.nvim_create_namespace('walk')
local options = { 'wrap', 'nowrap', 'wrap', 'list', 'nolist', 'linebreak', 'nolinebreak', 'smoothscroll', 'nosmoothscroll',
  'number', 'nonumber', 'foldcolumn=auto', 'foldcolumn=2', 'foldcolumn=0', 'signcolumn=yes', 'signcolumn&', 'tabstop=3',
  'tabstop&', 'vartabstop=2,9', 'vartabstop&', 'showbreak=>>', 'showbreak=', 'breakindent', 'nobreakindent',
  'foldmethod=marker', 'foldmethod=indent', 'foldmethod=manual', 'foldmethod=manual', 'foldlevel=0', 'foldlevel=9',
  'nofoldenable', 'nofoldenable', 'foldenable', 'conceallevel=2', 'conceallevel=0', 'conceallevel=0', 'scrolloff=3',
  'scrolloff=0', 'cpoptions+=n', 'cpoptions-=n', 'display=uhex', 'display&', 'virtualedit=all', 'virtualedit=' }
local steps = {
  function() vim.cmd('silent! setlocal ' .. one(options)) end,
  function() vim.cmd('silent! setlocal ' .. one(options)) end,
  function() vim.cmd('silent! normal! ' .. one({ '\4', '\21', '\6', '\2', 'zt', 'zb', 'zz', 'G', 'gg', 'L', 'M', 'H', '5\5', '3\25', 'gj', 'gk', '$', '12|', 'zjzfj', 'zo', 'zM', 'zR', 'dd', 'P', 'ofoo\27', 'zE' })) end,
  function() vim.cmd('silent! normal! ' .. one({ '\5', '\25', '9j', '7k', 'g$', '0', '\4', '\21' })) end,
  function() vim.api.nvim_buf_set_lines(0, random(vim.fn.line('$')) - 1, -1, false, { line(), line(), line(), line(), line(), line() }) end,
  function() vim.cmd('silent! ' .. one({ 'split', 'vsplit', 'wincmd w', 'wincmd p', 'close', 'only', 'resize 7', 'vertical resize 23', 'diffthis', 'diffoff!', 'resize 1', 'resize' })) end,
  function() vim.cmd('silent! ' .. one({ 'resize', 'split | resize', 'windo setlocal nowrap | resize', 'windo setlocal wrap' })) end,
  function()
    local row = random(vim.fn.line('$')) - 1
    if random(5) == 1 then return vim.api.nvim_buf_clear_namespace(0, space, 0, -1) end
    vim.api.nvim_buf_set_extmark(0, space, row, 0, one({
      { virt_lines = { { { 'below' } } } }, { virt_lines = { { { 'above' } } }, virt_lines_above = true },
      { virt_text = { { ('inline'):rep(9) } }, virt_text_pos = 'inline' }, { conceal_lines = '' }, { sign_text = '!' } }))
  end,
}
local out = {}
for round = 1, 60 do
  vim.cmd('silent! only! | enew! | set all& | set winminheight=0 | lua vim.o.columns, vim.o.lines = 61, 26')
  local lines = {}
  for i = 1, 20 + random(60) do lines[i] = line() end
  vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
  for step = 1, 60 do
    one(steps)()
    if random(3) == 1 then vim.cmd('redraw') end
    local view = vim.fn.winsaveview()
    local bottoms = vim.tbl_map(function(window) return vim.fn.line('w$', window) end, vim.api.nvim_tabpage_list_wins(0))
    out[#out + 1] = table.concat({ round, step, vim.fn.winnr(), vim.fn.line('w0'), vim.fn.line('w$'), vim.fn.winline(),
      vim.fn.wincol(), view.lnum, view.col, view.topline, view.topfill, view.skipcol, view.leftcol,
      vim.fn.screenpos(0, vim.fn.line('w$'), 1).row, vim.api.nvim_win_text_height(0, {}).all, table.concat(bottoms, ',') }, ' ')
  end
end
vim.fn.writefile(out, 'answers')
vim.cmd('qa!')
"""


def answers(binary: str) -> list[str]:
    with same_directory() as home:
        (home / "probe.lua").write_text(PROBE)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-S", "probe.lua"],
            cwd=home,
            env=editor_env(binary, home),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
        found = home / "answers"
        assert found.exists(), f"{binary}: no answers, exit {done.returncode}: {done.stderr[-600:]}"
        return found.read_text(errors="backslashreplace").splitlines()


def main() -> int:
    binary = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi"
    ours, theirs = answers(str(binary.resolve())), answers(str(oracle_path()))
    if len(theirs) < 3600:
        print(f"FAIL plain_rows_walk_parity: nvim gave {len(theirs)} answers")
        return 1
    wrong = [(a, b) for a, b in zip(ours, theirs) if a != b]
    if wrong or len(ours) != len(theirs):
        for ours_at, theirs_at in wrong[:3]:
            print(f"rvim {ours_at[:300]}\nnvim {theirs_at[:300]}")
        print(f"FAIL plain_rows_walk_parity: {len(wrong)} of {len(theirs)} answers differ, {len(ours)} given")
        return 1
    print(f"PASS plain_rows_walk_parity ({len(theirs)} answers)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
