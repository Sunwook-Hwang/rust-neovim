#!/usr/bin/env python3
"""Walks of a Vimscript dictionary that is changed meanwhile, and extend(), agree with nvim 0.12.6.

map(), filter(), mapnew() and foreach() run script code for every item, which may read, change or
unlock the dictionary, start a walk of its own or fail. extend() and extendnew() copy items and tell
the watchers, whose functions may change either dictionary. An item that is locked, read-only or whose
name is refused stays, with the same message, also for remove(), :unlet and variables of a scope.
Usage: dict_walk_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
set nomore encoding=utf-8
let g:o = []
let g:d = {}
func Say(what, value)
  call add(g:o, a:what . ': ' . string(a:value))
endfunc
func Try(expr)
  let g:seen = []
  try
    let l:r = string(eval(a:expr))
  catch
    let l:r = substitute(v:exception, '^Vim[^:]*:', '', '')
  endtry
  call add(g:o, join([a:expr, l:r, string(g:d), string(g:e), string(g:seen), islocked('g:d'), exists('v:key')], ' | '))
endfunc
func Make(n)
  let l:d = {}
  for l:i in range(a:n)
    let l:d['key' . l:i] = l:i
  endfor
  return l:d
endfunc
func See(k, v)
  call add(g:seen, [a:k, a:v])
  return a:v
endfunc
func Run(k, v, command, result)
  call add(g:seen, a:k)
  try
    exe a:command
  catch
    call add(g:seen, substitute(v:exception, '^Vim[^:]*:', '', ''))
  endtry
  return a:result
endfunc
let s:commands = ['let g:d[a:k] = "new"', 'let g:d.added = 1', 'call remove(g:d, "key1")', 'unlet g:d.key2',
      \ 'call filter(g:d, 0)', 'call map(g:d, {k, v -> "in " . k})', 'call extend(g:d, {"key1": "x", "z": 1})',
      \ 'call extend(g:d, {"key1": "x"})', 'let g:d = {}', 'lockvar g:d.key3', 'lockvar 2 g:d', 'unlockvar g:d | let g:d.key1 = 5',
      \ 'unlockvar g:d | let g:d.more = 5', 'let g:e[a:k] = a:v', 'call mapnew(g:d, "v:key . v:val")', 'let g:seen += [items(g:d), len(g:d)]',
      \ 'throw "stop"', 'call foreach(g:d, "let g:seen += [v:key]")']
for s:n in [0, 1, 3, 5, 11, 40]
  for s:f in ['map', 'filter', 'mapnew', 'foreach']
    for s:c in s:commands
      for s:r in ['1', '0', 'a:k is# "key2"', '[a:k]']
        unlockvar! g:d
        let g:d = Make(s:n)
        let g:e = {}
        call Try(s:f . '(g:d, {k, v -> Run(k, v, ' . string(s:c) . ', ' . substitute(s:r, 'a:k', 'k', '') . ')})')
      endfor
    endfor
    for s:x in ['v:val', 'v:key', 'v:val % 2', 'nosuch', 'v:val + []', '{}', 'See(v:key, v:val)', 'function("tr")', '', 'v:val > 2 ? nosuch : 0']
      unlockvar! g:d
      let g:d = Make(s:n)
      let g:e = {}
      call Try(s:f . '(g:d, ' . string(s:x) . ')')
      lockvar 1 g:d
      call Try(s:f . '(g:d, ' . string(s:x) . ')')
      unlockvar 2 g:d
      if has_key(g:d, 'key1')
        lockvar g:d.key1
        call Try(s:f . '(g:d, ' . string(s:x) . ')')
      endif
    endfor
    call Try(s:f . '(v:_null_dict, "v:val")')
    call Try(s:f . '(b:, "v:val")')
    call Try(s:f . '(v:completed_item, "v:val")')
  endfor
endfor
let s:values = ['{}', '{"key1": "n"}', '{"key1": [1], "key7": {}}', 'g:d', 'v:_null_dict', '{"": 1, "a b": 2}', 'Make(30)', '{"f": function("tr")}']
for s:f in ['extend', 'extendnew']
  for s:a in ['', ', "force"', ', "keep"', ', "error"', ', "move"', ', ""', ', []', ', 1']
    for s:v in s:values
      for s:n in [0, 2, 13]
        for s:lock in ['', 'lockvar 1 g:d', 'lockvar 2 g:d', 'if s:n | lockvar g:d.key1 | endif']
          unlockvar! g:d
          let g:d = Make(s:n)
          let g:e = {}
          exe s:lock
          call Try(s:f . '(g:d, ' . s:v . s:a . ')')
          unlockvar 3 g:d
        endfor
      endfor
      call Try(s:f . '(v:_null_dict, ' . s:v . s:a . ')')
    endfor
    call Try('len(' . s:f . '(b:, {"a b": 1}' . s:a . '))')
    call Try('len(' . s:f . '(g:, {"lower": function("tr")}' . s:a . '))')
  endfor
endfor
func Watch(d, k, v)
  call add(g:seen, [a:k, a:v])
  exe g:do
endfunc
for s:do in ['', 'let g:e.other = 1', 'let a:d.other = 1'] + eval($FREED)
  for s:a in ['force', 'keep', 'error']
    for s:pair in [[0, 5], [3, 5], [5, 3]]
      let g:do = s:do
      unlockvar! g:d
      let g:d = Make(s:pair[0])
      let g:e = map(Make(s:pair[1]), '[v:val]')
      call dictwatcheradd(g:d, 'key*', 'Watch')
      call Try('extend(g:d, g:e, ' . string(s:a) . ')')
      call dictwatcherdel(g:d, 'key*', 'Watch')
    endfor
  endfor
endfor
unlockvar! g:d
let g:d = {'a': 1}
let g:e = {}
let g:d.self = g:d
call Say('self', [len(extend(g:d, g:d)), len(extendnew(g:d, g:d)), len(map(copy(g:d), '1'))])
func Do(command)
  try
    let l:r = execute(a:command)
  catch
    let l:r = substitute(v:exception, '^Vim[^:]*:', '', '')
  endtry
  call add(g:o, join([a:command, l:r, string(g:d), string(g:e), string(get(g:, 'seen'))], ' | '))
endfunc
func Scope(name, value)
  let l:own = 1
  call Do('call extend(l:, {"own": 1})')
  try
    call extend(l:, {a:name : a:value})
    let l:r = has_key(l:, a:name)
  catch
    let l:r = v:exception
  endtry
  call add(g:o, 'scope: ' . a:name . ' ' . string(l:r))
endfunc
func Taken()
endfunc
let g:do = ''
let g:d = {}
for s:lock in ['', 'lockvar 1 g:d', 'lockvar 2 g:d', 'lockvar g:d.key1', 'call dictwatcheradd(g:d, "*", "Watch")']
  for s:c in ['echo remove(g:d, "key1")', 'echo remove(g:d, "none")', 'echo remove(g:d, "")', 'echo remove(g:d, 1)', 'echo remove(g:d, [])',
        \ 'echo remove(g:d, "key1", 2)', 'unlet g:d.key1', 'unlet g:d["key2"]', 'unlet! g:d.none', 'unlet g:d.none', 'let g:e.v = remove(g:d, "key2")',
        \ 'lua local d = vim.g.d d.key1 = nil vim.g.d = d', 'let g:d.key1 = [2]', 'let g:d.key9 = function("tr")']
    unlockvar! g:d
    let g:seen = []
    let g:d = Make(3)
    let g:e = {}
    exe s:lock
    call Do(s:c)
    if s:lock =~ 'watcher'
      silent! call dictwatcherdel(g:d, '*', 'Watch')
    endif
  endfor
endfor
unlockvar! g:d
let [g:d, g:e, g:seen] = [{}, {}, []]
for s:c in ['call remove(v:, "version")', 'call remove(v:, "count")', 'call remove(v:, "errmsg")', 'unlet v:count', 'unlet v:errmsg', 'unlet b:changedtick',
      \ 'call remove(b:, "changedtick")', 'call filter(b:, 0)', 'call filter(v:, 0)', 'call map(b:, 1)', 'call map(v:, 1)', 'call extend(v:, {"count": 1})',
      \ 'call extend(b:, {"changedtick": 1})', 'call extend(g:, {"a-b": 1})', 'call extend(g:, {"1a": 1})', 'call extend(g:, {"": 1})', 'call extend(g:, {"a#b": 1})',
      \ 'sandbox call extend(v:, {"errmsg": "x"})', 'sandbox call remove(b:, "changedtick")', 'let g:d["a-b"] = 1',
      \ 'let g:lower = function("tr")', 'let g:["lower"] = function("tr")', 'let g:["Taken"] = function("tr")', 'let g:["Free"] = function("tr")',
      \ 'call extend(g:, {"Taken": function("tr")})', 'call extend(g:, {"Other": function("tr")})', 'call extend(g:, {"Free": function("len")})',
      \ 'call extend(b:, {"lower": function("tr")})', 'call extend(g:, {"part": function("tr", ["a"])})', 'unlet g:Free', 'unlet g:Other',
      \ 'let g:l = [1, 2, 3] | lockvar 1 g:l | call sort(g:l)', 'call uniq(g:l)', 'call remove(g:l, 0)', 'call map(g:l, 1)', 'unlockvar g:l | lockvar g:l[1] | let g:l[0:2] = [4, 5, 6]',
      \ 'echo mapnew(v:, {k, v -> type(v)}).count', 'let g:n = 0 | call foreach(v:, {k, v -> execute("let g:n += k is v:key")}) | echo g:n > 50',
      \ 'echo islocked("v:lua.x")', 'let v:["lua"].x = 1', 'let v:["lua"] = 1',
      \ 'let g:l[0:0] = [7]', 'echo g:l', 'const g:k = 0z0102 | call remove(g:k, 0)', 'unlet g:k', 'call sort(v:_null_list)', 'call uniq(v:_null_list)',
      \ 'let g:menutrans_a = 1 | let g:menutrans_b = {} | let g:menu = 1 | menutrans clear', 'echo exists("g:menutrans_a") exists("g:menutrans_b") exists("g:menu")',
      \ 'call Scope("lower", function("tr"))', 'call Scope("Taken", function("tr"))', 'call Scope("Fine", function("tr"))', 'call Scope("a-b", 1)', 'call Scope("own", 2)',
      \ 'let g:d.F = function("tr") | delfunction g:d.F', "func g:d.H()\nendfunc", 'delfunction g:d.H', 'echo keys(g:d)',
      \ 'lockvar g:d', "func g:d.I()\nendfunc"]
  call Do(s:c)
endfor
call writefile(g:o, $OUT)
qa!
"""


