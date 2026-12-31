"""Messages echo the user's own text whole and byte for byte, as nvim 0.12.6 does (#171).

`:bdelete my file` said "No matching buffer for my": E93/E94 were given the pattern only, while
nvim prints the rest of the argument. The same messages, `:ls`, `winnr()` errors and every Lua API
error went through a UTF-8 string, so a Latin-1 buffer or file name was shown as "" or as U+FFFD.

Usage: message_user_text_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

from _editor_env import same_directory
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

TEXTS = [b"my file", b"my  file ", b"my\tfile", b"f\xc3\xb6\xc3\xb6 \xe4\xbd\xa0", b"fo\xff b\xe9r", b"a\\ b c", b"x" * 700 + b" y", b"z" * 1100 + b" y"]
COMMANDS = [
    "buffer X", "sbuffer X", "bdelete X", "bwipeout X", "bunload X", "bdelete zz X", "bdelete aa X", "bwipeout aa1 X",
    "diffget X", "let @# = 'X'", "call setbufvar('X', 'a', 1)", "call winnr('X')", "call tabpagenr('X')",
    "call tabpagewinnr(1, 'X')", "colorscheme X", "tag X", "edit nodir/X | write", "set X", "unlet X", "nosuch X",
    "sign undefine X", "delcommand X", "doautocmd X", "highlight X", "syntax list X", "lcd X", "source X", "echo X",
]
# doc/tags is build output that a source tree lacks, and without any tags file :help fails with E433
# instead of E149. So :help runs once with the test's own tags file and once with none.
HELP_STATES = [b"set runtimepath=help helpfile=help/doc/help.txt\n", b"set runtimepath=none helpfile=none/doc/help.txt\n"]
# Each entry is called with the text as X; every string it returns or raises is compared.
LUA = """
vim.api.nvim_command('buffer ' .. X)
vim.api.nvim_cmd({ cmd = 'bdelete', args = { X, 'zz' } }, {})
vim.api.nvim_get_option_value(X, {})
vim.api.nvim_get_var(X)
vim.api.nvim_eval('1 ' .. X)
vim.api.nvim_create_autocmd(X, {})
vim.api.nvim_create_autocmd('User', { [X] = 1 })
vim.api.nvim_win_call(0, function() error(X, 0) end)
vim.api.nvim_exec2('lua error([[' .. X .. ']], 0)', {})
vim.uv.fs_open(X, 'r', 438)
vim.uv.fs_open('a', X, 438)
vim.uv.fs_rename(X, X .. '2')
vim.uv.fs_scandir(X)
(vim.text.diff or vim.diff)('a', 'b', { [X] = 1 })
(vim.text.diff or vim.diff)('a', 'b', { on_hunk = function() error(X, 0) end })
vim.o[X]
"""

SETUP = b"""
set nomore noswapfile
func! T(command) abort
  silent! %bwipeout!
  silent! edit aa1.t
  silent! edit aa2.t
  let caught = ''
  try
    silent exe a:command
  catch
    let caught = v:exception
  endtry
  let v:errmsg = ''
  try
    silent! exe a:command
  catch
  endtry
  call writefile(['', '== ' . a:command, caught, v:errmsg], 'out', 'a')
endfunc
"""

LUA_PROBE = r"""
local out = io.open('out', 'ab')
for X in io.open('texts', 'rb'):read('a'):gmatch('[^\n]+') do
  for call in io.open('calls', 'rb'):read('a'):gmatch('[^\n]+') do
    local chunk = loadstring('local X = ...; return ' .. call)
    local result = { pcall(chunk, X) }
    out:write('\n== ', call, ' ', X, '\n')
    for i = 2, 4 do
      if type(result[i]) == 'string' then
        out:write(result[i]:gsub('\nstack traceback.*', ''), '\n')
      end
    end
  end
  vim.cmd('silent! %bwipeout!')
  vim.api.nvim_buf_set_name(0, X)
  out:write('\n== ls ', X, '\n', vim.api.nvim_exec2('ls', { output = true }).output, '\n')
end
out:close()
vim.cmd('qa!')
"""


def call(command: str, text: bytes) -> bytes:
    return b"call T('" + command.encode().replace(b"X", text).replace(b"'", b"''") + b"')\n"


def probe(binary: Path, runtime: Path | None = None) -> list[bytes]:
    # The same name for both editors: the patterns "aa" and "zz" can match in it.
    with same_directory() as directory:
        script = SETUP
        for text in TEXTS:
            for command in COMMANDS:
                script += call(command, text)
        script += b"let g:options = [&runtimepath, &helpfile]\n"
        for state in HELP_STATES:
            script += state + b"".join(call("help X", text) for text in TEXTS)
        script += b"let [&runtimepath, &helpfile] = g:options\n"
        (directory / "help/doc").mkdir(parents=True)
        (directory / "help/doc/help.txt").write_text("*other-topic*\n")
        (directory / "help/doc/tags").write_text("other-topic\thelp.txt\t/*other-topic*\n")
        (directory / "commands.vim").write_bytes(script + b"luafile probe.lua\n")
        (directory / "probe.lua").write_text(LUA_PROBE)
        (directory / "calls").write_text(LUA.strip() + "\n")
        (directory / "texts").write_bytes(b"\n".join(TEXTS) + b"\n")
        env = {k: v for k, v in os.environ.items() if k not in ("VIM", "VIMRUNTIME")}
        env |= {f"XDG_{name}_HOME": str(directory / name) for name in ("STATE", "DATA", "CACHE", "CONFIG")}
        if runtime:  # a build tree holds only part of it, without syntax/ that `:syntax list` needs
            env["VIMRUNTIME"] = str(runtime)
        run = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-S", "commands.vim"],
            cwd=directory, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
        )
        out = (directory / "out").read_bytes() if (directory / "out").exists() else b""
        if run.returncode or b"\n== ls " + TEXTS[-1] not in out:
            raise SystemExit(f"{binary}: exit {run.returncode} after {out[-200:]!r}: {run.stderr[-800:]!r}")
        return out.replace(str(directory).encode(), b"TMP").split(b"\n== ")[1:]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    actual = probe(binary, ROOT / "runtime")
    failures = []
    for needle in (b"E94: No matching buffer for my file", b"E93: More than one match for aa my file", b'"fo<ff> b<e9>r"',
                   b"Vim(help):E149: No help for my file", b"Vim(help):E433: No tags file", b"E28: No such highlight group name: file"):
        if not any(needle in result for result in actual):
            failures.append(f"no message contains {needle!r}")
    if ORACLE.is_file():
        failures += [
            f"{got[:60]!r} differs from byte {at} on\n  got  {got[max(at - 40, 0):at + 200]!r}\n  nvim {want[max(at - 40, 0):at + 200]!r}"
            for got, want in zip(actual, probe(ORACLE), strict=True)
            for at in [next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))]
            if got != want
        ]
    for failure in failures[:20]:
        print(f"FAIL {failure}")
    if not failures:
        print(f"message_user_text_parity: {len(actual)} messages match nvim 0.12.6")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
