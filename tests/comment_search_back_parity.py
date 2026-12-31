#!/usr/bin/env python3
"""The search back for the start of a comment or raw string finds what nvim finds.

'cindent' looks back for one before it indents a line, `[*` `[/` `]*` and `%` on the end of a
comment do the same. rvim passes over lines that hold no `*` (or no quote for raw strings) in one
step. Random C and C++ text is indented line by line and searched from many columns; text and
cursor must be those of nvim 0.12.6.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out, state = {}, 7
local function rnd(n) state = (state * 1103515245 + 12345) % 2147483648; return math.floor(state / 65536) % n + 1 end
local parts = { '/*', '*/', '/', '*', '//', '"', '\\"', "'", 'R"(', ')"', 'R"ab(', ')ab"', '{', '}', '(', ')', ';', 'x = 1;', 'if (a)', 'else',
  'for (;;)', ' ', '  ', '\t', '한글', 'e\u{301}', 'case 1:', 'int f()', '#if 0', '#endif', ',', '* text', 'R', '/**/', '"/*"', '"*/"', ';' }
for _, options in ipairs({ 'setl cindent', 'setl cindent cino=c4,C1,/5,U1,(0', 'setl cindent lisp', 'setl cindent cpo-=M | set cpo+=%' }) do
  for round = 1, 120 do
    vim.cmd('enew! | set cpo&vim | ' .. options)
    local lines = {}
    for l = 1, 4 + rnd(24) do
      local text = {}
      for p = 1, rnd(6) - 1 do text[p] = parts[rnd(#parts)] end
      lines[l] = table.concat(text)
    end
    vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
    local places = {}
    for _ = 1, 30 do
      local line = rnd(#lines)
      for _, key in ipairs({ '[*', '[/', ']*', '%', '[{', '[(', ']}' }) do
        vim.api.nvim_win_set_cursor(0, { line, 0 })
        vim.cmd('normal! ' .. rnd(12) .. 'l')
        vim.cmd('silent! normal! ' .. key)
        places[#places + 1] = vim.api.nvim_win_get_cursor(0)
      end
    end
    local indents = {}
    for l = 1, #lines do indents[l] = vim.fn.cindent(l) end
    vim.cmd('silent! normal! gg=G')
    out[#out + 1] = vim.json.encode({ options, round, places, indents, vim.api.nvim_buf_get_lines(0, 0, -1, false) })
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
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=240,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want) == 480, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:4]:
        print(f"FAIL\n  rvim {ours}\n  nvim {theirs}")
    print(f"search back for comments: {len(want)} texts, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