# Watchers that take the item away: nvim then reads memory it has freed, so only rvim runs these.
FREED = """['unlet a:d[a:k]', 'silent! unlet g:e.key1']"""


# The dictionary of the walk gets more items than its table has slots left. nvim crashes, or searches
# the full table for ever, so only rvim runs these.
FILLED = r"""
set nomore encoding=utf-8
let g:o = []
func Make(n)
  let l:d = {}
  for l:i in range(a:n)
    let l:d['key' . l:i] = l:i
  endfor
  return l:d
endfunc
func More(d)
  let l:n = len(a:d)
  for l:i in range(g:more)
    let a:d['new' . l:n . '.' . l:i] = l:i
  endfor
  call remove(a:d, 'new' . l:n . '.0')
  let a:d['new' . l:n . '.0'] = 'again'
  call add(g:o, [has_key(a:d, 'none'), len(a:d) - l:n, len(keys(a:d)) == len(a:d)])
endfunc
func Step(k, v)
  let g:steps += 1
  unlockvar g:d
  call More(g:d)
  return a:v
endfunc
func Check(what, n, more)
  let l:lost = filter(range(a:n), '!has_key(g:d, "key" . v:val)')
  call add(g:o, [a:what, a:n, a:more, len(g:d) == a:n + g:steps * a:more, l:lost, g:steps == a:n])
endfunc
for [s:n, g:more] in [[1, 15], [1, 40], [10, 40], [14, 1], [40, 1], [42, 30], [200, 3]]
  for s:f in ['map', 'mapnew', 'foreach', 'filter']
    let [g:steps, g:d] = [0, Make(s:n)]
    call call(s:f, [g:d, s:f == 'filter' ? {k, v -> [Step(k, 1), 1][1]} : function('Step')])
    call Check(s:f, s:n, g:more)
  endfor
  let [g:steps, g:d, g:e] = [0, Make(s:n), {}]
  call dictwatcheradd(g:e, '*', {d, k, v -> Step(k, v)})
  call extend(g:e, g:d)
  call Check('extend', s:n, g:more)
endfor
call writefile(map(g:o, 'string(v:val)'), $OUT)
qa!
"""


