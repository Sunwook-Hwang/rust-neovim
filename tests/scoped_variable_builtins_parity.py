#!/usr/bin/env python3
"""getbufvar(), getwinvar(), gettabvar(), gettabwinvar() and their setters match nvim 0.12.6.

Every target (number, handle, name, pattern, wrong type), name form (variable, option, bare
scope, bare "&", wrong type) and default is combined. After each call the state the call may not
change is compared too: current buffer, window and tab page, the last used tab page, windows.
Usage: scoped_variable_builtins_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

SCRIPT = r"""
let g:out = []
edit one | let b:v = 'b-one' | let w:v = 'w-one' | setlocal ts=3 nu
let t:v = 't-one'
split two | let b:v = 'b-two' | let w:v = 'w-two' | setlocal ts=5 nowrap
badd hidden
tabnew three | let b:v = 'b-three' | let w:v = 'w-three' | let t:v = 't-two' | setlocal ts=7
vsplit | let w:v = 'w-four'
tabnew | tabnext 2
let g:handle = win_getid(1, 1)
let g:bufs = ["1", "2", "3", "4", "0", "-1", "99", "'one'", "'two'", "'t'", "'thr'", "''", "'%'", "'#'", "'$'", "'nope'", "'hidden'", "[]", "{}", "1.5", "v:null", "function('abs')"]
let g:wins = ["0", "1", "2", "3", "-1", "9999", "g:handle", "'1'", "'x'", "[]", "1.5"]
let g:tabs = ["0", "1", "2", "3", "4", "-1", "'2'", "[]"]
let g:names = ["'v'", "''", "'&ts'", "'&nu'", "'&wrap'", "'&'", "'&nosuch'", "'&l:ts'", "'&g:ts'", "'changedtick'", "'none'", "'v.x'", "1", "[]", "'&t_xx'", "'&columns'", "'a b'"]
func State()
  return [bufnr(), winnr(), tabpagenr(), tabpagenr('#'), winnr('$'), win_getid()]
endfunc
func Show(value)
  if type(a:value) != v:t_dict
    return string(a:value)
  endif
  return 'dict ' . string(sort(keys(a:value)))[:300]
endfunc
func Try(expr)
  let v:errmsg = ''
  try
    let l:shown = Show(eval(a:expr))
  catch
    let l:shown = v:exception
  endtry
  call add(g:out, a:expr . ' => ' . l:shown . ' | ' . v:errmsg . ' | ' . string(State()))
endfunc
func Loud(expr)
  redir => l:text
  silent! exe 'let l:r = ' . a:expr
  redir END
  call add(g:out, 'loud ' . a:expr . ' => ' . (exists('l:r') ? Show(l:r) : 'none') . ' | ' . l:text . ' | ' . v:errmsg)
endfunc
for s:n in g:names
  for s:d in ['', ", 'dflt'", ', [1]']
    for s:b in g:bufs
      call Try('getbufvar(' . s:b . ', ' . s:n . s:d . ')')
    endfor
    for s:w in g:wins
      call Try('getwinvar(' . s:w . ', ' . s:n . s:d . ')')
      for s:t in g:tabs
        call Try('gettabwinvar(' . s:t . ', ' . s:w . ', ' . s:n . s:d . ')')
      endfor
    endfor
    for s:t in g:tabs
      call Try('gettabvar(' . s:t . ', ' . s:n . s:d . ')')
    endfor
  endfor
endfor
for s:e in ["getbufvar([], 'v')", "getwinvar([], 'v')", "gettabvar([], 'v')", "gettabwinvar([], 1, 'v')", "getbufvar(1, [])", "getbufvar(1)", "getwinvar(1)"]
  call Loud(s:e)
endfor
for s:n in g:names
  for s:v in ['4', "'text'", '[1, 2]', 'v:true', '1.5', "function('abs')"]
    for s:b in g:bufs
      call Try('setbufvar(' . s:b . ', ' . s:n . ', ' . s:v . ')')
    endfor
    for s:w in g:wins
      call Try('setwinvar(' . s:w . ', ' . s:n . ', ' . s:v . ')')
      for s:t in g:tabs
        call Try('settabwinvar(' . s:t . ', ' . s:w . ', ' . s:n . ', ' . s:v . ')')
      endfor
    endfor
    for s:t in g:tabs
      call Try('settabvar(' . s:t . ', ' . s:n . ', ' . s:v . ')')
    endfor
    for s:i in range(1, bufnr('$'))
      call Try('getbufvar(' . s:i . ', ' . s:n . ')')
    endfor
  endfor
endfor
func Watch(d, k, v)
  call add(g:out, 'watch ' . a:k . ' ' . string(a:v) . string(State()))
  if get(g:, 'close', 0)
    silent! tabclose 3
  endif
endfunc
for s:t in range(1, 3)
  call dictwatcheradd(gettabvar(s:t, ''), '*', 'Watch')
