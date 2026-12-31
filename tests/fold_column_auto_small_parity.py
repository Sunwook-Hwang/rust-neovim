#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for folds whose lines wrap because of the fold column (#759).

A closed fold of 'foldminlines' screen lines or fewer is shown open. How many it has depends on the
width of the text, and with 'foldcolumn' "auto" that depends on the folds of the window: whoever
measures a line while it looks at the folds has to find them.

usage: fold_column_auto_small_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local api, fn = vim.api, vim.fn
vim.o.lines, vim.o.columns = 24, 40
local out = {}
local layouts = {
  one = function() vim.cmd('1fold') end,
  nested = function() vim.cmd('3,4fold | 2,5fold | 1,6fold') end,
  many = function() vim.cmd('1fold | 3fold | 4fold | 6,7fold') end,
}
local commands = {
  'normal! zM', 'normal! zR', 'normal! 1Gzc', 'normal! 3Gzc', 'normal! 3GzC', 'normal! 3Gzo', 'normal! zj', 'normal! zk',
  'normal! ]z', 'normal! [z', 'normal! 3GzcjzcG', 'normal! 3Gdd', 'normal! u', 'normal! 3Gzd', 'normal! 1GzD', '%foldclose',
  'set foldlevel=1', 'set foldlevel=0 | normal! zX', '1,$foldopen!', 'normal! zE', 'normal! 2GVjzf', 'foldclose',
}
for _, column in ipairs({ 'auto', 'auto:1', 'auto:3', '0', '1', '3' }) do
  for _, width in ipairs({ 36, 37, 38, 39, 40, 41 }) do
    for _, minlines in ipairs({ 0, 1, 2 }) do
      for name, make in vim.spairs(layouts) do
        vim.cmd('enew! | setlocal wrap foldmethod=manual foldlevel=0 foldtext=getline(v:foldstart)')
        vim.cmd('setlocal foldcolumn=' .. column .. ' foldminlines=' .. minlines)
        local lines = {}
        for i = 1, 8 do lines[i] = string.char(96 + i):rep(i % 3 == 0 and 5 or width) end
        api.nvim_buf_set_lines(0, 0, -1, false, lines)
        make()
        local states = {}
        for i = 0, #commands do
          local ok, err = true, nil
          if i > 0 then ok, err = pcall(vim.cmd, 'silent ' .. commands[i]) end
          local state = { ok or err, fn.line('.') }
          for line = 1, fn.line('$') do state[#state + 1] = fn.foldclosed(line) .. ',' .. fn.foldlevel(line) end
          vim.cmd('redraw')
          state[#state + 1] = fn.screenstring(1, 1) .. fn.screenstring(2, 1) .. fn.screenstring(3, 1) .. fn.winline()
          states[#states + 1] = table.concat(vim.tbl_map(tostring, state), ' ')
        end
        out[('foldcolumn=%s, width %d, foldminlines=%d, %s'):format(column, width, minlines, name)] = states
      end
    end
  end
end
fn.writefile({ vim.json.encode({ out = out, commands = commands }) }, 'out.json')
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
    result, got = run(oracle_path()), run(Path(sys.argv[1]).resolve())["out"]
    want, commands = result["out"], ["the folds", *result["commands"]]
    failed = [name for name in want if want[name] != got[name]]
    for name in failed[:3]:
        step = next(i for i, (a, b) in enumerate(zip(want[name], got[name], strict=True)) if a != b)
        print(f"--- {name}, after {commands[step]}\nnvim {want[name][step]}\nrvim {got[name][step]}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ")
    print(f"PASS: folds that wrap because of the fold column close as in nvim ({len(want)} layouts)")


if __name__ == "__main__":
    main()
