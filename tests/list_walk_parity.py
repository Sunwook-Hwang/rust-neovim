#!/usr/bin/env python3
"""Every way to walk, read and change a Vimscript list agrees with nvim 0.12.6.

The functions that read a list (from Vimscript, Lua, a tag function, a quickfix text function, the
cell widths, the spell and substitute callbacks) share one walk over its values. A list may be
short, empty, null, shared or part of itself, and a `:for` loop may change the list it runs over.
Two fixed pseudo-random sequences of changes check the list after every step.
Callbacks, autocommands and executed lines change the list that is being walked. Where nvim then
reads memory it has freed or does not return, only rvim runs: it has to give the result named here.
A change of a long list costs no more than in nvim, wherever it is.
Usage: list_walk_parity.py [rvi-binary]; the cost part needs an optimized binary.
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
PRELUDE = r"""
set nomore encoding=utf-8
let g:o = []
func Say(what, value)
  call add(g:o, a:what . ': ' . string(a:value))
endfunc
func Try(expr)
  try
    call Say(a:expr, eval(a:expr))
  catch
    call add(g:o, a:expr . ': ' . substitute(v:exception, '^Vim[^:]*:', '', ''))
  endtry
endfunc
func Do(what, command)
  try
    exe a:command
  catch
    call add(g:o, a:what . ': ' . substitute(v:exception, '^Vim[^:]*:', '', ''))
  endtry
endfunc
let g:seed = 7
func Rnd(n)
  let g:seed = (g:seed * 1103515245 + 12345) % 2147483648
  return (g:seed / 65536) % a:n
endfunc
"""
END = r"""
call writefile(g:o, $OUT)
qall!
"""
SCRIPT = r"""
let g:lists = ['[]', '[1]', '[3, 1, 2, 1]', '["b", "a", "b"]', '[[1], [], [1]]', 'v:_null_list', '[1, "x", 2.5, v:null, {}, 0z12]', 'range(12)']
for g:l in g:lists
  for g:f in ['max(%s)', 'min(%s)', 'join(%s, "-")', 'string(%s)', 'json_encode(%s)', 'len(uniq(copy(%s)))', 'reverse(copy(%s))',
        \ 'sort(copy(%s))', 'flatten(deepcopy(%s))', 'list2str(%s)', 'list2blob(%s)', 'get(%s, -1, "none")', 'copy(%s) == %s', 'luaeval("_A", %s)',
        \ 'reduce(%s, {a, v -> a . string(v)}, "")', 'reduce(%s, {a, v -> v})', 'indexof(%s, "v:val == 1")', 'items(%s)', 'and(1, %s)', 'msgpackdump(%s)',
        \ 'printf("%%d", %s)', 'cursor(%s)', 'setpos(".", %s)', 'has_key({}, %s)', 'call("max", [%s])', 'call("printf", %s)', 'extendnew(%s, [7], 1)']
    call Try(substitute(g:f, '%s', escape(g:l, '\&'), 'g'))
  endfor
  for g:i in range(-5, 5)
    for g:f in ['index(%s, 1, %d)', 'index(%s, "B", %d, 1)', 'count(%s, 1, 0, %d)', 'indexof(%s, {i, v -> v is 1 || v is# "b"}, {"startidx": %d})', 'get(%s, %d, "none")',
          \ '%s[%d]', '%s[%d:]', '%s[:%d]', '%s[%d:2]', 'remove(copy(%s), %d)', 'remove(copy(%s), %d, -1)', 'remove(copy(%s), 0, %d)',
          \ 'insert(copy(%s), 9, %d)', 'extend(copy(%s), [8, 9], %d)', 'flatten(deepcopy(%s), %d)', 'slice(%s, %d)', 'slice(%s, 0, %d)', 'repeat(%s, %d)']
      call Try(substitute(substitute(g:f, '%s', escape(g:l, '\&'), 'g'), '%d', g:i, 'g'))
    endfor
  endfor
endfor
" one sequence of changes, the list checked after each
let g:l = range(5)
for g:step in range(1500)
  let g:n = len(g:l)
  let g:a = Rnd(g:n + 3) - 1
  let g:b = Rnd(g:n + 3) - 1
  let g:c = ['call insert(g:l, g:step, g:a)', 'call add(g:l, g:step)', 'call remove(g:l, g:a)', 'call remove(g:l, g:a, g:b)',
        \ 'call extend(g:l, [g:step, "s"], g:a)', 'let g:l[g:a] = g:step', 'let g:l[g:a : g:b] = range(g:step, g:step + Rnd(4))', 'let g:l[g:a :] = [1, 2, 3]',
        \ 'unlet g:l[g:a]', 'unlet g:l[g:a : g:b]', 'call reverse(g:l)', 'call sort(g:l)', 'call uniq(g:l)', 'call filter(g:l, "v:key % 5 != 3")',
        \ 'call map(g:l, "v:val . 1")', 'let g:l[g:a : g:b] += [1, 2]', 'let g:l[g:a] .= "z"', 'let g:l += g:l[: 3]', 'call extend(g:l, g:l, g:a)',
        \ 'let g:l = g:l[g:a : ] + g:l[: g:b]', 'call insert(g:l, copy(g:l))', 'call flatten(g:l)', 'let [g:x, g:y; g:z] = g:l'][Rnd(23)]
  let g:e = ''
  try
    exe g:c
  catch
    let g:e = substitute(v:exception, '^Vim[^:]*:', '', '')
  endtry
  call add(g:o, g:step . ' ' . g:c . ' ' . g:a . ' ' . g:b . ' ' . g:e . ' ' . string([g:l, get(g:l, g:a, '-')]) . index(g:l, 1))
  if len(g:l) > 40
    call remove(g:l, 12, -3)
  endif
