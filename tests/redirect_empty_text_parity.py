#!/usr/bin/env python3
"""An empty message leaves the redirected text as it is, as in nvim 0.12.6.

:redir, execute() and 'verbosefile' get spaces up to the column of a message before its text. The
column is behind the command when that was typed. rvim wrote the spaces for an empty text as well:
`:echon ''` gave blanks at the end of the captured text.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local commands = {
  "echon ''", "echo ''", "echomsg ''", "echon", "echo", "echon '' ''", "echon '' 'b' ''", "echo '' '' 'b'",
  "echon 'b'", "echon 'b' | echon '' | echon 'c'", "echon \"\\n\"", "echon \"\\t\" | echon ''", "echon v:errmsg",
  "echohl Error | echon '' | echohl None | echon 'c'", "echo [] | echon ''", "let e = '' | let e", "let g:e = ''|let g:e g:e",
  "execute 'echon' \"''\"", "lua vim.api.nvim_echo({{''}}, false, {})", "lua vim.api.nvim_echo({{''}, {'b'}, {''}}, true, {})",
  "lua print('')", "lua io.write('')", "lua vim.api.nvim_out_write('')", "lua vim.api.nvim_out_write('b\\n')", "set fileformat?",
  "nmap <F9>", "call feedkeys(\":echon ''\\r\", 'tx')", "echoerr ''", "silent echon ''", "silent! echon '' | echon 'c'",
}
vim.o.more = false
local out = {}
local function add(label, value) out[#out + 1] = label .. '\t' .. vim.inspect(value, { newline = '', indent = '' }) end
local function typed(command) vim.api.nvim_feedkeys(':' .. command .. '\r', 'tx', false) end
local function run(command) pcall(vim.cmd, command) end
for _, command in ipairs(commands) do
  for how, call in ipairs({ typed, run }) do
    how = how == 1 and 'typed' or 'run'
    for _, before in ipairs({ '', 'abc', 'a longer text than the command that is typed after it, so it reaches further' }) do
      local label = how .. ' ' .. command .. ' after ' .. #before
      local function go()
        if before ~= '' then vim.cmd.echo({ vim.fn.string(before) }) end
        call(command)
      end
      _G.go = go
      for _, silent in ipairs({ '', 'silent', 'silent!' }) do
        add(label .. ' execute ' .. silent, { pcall(vim.fn.execute, 'lua go()', silent) })
      end
      for _, target in ipairs({ { 'variable', 'redir => g:text' }, { 'register', 'redir @a' }, { 'file', 'redir! > redirected' } }) do
        local name = target[1]
        vim.cmd(target[2])
        go()
        vim.cmd('redir END')
        local got = name == 'variable' and vim.g.text or name == 'register' and vim.fn.getreg('a') or vim.fn.readfile('redirected', 'b')
        add(label .. ' redir ' .. name, got)
      end
      vim.o.verbosefile = 'verbose'
      go()
      vim.o.verbosefile = ''
      add(label .. ' verbosefile', vim.fn.readfile('verbose', 'b'))
      vim.fn.delete('verbose')
    end
  end
end
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with same_directory() as home:
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=60,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    got, want = run(rvim), run(str(oracle_path()))
    assert len(got) == len(want) > 1000, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        print(f"FAIL rvim {ours!r}\n     nvim {theirs!r}")
    print(f"redirected empty text: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