endfor
call dictwatcheradd(getbufvar(1, ''), '*', 'Watch')
call dictwatcheradd(gettabwinvar(1, 1, ''), '*', 'Watch')
call Try("settabvar(1, 'w', 1)")
call Try("setbufvar(1, 'w', 1)")
call Try("settabwinvar(1, 1, 'w', 1)")
tabnext 3 | tabnext 2
let g:close = 1
call Try("settabvar(1, 'w', 2)")
sandbox call Try("setbufvar(1, 'sb', 1)")
sandbox call Try("setwinvar(1, 'sb', 1)")
sandbox call Try("settabvar(1, 'sb', 1)")
sandbox call Try("settabwinvar(1, 1, 'sb', 1)")
for s:l in ["'a'", "1", "0", "9", "[]"]
  for s:b in g:bufs
    call Try("matchbufline(" . s:b . ", 'o', " . s:l . ", '$')")
  endfor
endfor
" A scope that outlives its buffer, window or tab page, and scopes that change under a watcher.
func Scope(name, dict)
  call add(g:out, a:name . ' ' . string(sort(items(filter(copy(a:dict), 'type(v:val) != v:t_dict')))))
endfunc
silent! tabonly! | silent! only! | %bwipe!
for s:how in ['bwipe!', 'bdelete!', 'bunload!']
  enew | let b:kept = [1, 2] | call setline(1, 'x') | let s:b = b: | let b:me = b: | let s:nr = bufnr()
  let s:tick = b:changedtick
  exe 'enew! |' s:nr . s:how
  call Scope(s:how, s:b) | let s:b.later = 1 | call Scope(s:how, s:b)
  call Try('getbufvar(' . s:nr . ", 'kept', 'gone')") | call test_garbagecollect_now() | call Scope('collected', s:b)
  unlet s:b
endfor
split | let w:kept = {'a': 1} | let s:w = w: | let F = {-> w:kept} | close
call Scope('window', s:w) | let s:w.later = 2 | call test_garbagecollect_now() | call Scope('window', s:w) | call Try('F()')
tabnew | let t:kept = 'k' | let s:t = t: | tabclose
call Scope('tab', s:t) | let s:t.later = 3 | call test_garbagecollect_now() | call Scope('tab', s:t) | call Try('t:kept')
func Wipe(d, k, z)
  call add(g:out, 'watch ' . a:k . ' ' . string(a:z))
  exe s:do
endfunc
for s:do in ['', 'enew!', 'silent! bwipe!', 'unlet! b:one', 'let b:one = 9', 'silent! close!']
  for s:set in ['let b:one = 1', 'let b:one = 2', 'unlet! b:one', 'call setbufvar(1, "one", 3)', 'call nvim_buf_set_var(0, "one", 4)', 'silent! call nvim_buf_del_var(0, "one")', 'call setline(1, "tick")']
    split | enew! | let s:d = b:
    call dictwatcheradd(s:d, s:set =~ 'setline' ? 'changedtick' : 'one', 'Wipe')
    let v:errmsg = '' | silent! exe s:set
    call Scope(s:do . '/' . s:set, s:d) | call add(g:out, v:errmsg . ' ' . exists('b:one') . winnr('$'))
    silent! call dictwatcherdel(s:d, 'one', 'Wipe') | silent! call dictwatcherdel(s:d, 'changedtick', 'Wipe')
    silent! only!
  endfor
endfor
func Locals(x, ...) abort
  let l:y = a:x | let l:all = l: | let l:args = a:
  let G = {n -> [l:y, a:x, n, exists('g:y')]}
  return [G, l:all, l:args]
endfunc
let s:got = Locals(5, 6, 7) | call test_garbagecollect_now()
call add(g:out, string(s:got[0](1)) . string(sort(keys(s:got[1]))) . string(sort(keys(s:got[2]))))
for s:e in ['let v:version = 1', 'let v:new = 1', 'unlet v:count', 'let g: = {}', 'let b: = {}', 'unlet b:', 'lockvar b: | let b:new = 1 | unlockvar b:', 'call remove(b:, "changedtick")', 'call extend(b:, #{changedtick: 1})', 'let b:changedtick = 5', 'call remove(v:, "count")', 'call filter(g:, "v:key != \"handle\"")', 'let x = deepcopy(w:)', 'let g:self = g: | unlet g:self']
  try
    exe s:e | call add(g:out, s:e . ' ok')
  catch
    call add(g:out, s:e . ' ' . v:exception)
  endtry
endfor
call writefile(map(g:out, 'substitute(v:val, "\n", "^J", "g")') + ['END'], '{out}')
qa!
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        out, script = tmp / "out.txt", tmp / "s.vim"
        script.write_text(SCRIPT.replace("{out}", str(out)))
        env = editor_env(binary, tmp, LC_ALL="en_US.UTF-8")
        try:
            subprocess.run([str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless",
                            "-S", str(script)],
                           env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        lines = out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]
        return [line.replace(str(tmp), "TMP") for line in lines]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    got, want = run(rvi), run(ORACLE)
    if want[-1] != "END":
        print(f"FAIL: the oracle did not finish: {want[-1]}")
        return 1
    fails = 0
    for i in range(max(len(got), len(want))):
        g = got[i] if i < len(got) else "<missing>"
        w = want[i] if i < len(want) else "<missing>"
        if g != w:
            fails += 1
            if fails <= 20:
                print(f"FAIL #{i}\n  nvim: {w[:600]}\n  rvi:  {g[:600]}")
    print(f"scoped_variable_builtins_parity: {len(want) - fails}/{len(want)} match")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