def run(binary: str, directory: Path, freed: str = "[]", text: str = SCRIPT) -> list[str]:
    directory.mkdir()
    script, out = directory / "t.vim", directory / "out"
    script.write_text(text)
    env = editor_env(binary, directory)
    env["OUT"] = str(out)
    env["FREED"] = freed
    done = subprocess.run([binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(script)],
                          env=env, cwd=directory, capture_output=True, text=True, timeout=300, check=False)
    if not out.exists():
        raise SystemExit(f"FAIL: {binary}: exit {done.returncode}: {done.stderr[-1500:]}")
    return out.read_text(errors="replace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve())
    with tempfile.TemporaryDirectory() as directory:
        want = run(str(oracle_path()), Path(directory) / "nvim")
        got = run(rvim, Path(directory) / "rvim")
        alone = run(rvim, Path(directory) / "alone", FREED)
        filled = run(rvim, Path(directory) / "filled", text=FILLED)
    different = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in different[:: max(1, len(different) // 8)]:
        print(f"  nvim: {a[:300]}\n  rvim: {b[:300]}")
    if len(alone) != len(got) + 18:
        print(f"FAIL: {len(alone)} lines with the watchers that remove items, not {len(got) + 18}")
        return 1
    checks = [line for line in filled if line.startswith("['")]
    wrong = [line for line in checks if not line.endswith(", 1, [], 1]")]
    wrong += [line for line in filled if line.startswith("[1") or line.endswith(", 0]")]
    if wrong or len(checks) != 35:
        print(f"FAIL: walks of a dictionary that gets full: {len(checks)} of 35, {wrong[:5]}")
        return 1
    if different or len(want) != len(got) or len(want) < 3000:
        print(f"FAIL: {len(different)} of {len(want)} differ ({len(got)} from rvim)")
        return 1
    print(f"PASS: {len(want)} dictionary walks and extensions agree")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
