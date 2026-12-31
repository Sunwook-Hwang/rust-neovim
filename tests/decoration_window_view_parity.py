#!/usr/bin/env python3
"""A decoration leaves the view of every window that shows the buffer where nvim leaves it (#196).

Each case puts the text in the current window, a split, another tab page or a float, scrolls that
window (its cursor on or off its screen), adds one decoration and compares the view of the window
after a redraw and after the window was entered. `--every N` runs every Nth case (default 7).
"""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

LUA = r"""
local every, out = tonumber(vim.env.EVERY), vim.env.OUT
local api, ns, diag = vim.api, vim.api.nvim_create_namespace('view'), vim.api.nvim_create_namespace('diag')
vim.o.lines, vim.o.columns, vim.o.swapfile = 24, 60, false
local long = ('word '):rep(40)
local function mark(opts)
  return function(row) api.nvim_buf_set_extmark(0, ns, row, 0, opts) end
end
local function diagnostic(config)
  return function(row)
    vim.diagnostic.config(vim.tbl_extend('force', { signs = false, underline = false }, config))
    vim.diagnostic.set(diag, 0, { { lnum = row, col = 0, message = 'one\ntwo', severity = 1 } })
  end
end
local kinds = {
  { 'virt_lines', mark { virt_lines = { { { 'a' } }, { { 'b' } } } } },
  { 'virt_lines_above', mark { virt_lines = { { { 'a' } }, { { 'b' } } }, virt_lines_above = true } },
  { 'eol', mark { virt_text = { { long } } } },
  { 'eol_wrap', mark { virt_text = { { long } }, virt_text_pos = 'overlay' } },
  { 'inline', mark { virt_text = { { long } }, virt_text_pos = 'inline' } },
  { 'conceal_lines', mark { end_row = nil, conceal_lines = '' } },
  { 'conceal', mark { end_col = 3, conceal = '' } },
  { 'sign', mark { sign_text = '>>' } },
  { 'hl', mark { end_col = 3, hl_group = 'Error' } },
  { 'fold', function(row) vim.cmd(('%d,%dfold'):format(row - 1, row + 2)) end },
  { 'diag_signs', diagnostic { signs = true } },
  { 'diag_underline', diagnostic { underline = true } },
  { 'diag_text', diagnostic { virtual_text = true } },
  { 'diag_lines', diagnostic { virtual_lines = true } },
}
local text = {}
for i = 1, 40 do text[i] = i % 5 == 0 and i .. ' ' .. long or 'line ' .. i end

local function view(win)
  local info = vim.fn.getwininfo(win)[1]
  local cursor = api.nvim_win_get_cursor(win)
  local saved = api.nvim_win_call(win, vim.fn.winsaveview)
  return { info.topline, info.botline, info.textoff, saved.topfill, saved.skipcol, cursor[1], cursor[2] }
end
local layouts = {
  current = function() return api.nvim_get_current_win() end,
  split = function() vim.cmd('split') local win = api.nvim_get_current_win() vim.cmd('wincmd p') return win end,
  tab = function() vim.cmd('tab split') local win = api.nvim_get_current_win() vim.cmd('tabprevious') return win end,
  float = function()
    return api.nvim_open_win(0, false, { relative = 'editor', row = 2, col = 20, width = 30, height = 8 })
  end,
}
local n, results = 0, {}
local function case(kind, layout, row, top, off, so, sms, wrap)
  n = n + 1
  if n % every ~= 0 then return end
  vim.cmd('silent! tabonly')
  vim.cmd('1wincmd w')
  vim.cmd('silent! only!')
  vim.cmd('enew!')
  assert(#api.nvim_list_wins() == 1)
  vim.bo.bufhidden = 'wipe'
  vim.o.scrolloff, vim.o.signcolumn, vim.o.conceallevel = so, 'auto', 2
  vim.wo.smoothscroll, vim.wo.wrap = sms, wrap
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  local win = layouts[layout]()
  vim.cmd('redraw')
  api.nvim_win_call(win, function()
    vim.fn.winrestview { topline = top, lnum = off and (top > 20 and top - 3 or top + 1) or top + 6, col = 0 }
  end)
  vim.cmd('redraw')
  local before = view(win)
  local ok, err = pcall(kind[2], row)
  vim.cmd('redraw')
  local after = view(win)
  api.nvim_set_current_win(win)
  vim.cmd('redraw')
  local entered = view(win)
  local name = ('%s in %s at %d, topline %d, cursor off %s, so=%d sms=%s wrap=%s'):format(
    kind[1], layout, row + 1, top, off, so, sms, wrap)
  results[#results + 1] = { name, before, after, entered, ok or err }
  vim.diagnostic.reset(diag, 0)
end
local function all()
  for _, kind in ipairs(kinds) do
    for _, layout in ipairs { 'current', 'split', 'tab', 'float' } do
      for _, top in ipairs { 1, 14, 34 } do
        for _, row in ipairs { math.max(top - 8, 2), top + 1, top + 4, 37 } do
          for _, off in ipairs { false, true } do
            for _, so in ipairs { 0, 5 } do
              for _, sms in ipairs { false, true } do
                for _, wrap in ipairs { true, false } do
                  case(kind, layout, row, top, off, so, sms, wrap)
                end
              end
            end
          end
        end
      end
    end
  end
end
local ok, err = xpcall(all, debug.traceback)
vim.fn.writefile({ vim.json.encode(ok and results or err) }, out)
vim.cmd('qa!')
"""


def run(binary: Path, every: int, home: Path) -> list:
    home.mkdir()
    script, out = home / "case.lua", home / "out.json"
    script.write_text(LUA, encoding="utf-8")
    process = subprocess.run(
        [binary, "--headless", "--clean", "-n", "-i", "NONE", "-S", script],
        env=editor_env(binary, home, EVERY=str(every), OUT=str(out)),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=600,
    )
    assert out.exists(), process.stderr.decode(errors="replace")[-2000:]
    results = json.loads(out.read_text(encoding="utf-8"))
    assert isinstance(results, list), results
    return results


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--every", type=int, default=7)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as scratch:
        got = run(args.binary.resolve(), args.every, Path(scratch) / "rvim")
        want = run(Path(pinned_nvim()), args.every, Path(scratch) / "nvim")
    assert len(got) == len(want) > 0
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    for g, w in bad[:12]:
        print(f"{w[0]}\n  rvim {g[1:]}\n  nvim {w[1:]}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} window views differ from nvim")
    print(f"PASS: {len(want)} window views equal nvim's")


if __name__ == "__main__":
    main()
