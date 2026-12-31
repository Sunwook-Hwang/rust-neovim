"""Variables found by name, in every scope and with every name, match nvim 0.12.6.

Reads, `exists()`, `:let` (also with operators), `:const`, `:unlet`, `:lockvar` and `islocked()` for
names with and without a scope, at script level, in a function, in a lambda in a function and in
anonymous and Lua contexts; names of autoload scripts; watchers that remove the variable or stop
watching; removal of a variable of the function around a lambda.

Usage: variable_lookup_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Try(tag, cmd) abort
  let v:errmsg = ''
  try
    let l:shown = execute(a:cmd)
    call add(g:out, strtrans(a:tag .. ' = ' .. l:shown .. ' / ' .. v:errmsg))
  catch
    call add(g:out, strtrans(a:tag .. ' ! ' .. v:exception .. ' / ' .. v:errmsg))
  endtry
endfunc
func Note(tag, value) abort
  call add(g:out, strtrans(a:tag .. ' ' .. string(a:value)))
endfunc
call mkdir('rtp/autoload/deep', 'p')
call writefile(['let g:log = get(g:, "log", 0) + 1', 'let auto#here = 7', 'let g:auto#listed = [1]'], 'rtp/autoload/auto.vim')
call writefile(['let deep#er#x = "deep"', 'throw "oops"'], 'rtp/autoload/deep/er.vim')
set rtp^=rtp
let s:names = ['x', 'g:x', 's:x', 'b:x', 'w:x', 't:x', 'l:x', 'a:x', 'v:x', 'z:x', ':x', '#x', 'x:y', 'g:x:y', 'b:x#y',
      \ 'g:', 's:', 'b:', 'w:', 't:', 'l:', 'a:', 'v:', 'version', 'v:version', 'g:version', 'v:errmsg', 'v:count',
      \ 'v:null', 'v:lua', 'auto#here', 'g:auto#listed', 'auto#none', 'deep#er#x', 'nofile#x', 'no_such', 'g:no_such',
      \ 'self', 'count', 'errmsg', 'a:0', 'a:000', 'a:1', 'a:firstline', 'ab_ä']
let s:ops = ['echo %s', 'echo exists("%s")', 'echo islocked("%s")', 'let %s = 3', 'let %s += 1', 'let %s .= "t"', 'let %s ..= []',
      \ 'let %s = function("len")', 'let %s = {"a": 1}', 'let %s.b = 2', 'let %s["c"] = 3', 'echo %s.b', 'lockvar %s', 'echo islocked("%s")',
      \ 'let %s = 4', 'let %s.b = 5', 'unlockvar %s', 'lockvar 1 %s', 'let %s += {}', 'unlet %s.b', 'unlet %s', 'unlockvar! %s', 'unlet %s',
      \ 'unlet! %s', 'const %s = [1]', 'let %s = 1', 'let %s += [2]', 'const %s = 2', 'unlet! %s', 'let %s', 'echo %s']
func All(place, names, ops) abort
  for name in a:names
    for op in a:ops
      if index(['g:', 'a:', 'l:', 's:', 'v:', 'v:errmsg'], name) >= 0 && op !~# '^echo'
        continue
      endif
      call add(g:todo, [a:place .. ' ' .. printf(op, name), printf(op, name)])
    endfor
  endfor
endfunc
let g:todo = []
call All('function', s:names, s:ops)
func Inside(x, ...) abort
  let l:local = 1
  for [tag, cmd] in g:todo
    let v:errmsg = ''
    try
      let g:shown = execute(cmd)
      call add(g:out, strtrans(tag .. ' = ' .. g:shown .. ' / ' .. v:errmsg))
    catch
      call add(g:out, strtrans(tag .. ' ! ' .. v:exception .. ' / ' .. v:errmsg))
    endtry
  endfor
endfunc
call Inside('arg', 'one')
for [s:tag, s:cmd] in g:todo
  let v:errmsg = ''
  try
    let g:shown = execute(s:cmd)
    call add(g:out, strtrans('script ' .. s:tag .. ' = ' .. g:shown .. ' / ' .. v:errmsg))
  catch
    call add(g:out, strtrans('script ' .. s:tag .. ' ! ' .. v:exception .. ' / ' .. v:errmsg))
  endtry
endfor
call Note('sourced', get(g:, 'log', 0))
" a lambda and a closure read, change and remove what the function around them has
func Outer(arg) abort
  let var = 1
  let l:other = {'k': 1}
  let l:F = {n -> n > 0 ? var + n + a:arg : l:other.k}
  call Note('lambda', [l:F(1), l:F(0), map([1, 2], {i, v -> v + var + a:arg}), map([1, 2], 'v:val + var')])
  let l:N = {-> exists('var') + exists('l:var') + exists('a:arg') * 10 + exists('missing')}
  call Note('exists', l:N())
  func! Inner(cmd) closure abort
    for cmd in a:cmd
      call Try('closure ' .. cmd, cmd)
      try
        execute cmd
        call add(g:out, 'direct ' .. cmd .. ' ok')
      catch
        call add(g:out, 'direct ' .. cmd .. ' ' .. v:exception)
      endtry
    endfor
  endfunc
  call Inner(['echo var', 'let var = 5', 'let var += 2', 'lockvar var', 'let var = 6', 'echo islocked("var")', 'unlockvar var',
        \ 'let other.k = 9', 'unlet l:other.k', 'unlet var', 'unlet var', 'echo var', 'unlet! var', 'unlet a:arg', 'let a:arg = 1'])
  call Note('left', [exists('var'), exists('l:other'), l:other])
endfunc
call Outer(100)
" watchers
func Watch(dict, key, change) abort
  call Note('watcher ' .. a:key, a:change)
  if g:act ==# 'unlet'
    unlet! g:w_const
  elseif g:act ==# 'stop'
    call dictwatcherdel(g:, 'w_*', 'Watch')
  endif
endfunc
let g:act = ''
call dictwatcheradd(g:, 'w_*', 'Watch')
let g:w_a = 1
let g:w_a += 1
let g:w_a = [1]
let g:w_a += [2]
let w_a = 'bare'
const g:w_const = {'a': [1]}
call Try('const kept', 'let g:w_const.a = 1')
unlet g:w_const
let g:act = 'unlet'
" not with :const: nvim locks the value after the watcher freed it, and ends with a signal
let g:w_const = [1, 2]
call Note('removed by its watcher', exists('g:w_const'))
let g:w_const = 5
let g:act = 'stop'
unlet g:w_a
unlet! g:w_a g:w_const
call Note('stopped', exists('g:w_a'))
let g:act = ''
lockvar 1 g:
call Try('locked scope unlet', 'unlet g:act')
call Try('locked scope new', 'let g:brand_new = 1')
unlockvar 1 g:
let s:d = {'f': 1}
call dictwatcheradd(s:d, '*', 'Watch')
let s:d.f = 2
let s:d.g = 3
let s:d.f += 4
unlet s:d.f
lockvar s:d
call Try('locked dict', 'unlet s:d.g')
call nvim_exec2("let s:anon = 4\nlet g:seen = s:anon + 1\nunlet s:anon\nlet g:gone = exists('s:anon')", {})
call Note('anonymous', [g:seen, g:gone])
lua vim.cmd('let s:from_lua = 3'); vim.g.lua_seen = vim.fn.exists('s:from_lua')
call Note('lua', g:lua_seen)
lua vim.g.lua_auto = { pcall(function() return vim.g['auto#here'] end) }
call Note('lua autoload', [g:lua_auto, exists('g:auto#here')])
call Try('function name', 'let g:Try = function("len")')
call Try('function name new', 'let Try = 1')
call Try('func over variable', "let Taken = function('len')\nfunc Taken()\nendfunc")
call writefile(g:out, g:result)
qa!
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    script, result = directory / "probe.vim", directory / tag
    script.write_text(PROBE)
    subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script],
        cwd=directory, env=editor_env(binary, directory), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
    )
    lines = result.read_text(errors="surrogateescape").split("\n")
    return [line for line in lines if " echo g: = " not in line and "g:result" not in line]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name).resolve()
        want, got = rows(Path(ORACLE), directory, "nvim"), rows(binary, directory, "rvim")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:8]:
        print(f"nvim {a!r}\nrvim {b!r}")
    if bad or len(want) != len(got) or len(want) < 2540:
        print(f"FAIL: {len(bad)} rows differ; {len(want)} and {len(got)} rows")
        return 1
    print(f"PASS: {len(want)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