endfor
" a loop over a list that changes
for g:c in ['call remove(l, 0)', 'call remove(l, -1)', 'call remove(l, index(l, i))', 'call insert(l, 9)', 'call insert(l, 9, index(l, i) + 1)', 'call add(l, 9)',
      \ 'call reverse(l)', 'call sort(l, "f")', 'call filter(l, "v:val != " . i)', 'call filter(l, "v:val > 3")', 'let l[0:1] = [7, 8]', 'let l = []',
      \ 'call extend(l, [5, 5], 1)', 'unlet l[1:2]', 'call remove(l, 0, -1)', 'call flatten(l)', 'call uniq(l)', 'call map(l, "v:val + 1")']
  func! Loop()
    let l = [4, 2, 6, 6, 1, 3]
    let seen = []
    for i in l
      call add(seen, i)
      if len(seen) > 12
        break
      endif
      if len(seen) % 2
        exe g:c
      endif
      for j in l
        if j == i
          break
        endif
      endfor
    endfor
    call Say(g:c, [seen, l])
  endfunc
  try
    call Loop()
  catch
    call add(g:o, g:c . ' ' . v:exception)
  endtry
endfor
" several loops over one list at a time: each stays on its value when the list changes in the others,
" also after the one inside it has ended
for g:c in ['call remove(l, 0)', 'call remove(l, -1)', 'call insert(l, 9, 0)', 'call insert(l, 9, 2)', 'call add(l, 9)', 'call reverse(l)', 'call sort(l)',
      \ 'call remove(l, index(l, i))', 'call remove(l, index(l, j))', 'call filter(l, "v:val != j")', 'let l[1:2] = [7, 8]', 'let l = [0] + l', 'call uniq(l)']
  for g:at in range(1, 9, 2)
    func! Loops()
      let l = [4, 2, 6, 1, 3]
      let [seen, n] = [[], 0]
      for i in l
        for j in l
          for k in l
            let n += 1
            call add(seen, [i, j, k])
            if n % g:at == 0 && n < 60 && len(l) > 2 && len(l) < 9
              exe g:c
            endif
            if k == 6 || n > 60
              break
            endif
          endfor
          let [y; z] = l
          call add(seen, [j, y, z])
          if n % 3 == 0 && n < 60 && len(l) > 2
            call remove(l, 1)
          endif
        endfor
        call add(seen, i)
      endfor
      call Say(g:c . g:at, [seen, l])
    endfunc
    call Do(g:c, 'call Loops()')
  endfor
endfor
" lists that contain themselves are freed or kept
for g:i in range(20)
  let g:s = [1, [2], {}]
  call add(g:s, g:s)
  let g:s[2].l = g:s
  let g:k = [g:s, deepcopy(g:s), copy(g:s)]
  call Say('self', g:k)
  unlet g:s
endfor
call garbagecollect(1)
let g:k[0][1][0] = 5
call Say('kept', g:k)
lockvar 2 g:k
call Try('add(g:k, 1)')
call Try('add(g:k[0], 1)')
call Try('add(g:k[0][1], 1)')
call Try('sort(g:k)')
unlockvar g:k
" readers outside the expression code
for g:c in ['[]', '[[0x111, 0x222, 2]]', '[[1, 2, 3]]', '[[0x111, 0x222]]', '[3]', '[[0x300, 0x301, 1], [0x200, 0x250, 2]]', '[[0x200, 0x250, 2], [0x240, 0x260, 2]]', '[[0x222, 0x111, 2]]', 'v:_null_list', '[[0x100, 0x101, 1, 4]]']
  call Try('setcellwidths(' . g:c . ')')
  call Say('widths', getcellwidths())
