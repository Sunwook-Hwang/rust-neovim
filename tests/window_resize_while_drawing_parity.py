#!/usr/bin/env python3
"""Code of the user that changes the height of the window that is drawn.

A decoration provider, 'statuscolumn', 'foldexpr', 'foldtext', a status line or a window bar makes
the window higher or lower. The screen, the first and the last line are those of nvim, after that
redraw, after another one and after a full one.

A window that gets higher than it was ever drawn has no room for its rows in nvim, which writes behind its
array and often ends with a signal: there the redraw has to be right by itself, as the full one
behind it shows, and to begin with the same line as before.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, cmd, fn = vim.api, vim.cmd, vim.fn
local out, ns = assert(io.open('result', 'w')), api.nvim_create_namespace('p')
local sizes = vim.env.HIGHER == '1' and { { 4, 12 }, { 4, 20 }, { 1, 15 } } or { { 4, 5 }, { 1, 9 }, { 4, 15 }, { 12, 4 }, { 20, 1 } }
-- Up and down at each call: nvim then draws a line below its window.
local calls_that_do = vim.env.HIGHER == '1' and { 1, 3, 'each' } or { 1, 3 }
local function screen()
  local rows = {}
  for r = 1, 24 do local cells = {} for c = 1, 30 do cells[c] = fn.screenstring(r, c) end rows[r] = table.concat(cells):gsub('%s+$', '') end
  return fn.line('w0') .. ',' .. fn.line('w$') .. ',' .. fn.winheight(0) .. ' ' .. table.concat(rows, '/')
end
for _, hook in ipairs { 'on_start', 'on_buf', 'on_win', 'on_line', 'on_range', 'on_end', '_on_conceal_line', 'foldexpr', 'foldtext', 'statuscolumn', 'statusline', 'winbar' } do
for _, size in ipairs(sizes) do for _, at in ipairs(calls_that_do) do for _, look in ipairs { 'redraw', 'redraw!' } do for _, top in ipairs { 1, 10 } do
  cmd('silent! only! | silent! %bwipe!')
  cmd('set all& noswapfile nomore hidden laststatus=2 columns=30 lines=24 shm+=I noequalalways')
  api.nvim_set_decoration_provider(ns, {})
  local text = {}
  for i = 1, 60 do text[i] = ('LINE_%02d'):format(i) .. (i % 5 == 0 and (' wrap'):rep(8) or '') end
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  cmd('split')
  local win, armed, calls = api.nvim_get_current_win(), false, 0
  if vim.env.HIGHER ~= '1' then api.nvim_win_set_height(win, 20) cmd('redraw') end
  api.nvim_win_set_height(win, size[1])
  fn.winrestview({ topline = top, lnum = top })
  function _G.Hit(value)
    if armed and api.nvim_get_current_win() == win then
      calls = calls + 1
      if calls == at or at == 'each' and calls <= 30 then
        armed = at == 'each'
        api.nvim_win_set_height(win, calls % 2 == 0 and at == 'each' and size[1] or size[2])
      end
    end
    return value
  end
  if hook:find('^_?on_') then
    vim.wo.conceallevel = hook == '_on_conceal_line' and 2 or 0
    api.nvim_set_decoration_provider(ns, { [hook] = function(_, w) if w == win or hook == 'on_start' or hook == 'on_end' then Hit() end end })
  elseif hook == 'foldexpr' then vim.wo.foldmethod = 'expr' vim.wo.foldexpr = 'v:lua.Hit("0")'
  elseif hook == 'foldtext' then cmd((top + 1) .. ',' .. (top + 2) .. 'fold') vim.wo.foldtext = 'v:lua.Hit("FT")'
  elseif hook == 'statuscolumn' then vim.wo.statuscolumn = '%{v:lua.Hit("")}%l '
  elseif hook == 'statusline' then vim.wo.statusline = '%{v:lua.Hit("S")}%l'
  else vim.wo.winbar = '%{v:lua.Hit("W")}' end
  cmd('redraw') armed = true
  if hook == 'foldexpr' then cmd('normal! zx') end
  out:write('at ', table.concat({ hook, size[1] .. '>' .. size[2], at, look, top }, ' '), '\n') out:flush()
  cmd(look) armed = false
  for _, then_do in ipairs { '', 'redraw', 'redraw!' } do cmd(then_do) out:write('  ', then_do, ': ', screen(), '\n') end
  out:flush()
end end end end end
out:write('at END\n') out:close() cmd('qa!')
"""


def run(binary: str, higher: bool) -> dict[str, list[str]]:
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve()
        (home / "s.lua").write_text(SCRIPT)
        end = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.lua"],
            env={**editor_env(binary, home), "HIGHER": str(int(higher))}, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=900,
        )
        parts = re.split(r"^at (.*)\n", (home / "result").read_text(errors="replace"), flags=re.M)
    if parts[-2] != "END":
        raise SystemExit(f"FAIL: {binary} ends with {end.returncode} at {parts[-2]}: {end.stderr.decode(errors='replace')[-600:]}")
    return {name: [line.split(": ", 1)[1] for line in text.splitlines()] for name, text in zip(parts[1::2], parts[2::2]) if name != "END"}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    binary = str(Path(parser.parse_args().binary).absolute())
    ours, theirs = run(binary, False), run(str(oracle_path()), False)
    failed = [(name, theirs[name], ours[name]) for name in theirs if ours[name] != theirs[name]]
    higher, judged = run(binary, True), 0
    for name, (first, again, full) in higher.items():
        hook, size, at, look, top = name.split()
        # Where nvim leaves a change to the next full redraw although its array has room, so do we.
        known = theirs.get(" ".join([hook, "1>9" if size.startswith("1>") else "4>15", at, look, top]))
        if known is None or not known[0] == known[1] == known[2]:
            continue
        judged += 1
        if not first == again == full or not full.startswith(f"{top},"):
            failed.append((name, [full] * 3, [first, again, full]))
    for name, want, got in failed[:10]:
        step = next((i for i in range(3) if want[i] != got[i]), 0)
        print(f"FAIL {name}, screen {step + 1}\n  want {want[step][:200]}\n  got  {got[step][:200]}")
    print(f"{len(theirs)} cases beside nvim and {judged} higher ones, {len(failed)} wrong")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
