#!/usr/bin/env python3
"""getscriptinfo() with a script id gives the s: variables of that script, against nvim (#756).

Usage: python3 tests/getscriptinfo_variables_parity.py [EDITOR]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

SCRIPT = r"""
let s:number = 5
let s:text = 'text'
let s:list = [1, ['two'], {'three': 3}]
let s:dict = {'a': 1, 'b': {'c': 2.5}}
let s:blob = 0z0102
let s:none = v:null
let s:Func = function('strlen')
func! s:Local()
  let s:from_function = 'set'
  return s:number
endfunc
func! Info(name)
  let found = filter(getscriptinfo(), {_, v -> v.name =~ a:name .. '$'})
  return empty(found) ? 'no script' : getscriptinfo({'sid': found[0].sid})[0]
endfunc
func! Shown(name)
  let info = Info(a:name)
  if type(info) != v:t_dict | return info | endif
  return [fnamemodify(info.name, ':t'), info.version, info.autoload, string(info.variables),
    \ map(copy(info.functions), {_, v -> substitute(v, '\d\+', 'N', '')})]
endfunc
let g:answers = [Shown('t.vim')]
call s:Local()
unlet s:text
call add(g:answers, Shown('t.vim'))
" The variables are a copy.
let g:info = Info('t.vim')
let g:info.variables.number = 6
call add(g:answers, sort(keys(g:info.variables)))
call extend(get(g:info.variables, 'list', []), ['changed'])
call add(g:answers, [s:number, string(s:list)])
source other.vim
source empty.vim
source of_lua.lua
for g:name in ['other.vim', 'empty.vim', 'of_lua.lua', 'none.vim']
  call add(g:answers, [g:name, Shown(g:name)])
endfor
source other.vim
call add(g:answers, Shown('other.vim'))
call add(g:answers, len(filter(getscriptinfo(), {_, v -> has_key(v, 'variables')})))
" Many scripts: the table grows.
for g:i in range(60)
  call writefile(['let s:i = ' .. g:i, 'let s:half' .. g:i .. ' = ' .. g:i / 2], 'many' .. g:i .. '.vim')
  exe 'source many' .. g:i .. '.vim'
endfor
for g:i in range(60)
  call add(g:answers, Shown('many' .. g:i .. '.vim'))
endfor
call add(g:answers, Shown('t.vim'))
call writefile([json_encode(g:answers)], $ANSWERS)
qall!
"""


def ask(binary: Path) -> list | str:
    with tempfile.TemporaryDirectory(prefix="scriptinfo-") as tmp:
        home = Path(tmp)
        (home / "t.vim").write_text(SCRIPT)
        (home / "other.vim").write_text("let s:count = get(s:, 'count', 0) + 1\nfunc! s:Other()\nendfunc\n")
        (home / "empty.vim").write_text("")
        (home / "of_lua.lua").write_text("vim.g.lua_ran = 1\n")
        env = editor_env(binary, home, ANSWERS=str(home / "answers"))
        try:
            run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.vim")],
                                 env=env, cwd=home, capture_output=True, timeout=30, stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired as late:
            return f"did not end: {(late.stderr or b'')[-300:].decode(errors='replace')}"
        if not (home / "answers").exists() or run.stderr:
            return f"ended with exit code {run.returncode}: {run.stderr[-300:].decode(errors='replace')}"
        return json.loads((home / "answers").read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    got, want = ask(binary), ask(ORACLE)
    if isinstance(got, str) or isinstance(want, str):
        print(f"FAIL rvim {str(got)[:400]}\n  nvim {str(want)[:400]}")
        return 1
    wrong = [pair for pair in zip(want, got, strict=True) if pair[0] != pair[1]]
    for expected, answer in wrong[:20]:
        print(f"FAIL nvim {expected}\n  rvim {answer}")
    print(f"getscriptinfo_variables_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