endfor
call setcellwidths([])
for g:c in ['[]', '["one"]', '["one", "two", "three", "four"]', '["one", [], "three"]', '[1, 2.5]', 'v:_null_list', '"text"']
  exe 'func! Qf(info)' . "\n" . 'return ' . g:c . "\n" . 'endfunc'
  try
    call setqflist([], ' ', #{lines: ['a:1:x', 'b:2:y', 'c:3:z'], efm: '%f:%l:%m', quickfixtextfunc: 'Qf'})
    copen
  catch
    call add(g:o, 'qf ' . v:exception)
  endtry
  call Say('qf ' . g:c, getline(1, '$'))
  cclose
endfor
for g:c in ['[]', '[#{name: "n", filename: "f", cmd: "1"}]', '[#{name: "n", filename: "f", cmd: "1", kind: "k", user: "u"}, #{name: "m"}]', '[#{name: "n", filename: "f", cmd: "1"}, 3]', 'v:_null_list', 'v:null', '7']
  exe 'func! Tf(p, f, i)' . "\n" . 'return ' . g:c . "\n" . 'endfunc'
  set tagfunc=Tf
  call Try('taglist("n")')
  set tagfunc=
endfor
for g:c in ['["abc", "xbz", "b"]', '[#{t: "ab"}, #{t: "cb"}, 3, #{u: "b"}]', '[]', '[1, 2]']
  call Try('matchfuzzy(' . g:c . ', "b")')
  call Try('matchfuzzypos(' . g:c . ', "b", #{key: "t"})')
  call Try('matchfuzzy(' . g:c . ', "b", #{text_cb: {v -> v.t}, limit: 1})')
  call Try('setline(1, ' . g:c . ')')
  call Try('appendbufline("%", 1, ' . g:c . ')')
  call Say('lines', getline(1, '$'))
endfor
" a list without a value has nothing to walk, and is as good as before afterwards
let g:e = []
for g:c in ['for x in g:e | call add(g:e, 1) | endfor', 'for [x, y] in g:e | endfor', 'call execute(g:e)', 'call filter(g:e, "add(g:e, 1)")', 'call map(g:e, "add(g:e, 1)")', 'call foreach(g:e, "add(g:e, 1)")', 'call uniq(g:e, {a, b -> 0})', 'call setqflist(g:e)', 'call setqflist(g:e, "a")', 'call setqflist(g:e, "r")', 'call setloclist(0, g:e)', 'call setqflist([], " ", {"lines": g:e})', 'cgetexpr g:e', 'caddexpr g:e', 'call setline(1, g:e)', 'call append(0, g:e)', 'let [; r] = g:e', 'let [x; r] = g:e']
  call Do(g:c, g:c)
  call Say(g:c, [g:e, getqflist({'nr': '$', 'size': 1, 'title': 1}), getline(1, '$')])
  call add(g:e, 1)
  call Say('then', [map(copy(g:e), 'v:val + 1'), remove(g:e, 0)])
endfor
call Try('mapnew(g:e, "1")')
call Try('indexof(g:e, "1")')
call Try('execute(g:e)')
call Try('substitute("abcabc", "\\(b\\)\\(c\\)", {m -> string(m) . len(m)}, "g")')
call Try('substitute("abcabc", "b", {m -> string(sort(copy(m))[-1]) . m[0]}, "g")')
for g:c in ['[0, 0, 0, 5]', '[1, 0, 0]', '[1, "x", 0, 0]']
  call Try('luaeval("_A", {"_TYPE": v:msgpack_types.integer, "_VAL": ' . g:c . '})')
endfor
for g:c in ['[[1, 2], ["a", 3]]', '[[1, 2], ["a"]]', '[]', '[3]']
  call Try('luaeval("vim.inspect(_A)", {"_TYPE": v:msgpack_types.map, "_VAL": ' . g:c . '})')
endfor
for g:c in ['[5, ["ab", "c"]]', '[500, ["a"]]', '[5]', '[5, 6]', '["a", ["b"]]']
  call Try('luaeval("vim.inspect(_A)", {"_TYPE": v:msgpack_types.ext, "_VAL": ' . g:c . '})')
  call Try('msgpackdump([{"_TYPE": v:msgpack_types.ext, "_VAL": ' . g:c . '}])')
endfor
call Try('luaeval("vim.inspect(_A)", {"_TYPE": v:msgpack_types.array, "_VAL": [1, [2]]})')
call writefile(range(9), 'nine')
for g:i in range(-11, 11)
  call Try('readfile("nine", "", ' . g:i . ')')
endfor
"""
CHANGES = r"""
" changes with ranges, operators, locks, lists in lists and callbacks that read the list
let g:l = range(6)
let g:m = [0, 1]
for g:step in range(1500)
  let g:n = len(g:l)
  let g:a = Rnd(2 * g:n + 4) - g:n - 2
  let g:b = Rnd(2 * g:n + 4) - g:n - 2
  let g:c = ['call insert(g:l, g:step, g:a)', 'let g:x = remove(g:l, g:a)', 'let g:x = remove(g:l, g:a, g:b)', 'unlet g:l[g:a : g:b]', 'unlet g:l[g:a :]',
        \ 'let g:l[g:a : g:b] = [g:step] + g:l[: Rnd(3)]', 'let g:l[g:a : g:b] .= ["p", "q"]', 'let g:l[g:a : g:b] = g:l[g:b : g:a]', 'let g:l[g:a : g:b] = g:l',
        \ 'call extend(g:l, g:m, g:a)', 'call extend(g:l, g:l)', 'let g:l += g:l', 'let g:x = g:l[g:a : g:b]', 'let g:x = g:l[g:a : g:b] is g:l',
        \ 'call filter(g:l, "index(g:l, v:val) == v:key")', 'call filter(g:l, "len(g:l) > v:key + 1")', 'call map(g:l, "len(g:l) . get(g:l, v:key + 1, 0)")',
        \ 'let g:x = mapnew(g:l, {k, v -> index(g:l, v) == k})', 'call add(g:l, g:m)', 'let g:m = copy(g:l[: 2])', 'call add(g:m, g:step)', 'unlockvar g:l | call flatten(g:l, 1)',
        \ 'lockvar 1 g:l', 'lockvar 2 g:l', 'unlockvar 2 g:l', 'unlockvar 2 g:l', 'unlockvar g:l', 'let g:l = deepcopy(g:l)', 'let g:x = g:l == deepcopy(g:l)',
        \ 'let g:x = repeat(g:l, 2) == g:l + g:l', 'let g:x = slice(g:l, g:a, g:b)', 'call sort(g:l, {a, b -> string(a) > string(b) ? 1 : -1})', 'call uniq(sort(g:l))',
        \ 'let [g:l[g:a], g:l[g:b]] = [g:l[g:b], g:l[g:a]]', 'call reverse(g:l[g:a :])', 'let g:l[g:a][0] = g:step', 'unlet g:l[g:a][0]'][Rnd(37)]
  let g:x = ''
  let g:e = ''
  try
    exe g:c
  catch
    let g:e = substitute(v:exception, '^Vim[^:]*:', '', '')
  endtry
  call add(g:o, g:step . ' ' . g:c . ' ' . g:a . ' ' . g:b . ' ' . g:e . ' ' . string([g:x, g:l, g:m]))
  if len(g:l) > 30
    unlockvar 2 g:l
    unlet g:l[9 : -4]
  endif
endfor
" loops in loops over one list, with a change at any depth
for g:c in ['call remove(g:l, 0)', 'call remove(g:l, 0, 1)', 'call remove(g:l, -1)', 'unlet g:l[1 : 2]', 'unlet g:l[1 :]', 'call insert(g:l, 8)', 'call insert(g:l, 8, -1)',
      \ 'call add(g:l, 8)', 'let g:l[1 : 2] = [8, 9]', 'let g:l[3 : 5] = [6, 7, 8]', 'let g:l += [8]', 'call extend(g:l, g:l, 1)', 'call reverse(g:l)', 'call sort(g:l)',
      \ 'call filter(g:l, "v:val % 2")', 'call map(g:l, "v:val + 1")', 'call uniq(g:l)', 'call flatten(add(g:l, [1, [2]]))', 'let g:l = [5]', 'let g:l = copy(g:l)',
      \ 'let g:l[0] = 9', 'unlet g:l', 'lockvar g:l']
  for g:depth in range(3)
    let g:l = [3, 1, 2, 2]
    let g:seen = []
    let g:k = 0
    try
      for g:i in g:l
        let g:seen += ['a', g:i]
        if g:depth == 0 && len(g:seen) < 9 | exe g:c | endif
        for g:j in g:l
          let g:seen += ['b', g:j]
          if g:depth == 1 && len(g:seen) < 9 | exe g:c | endif
          for g:k in g:l
            let g:seen += [g:k]
            if g:depth == 2 && len(g:seen) < 9 | exe g:c | endif
            if len(g:seen) > 150 | break | endif
          endfor
          if len(g:seen) > 150 | break | endif
        endfor
        if len(g:seen) > 150 | break | endif
      endfor
    catch
      call add(g:seen, substitute(v:exception, '^Vim[^:]*:', '', ''))
    endtry
    unlockvar! g:l
    call Say(g:c . g:depth, [g:seen, get(g:, 'l', 'gone')])
  endfor
endfor
for [g:x, g:y; g:z] in [[1, 2], [3, 4, 5], [6, 7, 8, 9]]
  call Say('unpack', [g:x, g:y, g:z])
endfor
" locks at any depth
for g:lock in ['', '1 ', '2 ', '3 ', '! ']
  for g:c in ['call add(g:l, 1)', 'let g:l[0] = 1', 'let g:l[1][0] = 1', 'call add(g:l[1], 1)', 'let g:l[1][1][0] = 1', 'call add(g:l[1][1], 1)', 'let g:l[2].a = 1', 'let g:l[2].b[0] = 1',
        \ 'unlet g:l[0]', 'unlet g:l[1][0]', 'let g:l[0 : 1] = [5, 6]', 'let g:l[2 : 4] = [5, 6, 7]', 'let g:l += [1]', 'call sort(g:l)', 'call reverse(g:l)', 'call map(g:l, 3)', 'call remove(g:l, 0)',
        \ 'call extend(g:l, [1])', 'call insert(g:l, 1)', 'let g:l = 5', 'unlet g:l']
    unlet! g:l
    let g:l = [0, [1, [2, 3]], {'b': [4]}]
    exe 'lockvar' . g:lock . ' g:l'
    call Do(g:lock . g:c, g:c)
    unlockvar! g:l
    call Say(g:lock . g:c, get(g:, 'l', 'gone'))
  endfor
endfor
" lists that hold themselves
let g:l = [1, [2]]
call add(g:l, g:l)
call add(g:l[1], g:l)
let g:l2 = deepcopy(g:l)
let g:l3 = copy(g:l)
lua collected = 0; function held() local p = newproxy(true); getmetatable(p).__gc = function() collected = collected + 1 end; return function() return p end end
call Say('cycle', [g:l, g:l2, g:l3, g:l2[2] is g:l2, g:l3[2] is g:l, g:l2[1][1] is g:l2])
call Say('equal', [g:l == g:l, g:l == g:l3, g:l is g:l3, g:l[2] == g:l, g:l[1] == g:l2[1]])
let g:l2[1][0] = 3
call Say('not equal', [g:l == g:l2, g:l != g:l2, index(g:l3, g:l), index([g:l2], g:l3), count(g:l, g:l)])
call Try('json_encode(g:l)')
call Try('msgpackdump([g:l])')
call Try('deepcopy(g:l, 1) == g:l')
call Try('luaeval("rawequal(_A[3], _A)", g:l)')
for g:i in range(50)
  let g:s = [g:i, {}, luaeval('held()')]
  let g:s[1].back = g:s
  call extend(g:s, [[g:s]] + g:s)
  unlet g:s
endfor
let v:testing = 1 | call test_garbagecollect_now() | let v:testing = 0
lua collectgarbage() collectgarbage()
call Say('collected', luaeval('collected'))
call Say('after collection', [g:l, g:l3])
unlet g:l g:l2
let v:testing = 1 | call test_garbagecollect_now() | let v:testing = 0
call Say('copy after collection', g:l3)
unlet g:l3
for [g:c, g:n] in [['[1, g:l, 3]', 9], ['[1, g:l, [3, [4]]]', 1], ['[[1, [2, [3]]], [], [[]], 4]', 0], ['[[1, [2, [3]]], [], [[]], 4]', 1], ['[[1, [2, [3]]], [], [[]], 4]', 2]]
  let g:l = []
  exe 'call extend(g:l, ' . g:c . ')'
  call Try('flatten(g:l, g:n)')
  call Try('flattennew(' . (g:c =~ 'g:l' ? '[g:n]' : g:c) . ', g:n)')
endfor
" a:000 outlives its call
func Keep(first, ...)
  let g:kept = a:000
  let l:sum = 0
  for l:v in a:000
    let l:sum += len(string(l:v))
  endfor
  call Do('a:000', 'call add(a:000, 1)')
  call Do('a:000', 'let a:000[0] = 1')
  call Do('a:000', 'unlockvar! a:000 | call remove(a:000, 0)')
  return [l:sum, a:0, get(a:000, -1, 'none')]
endfunc
let g:cases = ['0', '0, 1', '0, "text", [1, 2], {"a": 1}', '0, g:kept, g:kept', join(range(20), ', ')]
for g:c in g:cases
  call Try('Keep(' . g:c . ')')
  let v:testing = 1 | call test_garbagecollect_now() | let v:testing = 0
  call Say('kept', g:kept)
endfor
func Closure(...)
  return {-> a:000 + [a:0]}
endfunc
let g:f = [Closure(), Closure('x' . 1), Closure([2], 'y' . 2)]
let v:testing = 1 | call test_garbagecollect_now() | let v:testing = 0
call Say('closures', map(copy(g:f), 'v:val()'))
func Default(a, b = a:0, ...)
  return [a:a, a:b, a:000]
endfunc
call Try('Default(1)')
call Try('Default(1, 2, 3)')
" the list of matches that substitute() gives
call Try('substitute("one two", "\\w\\+", {m -> add(m, 1)}, "g")')
call Try('substitute("one two", "\\w\\+", {m -> substitute(m[0], ".", {n -> n[0] . len(n)}, "g")}, "")')
" lines given to execute() that change the list they are in
for g:c in ['call insert(g:l, "let g:y = 0")', 'call remove(g:l, 0)', 'call add(g:l, "echo 7")', 'call insert(g:l, "echo 8", 1)', 'call reverse(g:l)', 'let g:l[1] = "echo 9"', 'let g:l = []', 'call filter(g:l, "v:key")']
  func! Change()
    let g:n += 1
    if g:n < 3 | exe g:c | endif
  endfunc
  for g:l in [['echo 1', 'call Change()', 'echo 2', 'if 1', 'echo 3', 'endif', 'echo len(g:l)'], ['call Change()', 'echo 2', 'call Change()']]
    let g:n = 0
    call Try('execute(g:l)')
    call Say(g:c, g:l)
  endfor
endfor
call Try('execute(["echo 1", ["x"], "echo 2"])')
" expressions of indexof(), reduce(), filter() and map() that change the list
for g:c in ['call add(g:l, 5)', 'call insert(g:l, 5)', 'call insert(g:l, 5, 1)', 'call remove(g:l, -1)', 'let g:l[1] = 5', 'let g:l = []', 'let g:l[3 : 5] = [5, 6, 7]', 'let g:l[5 : 6] = [6, 7]', 'let g:l += [5]', 'unlet g:l[-1]',
      \ 'unlockvar g:l | call insert(g:l, 5)', 'unlockvar g:l | call insert(g:l, 5, 1)', 'unlockvar g:l | call add(g:l, 5)', 'unlockvar g:l | call remove(g:l, 0)',
      \ 'unlockvar g:l | call remove(g:l, -1)', 'unlockvar g:l | call reverse(g:l)']
  let g:n = 0
  func! Once()
    let g:n += 1
    if g:n == 2 | exe g:c | endif
    return g:n > 30
  endfunc
  for g:e in ['indexof(g:l, {i, v -> Once() || v == 5})', 'indexof(g:l, "Once() || v:val == 3", {"startidx": 1})', 'reduce(g:l, {a, v -> [a, Once() ? 0 : v]})', 'reduce(g:l, {a, v -> a + v + Once()}, 10)',
        \ 'filter(g:l, {k, v -> !Once() && v != 2})', 'map(g:l, {k, v -> Once() ? 0 : k . v})', 'mapnew(g:l, {k, v -> Once() ? 0 : [k, v]})', 'foreach(g:l, {k, v -> Once()})']
    let g:n = 0
    let g:l = [1, 2, 3, 4]
    call Try(g:e)
    call Say(g:c, g:l)
  endfor
endfor
" autocommands of the buffers that quickfix entries make
for g:c in ['call add(g:l, g:new)', 'call insert(g:l, g:new)', 'call insert(g:l, g:new, 1)', 'call remove(g:l, -1)', 'let g:l = []', 'let g:l[3 : 5] = [g:new, g:new, g:new]']
  for g:e in ['setqflist(g:l)', 'setqflist([], " ", {"items": g:l})', 'setloclist(0, g:l, "a")', 'setqflist([], " ", {"lines": g:l, "efm": "%f:%l:%m"})', 'execute("cgetexpr g:l")']
    let g:text = g:e =~ 'lines\|expr'
    let g:new = g:text ? 'qnew:9:n' : #{filename: 'qnew', lnum: 9}
    let g:l = map(['qa', 'qb', 'qc', 'qd'], {k, v -> g:text ? v . ':' . k . '1:t' : #{filename: v, lnum: k + 1}})
    set efm=%f:%l:%m
    let g:n = 0
    augroup change
      au!
      au BufNew * let g:n += 1 | if g:n == 2 | exe g:c | endif
    augroup END
    call Try(g:e)
    au! change
    call Say(g:c, map(getqflist() + getloclist(0), '[bufname(v:val.bufnr), v:val.lnum, v:val.text]'))
    call Say('left', len(g:l))
    silent! bwipe! qa qb qc qd qnew
    call setqflist([], 'f')
    call setloclist(0, [], 'f')
  endfor
endfor
" a text function of matchfuzzy(), and a listener of changed lines
for g:c in ['call add(g:l, g:new)', 'call insert(g:l, g:new)', 'call insert(g:l, g:new, 1)', 'call remove(g:l, -1)', 'let g:l = []']
  let g:new = #{t: 'abc'}
  func! Text(v)
    let g:n += 1
    if g:n == 2 | exe g:c | endif
    return a:v.t
  endfunc
  for g:e in ['matchfuzzy(g:l, "a", {"text_cb": function("Text")})', 'matchfuzzypos(g:l, "a", {"text_cb": function("Text")})[0]']
    let g:n = 0
    let g:l = [#{t: 'a1'}, #{t: 'a2'}, #{t: 'b'}, #{t: 'a3'}]
    if g:c =~ 'add\|insert' | call add(g:l, #{t: 'a4'}) | endif
    call Try(g:e)
    call Say(g:c, g:l)
  endfor
endfor
new
lua vim.api.nvim_buf_attach(0, false, { on_lines = function() vim.g.n = vim.g.n + 1; if vim.g.n == 2 then vim.cmd(vim.g.c) end end })
for g:c in ['call add(g:l, "new")', 'call insert(g:l, "new")', 'call insert(g:l, "new", 1)', 'call remove(g:l, -1)', 'let g:l = []', 'let g:l[3 : 5] = ["x", "y", "z"]']
  for g:e in ['setline(1, g:l)', 'append(1, g:l)', 'setbufline("%", 2, g:l)', 'appendbufline("%", "$", g:l)']
    let g:n = 5
    silent %d _
    call setline(1, range(7))
    let g:n = 0
    let g:l = ['one', 'two', 3, 'four']
    call Try(g:e)
    call Say(g:c, [getline(1, '$'), g:l])
  endfor
endfor
bwipe!
call feedkeys("2\<CR>", 't')
call Try('inputlist(["pick", "1", "2"])')
" a timer changes the list at the prompt of inputlist(): a click counts from the length it has then
func Pick(change, row)
  exe a:change
  if a:row < 0 | call nvim_input('2<CR>') | else | call nvim_input_mouse('left', 'press', '', 0, a:row, 0) | endif
endfunc
for g:c in ['call add(g:l, "new")', 'call insert(g:l, "new")', 'call remove(g:l, 0, 2)', 'call filter(g:l, 0)', 'let g:l = []', 'unlet g:l']
  for g:r in [-1, 18, 22]
    let g:l = ['pick', '1', '2', '3', '4']
    call timer_start(0, {-> Pick(g:c, g:r)})
    call Say(g:c . g:r, [inputlist(g:l), get(g:, 'l', 'gone')])
  endfor
endfor
" sort() and uniq() with a function that looks at the list, or adds to it
for g:n in [2, 9, 305]
  let g:l = map(range(g:n), '(v:val * 7919) % 31')
  call Try('sort(g:l, {a, b -> a == b ? 0 : a > b ? 1 : -1})')
  call Try('uniq(g:l, {a, b -> index(g:l, a) == index(g:l, b) ? 0 : a - b})')
  let g:l = map(range(g:n), '(v:val * 7919) % 31')
  call Try('len(sort(g:l, {a, b -> [copy(g:l), a - b][1]}))')
  call Try('uniq(copy(g:l), {a, b -> [execute("let g:l[0] = 77"), a - b][1]})')
  call Say('sorted', g:l)
endfor
"""
# The function of sort() or uniq() changes the list. nvim sorts the values that the list had at the start, wherever
# they are now, and drops what came to it; uniq() goes on behind the value it stood on. A value that sort() still has
# to look at must not be removed here: nvim then reads memory it has freed.
CALLBACKS = r"""
func! Compare(a, b)
  let g:n += 1
  if g:n < 60 && (g:when == 0 || g:n == g:when)
    exe g:c
  endif
  let [a, b] = [string(a:a), string(a:b)]
  return a ==# b ? 0 : a ># b ? 1 : -1
endfunc
func! Sorted(f, start)
  let [g:l, g:n, g:r, v:errmsg] = [deepcopy(a:start), 0, 'none', '']
  let kept = g:l
  silent! let g:r = call(a:f, [g:l, 'Compare'])
  call Say(a:f . string(a:start) . g:when . g:c, [g:r, kept, g:l, g:n, v:errmsg])
endfunc
let g:lists = [[3, 1, 2], [5, 3, 4, 1, 2], [9, 2, 7, 4, 4, 6, 1, 8, 3], ['c', 'a', 'b'], ['e', 'b', 'b', 'a', 'd'], [4, 4, 2, 2],
      \ [1, 1, 2, 2, 2, 1], [4, [3], [[2]], 1], map(range(50), 'v:val * 37 % 50')]
for g:c in ['call add(g:l, 99)', 'call extend(g:l, [99, 99])', 'call insert(g:l, 99)', 'call insert(g:l, 99, 1)', 'call insert(g:l, 99, -1)',
      \ 'call extend(g:l, [99, 0], 0)', 'call extend(g:l, [99, 0], 2)', 'let g:l[0] = 99', 'let g:l[1] = 99', 'let g:l[1 : 2] = [99, 0]',
      \ 'let g:l[-1 :] = [99, 0, 99]', 'call reverse(g:l)', 'call sort(g:l)', 'call sort(g:l, {a, b -> a == b ? 0 : a < b ? 1 : -1})',
      \ 'call sort(g:l, "N")', 'call filter(g:l, 1)', 'call map(g:l, "v:val . 1")', 'let g:l = [99]', 'lockvar g:l', 'throw "oops"',
      \ 'call insert(g:l, 99) | throw "oops"', 'call foo#bar()', 'call add(g:l, 99) | call remove(g:l, -1)',
      \ 'call insert(g:l, 99) | call remove(g:l, 0)', 'return "a"', 'return []', 'call insert(g:l, 99) | return []']
  for g:f in ['sort', 'uniq']
    for g:start in g:lists
      for g:when in [0, 1, 2, 4]
        call Sorted(g:f, g:start)
      endfor
    endfor
  endfor
endfor
for g:c in ['call remove(g:l, 0)', 'unlet g:l[0]', 'call remove(g:l, 0) | return []']
  for g:when in [1, 2]
    call Sorted('uniq', [5, 3, 4, 1, 2])
    call Sorted('uniq', ['e', 'b', 'c', 'a', 'd'])
  endfor
endfor
"""
# What nvim answers here depends on memory it has freed, or it does not answer.
ONLY_RVIM = r"""
let g:l = [1, 2, 3]
let g:l[1:] = g:l
call Say('own tail', len(g:l))
let g:l = [1, [2, [3]]]
call add(g:l, g:l)
call flatten(g:l, 2)
call Say('flat', len(g:l))
for g:lock in [1, 2]
  let g:l = [0, [1, [2, 3]]]
  exe 'lockvar' g:lock 'g:l'
  call Try('flatten(g:l)')
  call Say('locked', g:l)
  unlockvar! g:l
endfor
let g:l = [[1, v:_null_list], v:_null_list, 2]
call Try('flatten(g:l)')
for g:c in ['call remove(g:l, 0)', 'call remove(g:l, 0, 299)', 'call filter(g:l, 0)', 'call remove(g:l, 0, -1)', 'unlet g:l[3 : 200]',
      \ 'call add(g:l, remove(g:l, 0))', 'call flatten(g:l)']
  " uniq() never ends when each call puts a value behind the last one.
  for g:e in g:c =~ 'add' ? ['sort'] : ['sort', 'uniq']
    let g:l = map(range(305), '[(v:val * 7919) % 31 . "x"]')
    let [g:k, v:errmsg] = [deepcopy(g:l), '']
    silent! let g:r = call(g:e, [g:l, {a, b -> [execute(g:c, 'silent!'), string(a) > string(b) ? 1 : string(a) < string(b) ? -1 : 0][1]}])
    call Say(g:e . ': ' . g:c, [len(g:r), g:r is g:l, g:r == sort(g:k), v:errmsg])
  endfor
endfor
let g:l = map(range(305), '305 - v:val')
call Try('len(sort(g:l, {a, b -> [add(g:l, 7), a - b][1]}))')
call Say('sorted', g:l == range(1, 305))
let g:l = ['a1', 'b2', 'c3', 'd4']
call Try('indexof(g:l, {i, v -> [i ? 0 : remove(g:l, 0, 1), v == "d4"][1]})')
let g:l = ['a1', 'b2', 'c3', 'd4']
call Try('reduce(g:l, {a, v -> [execute("let g:l[1] = 55"), a . v][1]})')
let g:l = ['a1', 'b2', 'c3', 'd4']
unlet! g:n
call Try('map(g:l, {k, v -> [execute("unlockvar g:l | silent! call remove(g:l, 0)"), v . k][1]})')
let g:l = ['call remove(g:l, 0, 1)', 'echo 1', 'echo 2']
call Try('execute(g:l)')
let g:held = []
call Try('substitute("one two", "\\(\\w\\)\\(\\w*\\)", {m -> [add(g:held, m), m[2] . m[1]][1]}, "g")')
call Say('held', g:held)
"""
ONLY_RVIM_WANT = """own tail: 4
flat: 6
flatten(g:l): E741: Value is locked: flatten() argument
locked: [0, [1, [2, 3]]]
flatten(g:l): E741: Value is locked: flatten() argument
locked: [0, [1, [2, 3]]]
flatten(g:l): [1, 2]
sort: call remove(g:l, 0): [305, 1, 1, 'E684: List index out of range: 0']
uniq: call remove(g:l, 0): [1, 1, 0, '']
sort: call remove(g:l, 0, 299): [305, 1, 1, 'E684: List index out of range: 299']
uniq: call remove(g:l, 0, 299): [5, 1, 0, 'E684: List index out of range: 299']
sort: call filter(g:l, 0): [305, 1, 1, '']
uniq: call filter(g:l, 0): [0, 1, 0, '']
sort: call remove(g:l, 0, -1): [305, 1, 1, 'E684: List index out of range: 0']
uniq: call remove(g:l, 0, -1): [0, 1, 0, '']
sort: unlet g:l[3 : 200]: [305, 1, 1, 'E684: List index out of range: 3']
uniq: unlet g:l[3 : 200]: [3, 1, 0, '']
sort: call add(g:l, remove(g:l, 0)): [305, 1, 1, '']
sort: call flatten(g:l): [305, 1, 1, '']
uniq: call flatten(g:l): [305, 1, 0, '']
len(sort(g:l, {a, b -> [add(g:l, 7), a - b][1]})): 305
sorted: 1
indexof(g:l, {i, v -> [i ? 0 : remove(g:l, 0, 1), v == "d4"][1]}): 2
reduce(g:l, {a, v -> [execute("let g:l[1] = 55"), a . v][1]}): 'a1b2c3d4'
map(g:l, {k, v -> [execute("unlockvar g:l | silent! call remove(g:l, 0)"), v . k][1]}): []
execute(g:l): '\x002'
substitute("one two", "\\\\(\\\\w\\\\)\\\\(\\\\w*\\\\)", {m -> [add(g:held, m), m[2] . m[1]][1]}, "g"): 'neo wot'
held: [['one', 'o', 'ne', '', '', '', '', '', '', ''], ['two', 't', 'wo', '', '', '', '', '', '', '']]
"""

# Each one runs 5000 times on a list of 100000 values. Work that grows with the list is many times nvim's.
LONG_CHANGES = [
    "call add(g:l, 1)",
    "call insert(g:l, 1)",
    "call insert(g:l, 1, 2)",
    "call insert(g:l, 1, -2)",
    "call extend(g:l, [1, 2])",
    "call extend(g:l, [1, 2], 0)",
    "call extend(g:l, [1, 2], 2)",
    "call extend(g:l, [1, 2], -2)",
    "call remove(g:l, 0)",
    "call remove(g:l, 2)",
    "call remove(g:l, -1)",
    "call remove(g:l, -3)",
    "call remove(g:l, 1, 3)",
    "call remove(g:l, -4, -2)",
    "unlet g:l[1:2]",
    "let g:l[-2] = 1",
    "call insert(g:l, 1, 50000)",
    "call remove(g:l, 50000)",
    "call remove(g:l, 50000, 50002)",
]
COST_LIMIT = 1.3


def costs(rvim: str, home: str) -> int:
    if not _work_meter.available():
        return 0
    failed = 0
    for change in LONG_CHANGES:
        step = f"vim.api.nvim_exec2([[let g:l = range(100000)\nfor i in range(5000)\n{change}\nendfor]], {{}}) return true"
        want, got = (
            min(_work_meter.lua_work(b, editor_env(b, home), "", step)[0] for _ in range(2)) for b in (oracle_path(), Path(rvim))
        )
        if got > COST_LIMIT * want:
            print(f"FAIL: {change}: {got / want:.2f}x the work of nvim")
            failed = 1
    return failed


def run(binary: str, scratch: Path, script: str) -> list[str]:
    scratch.mkdir()
    (scratch / "home").mkdir()
    (scratch / "s.vim").write_text(PRELUDE + script + END)
    env = editor_env(binary, scratch / "home", OUT=str(scratch / "out"))
    command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.vim"]
    done = subprocess.run(command, env=env, cwd=scratch, capture_output=True, text=True, timeout=120)
    if not (scratch / "out").exists():
        raise SystemExit(f"{binary}: no result, exit {done.returncode}\n{done.stderr[-2000:]}")
    return (scratch / "out").read_text(errors="replace").replace(str(scratch.resolve()), "$DIR").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve())
    failed = 0
    total = 0
    with tempfile.TemporaryDirectory() as directory:
        for name, script, least in (("walks", SCRIPT, 3450), ("changes", CHANGES, 2200), ("callbacks", CALLBACKS, 1950)):
            want = run(str(oracle_path()), Path(directory) / f"nvim-{name}", script)
            got = run(rvim, Path(directory) / f"rvim-{name}", script)
            different = [(a, b) for a, b in zip(want, got) if a != b]
            for a, b in different[:: max(1, len(different) // 12)]:
                at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
                start = max(0, at - 30)
                print(f"{a[:60]} ..\n  nvim: {a[start : at + 60]}\n  rvim: {b[start : at + 60]}")
            if different or len(want) != len(got) or len(want) < least:
                print(f"FAIL: {name}: {len(different)} of {len(want)} differ ({len(got)} from rvim)")
                failed = 1
            total += len(want)
        got = run(rvim, Path(directory) / "rvim-only", ONLY_RVIM)
        want = ONLY_RVIM_WANT.split("\n")
        if got != want:
            print("FAIL: rvim only:", *(f"  want {a}\n  got  {b}" for a, b in zip(want, got) if a != b), len(got), sep="\n")
            failed = 1
        failed |= costs(rvim, directory)
    if not failed:
        print(f"PASS: {total + len(want)} list walks and changes agree")
    return failed


if __name__ == "__main__":
    raise SystemExit(main())
