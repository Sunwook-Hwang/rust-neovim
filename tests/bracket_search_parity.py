#!/usr/bin/env python3
"""A search for a matching bracket ends where nvim's ends, whatever it passes over on the way.

usage: bracket_search_parity.py [BIN] [SEEDS]

Random buffers of brackets, quotes, character literals, backslashes, lisp comments, long lines and
lines without any of them; `%`, `[(`, `[{`, `])`, `]}` and `lispindent()` from every column, `i(`,
`=` with 'lisp', and all of that with 'lisp', 'matchpairs' and the `%` and `M` flags of 'cpoptions'.
"""
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

LUA = r"""
local api, fn = vim.api, vim.fn
local seed = tonumber(os.getenv('SEED'))
local function pick(n) seed = (seed * 48271) % 2147483647 return seed % n + 1 end
local pieces = {
  '(', '(', ')', ')', '[', ']', '{', '}', '"', '"', "'", "'('", "'\\('", "')'", '\\', '\\(', '\\)', '\\"', '#\\(', '#\\)', '#\\;', ';', '; (',
  '//', '/* (', ') */', '\194\171', '\194\187', '<', '>', 'word ', ' ', ' ', '  ', '\t', 'x', '\237\149\156', '(\204\129', ')\204\129', '\204\129', '\255',
  '\240\159\145\169\226\128\141\240\159\145\169', 'defun ', 'let ', 'if ', ('long '):rep(12),
}
local out = {}
local function say(...) out[#out + 1] = table.concat({ ... }, ' ') end
vim.cmd('set noswapfile shiftwidth=2')
for round = 1, 12 do
  local lines = {}
  for i = 1, 14 do
    local line = {}
    local kind = pick(8)
    -- One line in eight is empty, and one has nothing that a search looks at.
    for j = 1, kind == 1 and 0 or pick(9) do line[j] = kind == 2 and pieces[30 + pick(6)] or pieces[pick(#pieces)] end
    if pick(6) == 1 then line[#line + 1] = '\\' end
    lines[i] = table.concat(line)
  end
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  for _, options in ipairs({ 'nolisp', 'lisp autoindent', 'nolisp cpo+=%', 'nolisp cpo+=M', 'lisp cpo+=% cpo+=M', 'nolisp matchpairs+=<:>,\194\171:\194\187', 'lisp matchpairs+=<:>' }) do
    vim.cmd('set cpoptions&vim matchpairs& | set ' .. options)
    say('options', options)
    for line = 1, #lines do
      say('indent', line, fn.lispindent(line))
      for column = 1, math.max(1, math.min(#lines[line], 40)) do
        local ends = {}
        for i, keys in ipairs({ '%', '[(', '[{', '])', ']}', 'vi(\27', 'v2a[\27' }) do
          fn.cursor(line, column)
          vim.cmd('silent! normal! ' .. keys)
          local at = fn.getpos('.')
          ends[i] = at[2] .. ',' .. at[3]
        end
        say(line, column, unpack(ends))
      end
    end
    if options:find('^lisp') then
      vim.cmd('silent! normal! gg=G')
      say('indented', vim.inspect(api.nvim_buf_get_lines(0, 0, -1, false)))
      api.nvim_buf_set_lines(0, 0, -1, false, lines)
    end
  end
  say('buffer', vim.inspect(lines))
end
fn.writefile(vim.split(table.concat(out, '\n'), '\n'), os.getenv('OUT'))
vim.cmd('qa!')
"""


def run(binary, seed):
    with tempfile.TemporaryDirectory(prefix="bracket-") as home:
        script, out = Path(home) / "t.lua", Path(home) / "out"
        script.write_text(LUA)
        env = editor_env(binary, home, SEED=str(seed), OUT=str(out))
        argv = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script), "-c", "cquit"]
        done = subprocess.run(argv, env=env, capture_output=True, text=True, errors="replace", timeout=240, stdin=subprocess.DEVNULL)
        assert out.exists(), f"seed {seed}: {binary} wrote nothing\n{done.stdout}\n{done.stderr}"
        return out.read_text(errors="surrogateescape").splitlines()


def differs(binary, seed):
    want, got = run(ORACLE, seed), run(binary, seed)
    if want == got:
        return None
    at = next((i for i, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
    options = [line for line in want[:at] if line.startswith("options")][-1:]
    buffer = next((i for i, line in enumerate(want[at:], at) if line.startswith("buffer")), at)
    text = "\n".join(want[buffer : buffer + 16]).encode(errors="backslashreplace").decode()
    return f"seed {seed}, {options}\n  nvim {want[at:at + 1]}\n  rvim {got[at:at + 1]}\n{text}"


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    seeds = range(1, 1 + (int(sys.argv[2]) if len(sys.argv) > 2 else 12))
    with ThreadPoolExecutor(3) as pool:
        failed = [text for text in pool.map(lambda seed: differs(binary, seed), seeds) if text]
    print("\n\n".join(failed[:4]))
    assert not failed, f"{len(failed)} of {len(seeds)} runs differ from nvim"
    print(f"bracket_search_parity: {len(seeds)} runs equal nvim")


if __name__ == "__main__":
    main()
