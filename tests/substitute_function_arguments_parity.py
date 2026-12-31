#!/usr/bin/env python3
"""The arguments that a function gets as the {sub} of substitute(), against nvim (#754).

The list of submatches is an argument only for a user function that has a place for it: a named argument,
one with a default, or "...", behind what a partial has bound. A builtin function gets an empty list.

Usage: python3 tests/substitute_function_arguments_parity.py [EDITOR]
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
func! Rest(...)
  return '<' .. string(a:000) .. '>'
endfunc
func! None()
  return 'none'
endfunc
func! One(m)
  return '[' .. join(a:m, ',') .. ']'
endfunc
func! OneRest(m, ...)
  return '[' .. join(a:m, ',') .. '|' .. a:0 .. ']'
endfunc
func! Default(m = 'left out')
  return string(a:m)
endfunc
func! Two(a, m)
  return a:a .. string(a:m)
endfunc
func! TwoDefault(a, m = 'left out')
  return a:a .. string(a:m)
endfunc
func! Three(a, b, c)
  return 'three'
endfunc
func! TwoRest(a, b, ...)
  return a:a .. string(a:b) .. string(a:000)
endfunc
func! WithSelf(...) dict
  return self.name .. string(a:000)
endfunc
func! NoneSelf() dict
  return self.name
endfunc
func! Inner(m)
  return substitute(a:m[0], '.', {... -> a:0 .. a:1[0]}, 'g') .. a:m[0]
endfunc
func! Keep(...)
  let g:kept = get(g:, 'kept', []) + deepcopy(a:000)
  return 'k'
endfunc
func! Changes(...)
  let a:1[0] = 'x'
  return 'c'
endfunc
func! Fails(...)
  throw 'no ' .. a:1[0]
endfunc
let g:d = {'name': 'me', 'f': function('WithSelf'), 'g': function('NoneSelf')}
lua function _G.of_lua(...) return select('#', ...) .. vim.inspect((...)):gsub('%s', '') end
let s:places = ['x']
let g:subs = {
  \ 'rest': function('Rest'), 'rest bound': function('Rest', ['x']), 'rest bound 2': function('Rest', ['x', 'y']),
  \ 'none': function('None'), 'one': function('One'), 'one bound': function('One', ['x']),
  \ 'one rest': function('OneRest'), 'one rest bound': function('OneRest', [['x']]),
  \ 'default': function('Default'), 'default bound': function('Default', ['x']),
  \ 'two': function('Two'), 'two bound': function('Two', ['x']), 'two bound 2': function('Two', ['x', 'y']),
  \ 'two default': function('TwoDefault'), 'two default bound': function('TwoDefault', ['x']),
  \ 'three': function('Three'), 'three bound': function('Three', ['x', 'y']),
  \ 'two rest': function('TwoRest'), 'two rest bound': function('TwoRest', ['x']),
  \ 'two rest bound 2': function('TwoRest', ['x', 'y']),
  \ 'dict': g:d.f, 'dict bound': function(g:d.f, ['x'], g:d), 'dict partial': function('WithSelf', g:d),
  \ 'dict none': function('NoneSelf', g:d), 'dict none bound': function('NoneSelf', ['x'], g:d),
  \ 'lambda rest': {... -> a:0}, 'lambda rest list': {... -> a:1[0] .. '!'}, 'lambda none': {-> 'l'},
  \ 'lambda one': {m -> m[0] .. m[1]}, 'lambda one rest': {m, ... -> m[0] .. a:0}, 'lambda closure': {m -> s:places[0] .. m[0]},
  \ 'inner': function('Inner'), 'keep': function('Keep'), 'changes': function('Changes'), 'fails': function('Fails'),
  \ 'lua ref': luaeval('function(...) return _G.of_lua(...) end'),
  \ 'string()': function('string'), 'len()': function('len'), 'len() bound': function('len', ['abc']),
  \ 'printf()': function('printf', ['%s']), 'toupper()': function('toupper'), 'no name': function('One', []),
  \ }
let g:answers = []
for [g:text, g:pattern, g:flags] in [['123', '2', ''], ['a1b2', '\(\a\)\(\d\)', 'g'], ['abc', 'x*', 'g'], ["a\nb", "\n", ''], ['äöü', '.', 'g'], ['', '^', '']]
  for g:name in sort(keys(g:subs))
    let g:kept = []
    try
      let g:got = substitute(g:text, g:pattern, g:subs[g:name], g:flags)
    catch
      let g:got = v:exception
    endtry
    call add(g:answers, [g:name, g:text, g:got, string(g:kept)])
  endfor
endfor
call writefile([json_encode(g:answers)], $ANSWERS)
qall!
"""


def ask(binary: Path) -> list | str:
    with tempfile.TemporaryDirectory(prefix="substitute-") as tmp:
        home = Path(tmp)
        (home / "t.vim").write_text(SCRIPT)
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
        print(f"FAIL {expected[0]} on {expected[1]!r}\n  nvim {expected[2:]}\n  rvim {answer[2:]}")
    print(f"substitute_function_arguments_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
