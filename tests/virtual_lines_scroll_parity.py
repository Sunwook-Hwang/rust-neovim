#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for virtual lines in a window scrolled to the right.

A row can show virtual lines only: those below the last buffer line, or of a line hidden by
'conceal_lines'. Such a row has no text of its own, whatever the window's left column is. The
screen, the left column and any error are compared after every horizontal scroll, for virtual lines
above, below, at both ends of the buffer, with virt_lines_overflow and virt_lines_leftcol, and with
options that look at the text of a row (spell, list, cursorcolumn, colorcolumn, wrap).

usage: virtual_lines_scroll_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

PROBE = r"""
local api, fn = vim.api, vim.fn
vim.o.columns, vim.o.lines = 40, 12
local ns = api.nvim_create_namespace('t')
local function virt(row, opts)
  opts.virt_lines = { { { 'virtual text that is wider than the window is wide', 'Error' } },
                      { { 'x\ty 漢字 end' } } }
  api.nvim_buf_set_extmark(0, ns, row, 0, opts)
end
local places = {
  last_below = function() virt(2, {}) end,
  last_above = function() virt(2, { virt_lines_above = true }) end,
  first_above = function() virt(0, { virt_lines_above = true }) end,
  first_below = function() virt(0, {}) end,
  leftcol = function() virt(2, { virt_lines_leftcol = true }) end,
  scroll = function() virt(2, { virt_lines_overflow = 'scroll' }) end,
  hidden = function()
    virt(1, {})
    api.nvim_buf_set_extmark(0, ns, 1, 0, { end_row = 1, conceal_lines = '' })
  end,
  hidden_last = function()
    virt(2, { virt_lines_overflow = 'scroll' })
    api.nvim_buf_set_extmark(0, ns, 2, 0, { end_row = 2, conceal_lines = '' })
  end,
  inline = function()
    virt(2, {})
    api.nvim_buf_set_extmark(0, ns, 2, math.min(2, #fn.getline(3)), { virt_text = { { 'inline' } }, virt_text_pos = 'inline' })
  end,
}
local settings = {
  plain = '', veall = 'virtualedit=all', list = 'virtualedit=all list',
  spell = 'virtualedit=all spell', crosshair = 'virtualedit=all cursorcolumn cursorline',
  colorcolumn = 'virtualedit=all colorcolumn=50,60', number = 'virtualedit=all number signcolumn=yes',
  bind = 'virtualedit=all scrollbind sidescroll=1', wrap = 'wrap', hidden = 'conceallevel=2 virtualedit=all',
  smooth = 'wrap smoothscroll', rightleft = 'virtualedit=all rightleft',
}
local moves = {
  '40|', '100|', 'zl', '30zl', 'zL', 'zH', 'zs', 'ze', '$', 'j60|', 'G$', '0', 'G90|', 'gg95|', '5zh', '20l',
  '\5', '\25', 'v70|\27', 'zt', 'Gzb', 'O\27', '80|', 'Gdd', 'u', '70|',
}
local function screen(ok, err)
  local drawn, message = pcall(vim.cmd, 'redraw')
  local rows = {}
  for row = 1, 11 do
    local cells = {}
    for col = 1, 40 do cells[col] = fn.screenstring(row, col) .. fn.screenattr(row, col) end
    rows[row] = table.concat(cells, ' ')
  end
  local view = fn.winsaveview()
  return { tostring(err or ''), tostring(message or ''), view.leftcol, view.topline, view.topfill, view.lnum,
           view.col, view.coladd, rows }
end

local out = {}
for place, put in pairs(places) do
  for name, setting in pairs(settings) do
    for _, last in ipairs({ 'last', ('long last line, badd wordd '):rep(4), '' }) do
      vim.cmd('enew! | set nowrap conceallevel=0 virtualedit=')
      vim.cmd('set nolist nospell nocursorcolumn nocursorline colorcolumn= nonumber signcolumn=auto noscrollbind nosmoothscroll norightleft')
      api.nvim_buf_set_lines(0, 0, -1, false, { ('A long first line. '):rep(5), 'middel\tline', last })
      if setting ~= '' then vim.cmd('set ' .. setting) end
      put()
      local seen = { screen() }
      for _, move in ipairs(moves) do seen[#seen + 1] = screen(pcall(vim.cmd, 'normal! ' .. move)) end
      out[('%s %s last=%d'):format(place, name, #last)] = seen
      vim.cmd('bwipe!')
    end
  end
end
fn.writefile({ vim.json.encode({ moves = moves, out = out }) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="virt-lines-") as home:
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
    want, got = run(oracle_path()), run(binary)["out"]
    moves, want = ["start", *want["moves"]], want["out"]
    assert any(seen[2] > 60 and seen[1] == "" for seen in want["last_below veall last=4"])
    failed = []
    for name, screens in want.items():
        for move, a, b in zip(moves, screens, got[name], strict=True):
            if a != b:
                failed.append(name)
                if len(failed) <= 3:
                    print(f"--- {name}, after {move!r}\nnvim {a[:8]}\nrvim {b[:8]}")
                    for x, y in zip(a[8], b[8], strict=True):
                        if x != y:
                            print(f"nvim |{x[:300]}\nrvim |{y[:300]}")
                break
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ: {'; '.join(failed[:40])}")
    print(f"PASS: rows of virtual lines scroll as in nvim ({len(want)} windows, {len(moves)} moves)")


if __name__ == "__main__":
    main()
