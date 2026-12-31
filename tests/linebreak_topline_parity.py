#!/usr/bin/env python3
"""Editing and formatting long lines with 'linebreak' leaves the topline and cursor of nvim.

Formatting and the operators switch 'linebreak' off while they count columns. rvim scrolled for the
text 'textwidth' had just broken before it was on again, with line heights that are not the ones on
the screen: with 'number' and cpoptions+=n the cursor ended up below the window. Every command below
runs on wrapped lines from several window positions; view, cursor and visible lines must match.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local options = { '', 'number numberwidth=8', 'linebreak', 'number numberwidth=8 linebreak', 'number numberwidth=8 linebreak cpoptions+=n',
  'linebreak showbreak=>>> breakindent', 'relativenumber numberwidth=6 linebreak cpoptions+=n scrolloff=3', 'linebreak smoothscroll' }
local insert = { 'Aq', 'A word\27', 'I word and more words', 'oa new line that is longer than the width', '$hi x', 'A\r', 'ea \r b' }
local commands = { 'gqq', 'gqj', 'gwk', 'gqG', 'gwap', 'gJ', '3J', 'vjgq', 'vjgw', 'Vk~', 'Vj>', 'Vj=', 'Vjd', 'vjy', 'Vkgu', 'yyp', 'yyP', 'dd', 'cck',
  '\22jjIab', '\22jj$Aab', '\22jjcab', '\22jjd', '\22jj$d', '\22jjy', '\22jjrx', '\22jj>', 'vj$c', 'd$', 'gUU', 'vjp', '>k', '<<', 'p', 'g??' }
local out = {}
local function buffer()
  local l = {}
  for i = 1, 23 do l[i] = 'x' .. i end
  l[22] = '\t' .. ('indented words '):rep(14)
  l[23] = ('long line of words '):rep(12) .. 'end'
  l[24] = '한글' .. ('가나다라 '):rep(30)
  l[25] = ('mixed 단어 and more '):rep(9)
  for i = 26, 80 do l[i] = 'y' .. i end
  return l
end
for _, option in ipairs(options) do
  for _, tw in ipairs({ 20, 45 }) do
    for _, place in ipairs({ 'zz', 'zt', 'zb' }) do
      for _, list in ipairs({ insert, commands }) do
        for _, keys in ipairs(list) do
          vim.cmd('silent! only | enew! | set cpoptions& scrolloff=0 nosmoothscroll')
          vim.cmd('setlocal nonumber norelativenumber nolinebreak showbreak= nobreakindent')
          vim.cmd('set ' .. option .. ' | setlocal textwidth=' .. tw)
          vim.api.nvim_buf_set_lines(0, 0, -1, false, buffer())
          vim.fn.setreg('"', 'some text for a put', 'c')
          vim.fn.cursor(24, 1)
          vim.cmd('normal! ' .. place)
          vim.cmd('silent! normal! ' .. keys .. '\27')
          local v = vim.fn.winsaveview()
          out[#out + 1] = vim.json.encode({ option, tw, place, keys, v.topline, v.skipcol, v.lnum, v.col, v.curswant, vim.fn.line('w0'),
            vim.fn.line('w$'), vim.fn.winline(), vim.fn.wincol(), vim.fn.winsaveview().topline, vim.wo.linebreak })
        end
      end
    end
  end
end
vim.fn.writefile(out, 'out')
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "--cmd", "set lines=24 columns=80", "-S", "s.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want) > 1000, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:12]:
        print(f"FAIL\n  rvim {ours}\n  nvim {theirs}")
    print(f"topline with 'linebreak': {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
