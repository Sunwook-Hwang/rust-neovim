#!/usr/bin/env python3
"""A function name that leads to a value which is no Funcref gives the errors of nvim.

`:call g:d..x()`: a name ends at "..", but its first dot already asks for the value of `g:d`, so nvim
says "E718: Funcref required". rvim took `g:d` for the name of a function there and complained about
the text after it: E107, E124, E128 or E884.
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

NAMES = "g: s: b: w: t: v: l: d l e b F P s:F str num none <SID>d <SID>F s:d d.d d.l d.f d['d'] l[0] l[1] {'d'} v:lua v:count Name d.new".split()
TAILS = ["", ".", "..", "..x", "..x.y", ".=x", ". .x", ".x", "[0]", "[0:1]", "[0]..x", "['f']", "['f']..x"]
COMMANDS = [
    "call {}()", "call {}", "function! {}()\nendfunction", "function {}", "delfunction {}", "delfunction! {}",
    "let g:r = exists('*' .. {!r})", "let g:r = string(function({!r}))", "call call({!r}, [])", "function! T()\ndefer {}()\nendfunction\ncall T()",
]  # fmt: skip
SCRIPT = r"""
function s:F(...)
  return 'F'
endfunction
function! Reset()
  let g:F = function('s:F')
  let g:P = function('s:F', [1])
  let g:d = {'d': {}, 'l': [], 'f': g:F}
  let g:l = [{}, g:F]
  let g:e = {}
  let g:b = 0z0011
  let g:str = 'g:F'
  let g:num = 1
  let g:r = ''
  let s:d = {'x': g:F}
  let s:F = g:F
endfunction
let g:out = []
for s:command in json_decode(readfile('cases.json')[0])
  call Reset()
  let v:errmsg = ''
  silent! execute s:command
  let s:found = [v:errmsg, g:r]
  call Reset()
  try
    silent execute s:command
  catch
    call add(s:found, v:exception)
  endtry
  call add(g:out, json_encode(s:found + [sort(keys(g:d)), len(s:d)]))
endfor
call writefile(g:out, 'out')
qa!
"""


def run(binary: str, commands: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.vim").write_text(SCRIPT)
        (home / "cases.json").write_text(json.dumps(commands) + "\n")
        subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "--headless", "-S", "t.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
        )  # fmt: skip
        return (home / "out").read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    commands = [command.format(name + tail) for command in COMMANDS for name in NAMES for tail in TAILS]
    ours, theirs = run(rvim, commands), run(str(oracle_path()), commands)
    assert len(theirs) == len(commands), f"nvim ran {len(theirs)} of {len(commands)} commands"
    assert sum("E718" in line for line in theirs) > 100
    failures = [(c, o, t) for c, o, t in zip(commands, ours, theirs) if o != t]
    if len(ours) != len(theirs):
        failures.append(("all commands", f"{len(ours)} results", f"{len(theirs)} results"))
    for command, got, want in failures[:20]:
        print(f"FAIL {command!r}\n  rvim {got}\n  nvim {want}")
    print(f"function names that lead to a value: {len(commands)} commands, {len(failures)} differ")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
