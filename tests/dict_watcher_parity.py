#!/usr/bin/env python3
"""Watchers of dictionaries, against nvim 0.12.6: which are called, in what order, and with what.

Callbacks that add and remove watchers, their own too; dictionaries that go away with their watchers;
the scopes; and every way to change an item. Callbacks that lock what is walked through. See dict_typed_reads_parity.py for how a case runs.
usage: dict_watcher_parity.py [binary]
"""

from dict_typed_reads_parity import compare

SETUP = """let g:log = []
func! Log(tag, d, key, change) abort
call add(g:log, [a:tag, a:key, copy(a:change)])
endfunc
func! Tag(tag) abort
return function('Log', [a:tag])
endfunc
func! A(d, key, change) abort
call add(g:log, ['A', a:key, copy(a:change), len(a:d)])
endfunc
func! B(d, key, change) abort
call add(g:log, ['B', a:key, copy(a:change), len(a:d)])
endfunc
func! Out(d, key, change) abort
call add(g:log, ['Out', a:key])
call dictwatcherdel(a:d, '*', 'Out')
endfunc
func! OutB(d, key, change) abort
call add(g:log, ['OutB', a:key])
call dictwatcherdel(a:d, '*', 'B')
endfunc
func! More(d, key, change) abort
call add(g:log, ['More', a:key])
call dictwatcheradd(a:d, '*', 'B')
endfunc
func! Nest(d, key, change) abort
call add(g:log, ['Nest', a:key])
if a:key !=# 'inner'
let a:d.inner = get(a:d, 'inner', 0) + 1
endif
endfunc
func! Throw(d, key, change) abort
call add(g:log, ['Throw', a:key])
throw 'from the watcher'
endfunc
func! With(watchers, ...) abort
let d = {'one': 1, 'two': 2}
for W in a:watchers
call dictwatcheradd(d, type(W) == v:t_list ? W[0] : '*', type(W) == v:t_list ? W[1] : W)
endfor
for step in a:000
try
execute step
catch
call add(g:log, v:exception)
endtry
endfor
return [g:log, d]
endfunc
func! Gone(count) abort
for i in range(a:count)
let d = {'x': i}
for j in range(i % 5)
call dictwatcheradd(d, 'x' .. j, j % 2 ? 'A' : Tag(j))
endfor
if i % 3 == 0
let d.me = d
endif
unlet d
endfor
call garbagecollect(1)
sleep 1m
return g:log
endfunc
func! Scope(name, value) abort
let dict = eval(a:name)
call dictwatcheradd(dict, 'watch*', 'A')
execute 'let' a:name .. 'watch_me = a:value'
execute 'let' a:name .. 'watch_me = 2'
execute 'unlet' a:name .. 'watch_me'
execute 'let' a:name .. 'other = 1'
call dictwatcherdel(dict, 'watch*', 'A')
execute 'let' a:name .. 'watch_me = 3'
return map(copy(g:log), {_, l -> l[:2]})
endfunc
func! Inside(result) abort
execute g:inside
return a:result
endfunc
func! Locks(way, first, inside) abort
let g:src = {'a': 1, 'b': 2, 'c': 3}
let g:dst = {'a': 0}
let g:list = [3, 1, 2]
let g:inside = a:inside
execute a:first
call dictwatcheradd(g:dst, '*', {-> Inside(0)})
try
let result = eval(a:way)
catch
let result = v:exception
endtry
let state = [result, g:src, g:dst, g:list, islocked('g:src'), islocked('g:dst'), islocked('g:list'), islocked('g:src.a'), islocked('g:list[0]')]
for change in ['let g:src.new = 1', 'let g:dst.new = 1', 'call add(g:list, 1)']
try
execute change
call add(state, 'changed')
catch
call add(state, v:exception)
endtry
endfor
let state = string(state)
unlockvar! g:src g:dst g:list
return state
endfunc
"""

LOCKING_WAYS = [
    "extend(g:dst, g:src)", "extend(g:dst, g:src, \"keep\")", "extend(g:dst, g:src, \"error\")", "extendnew(g:dst, g:src)",
    *(f"{name}(g:{of}, {{k, v -> Inside(v)}})" for name in ("map", "mapnew", "filter", "foreach") for of in ("src", "list")),
    "sort(g:list, {a, b -> Inside(a - b)})", "uniq(g:list, {a, b -> Inside(a - b)})", "reduce(g:list, {a, b -> Inside(a + b)})",
    "indexof(g:list, {k, v -> Inside(v == 2)})",
]
LOCKS = ["", *(f"{verb} {depth} g:src g:dst g:list" for verb in ("lockvar", "unlockvar") for depth in (1, 2)), "lockvar 1 g:src", "lockvar 1 g:dst"]

CASES = [(call, "{}", SETUP) for call in [
    # The lock that a callback sets or takes away while the container is walked through (#862).
    *(f"Locks('{way}', '{first}', '{inside}')" for way in LOCKING_WAYS for first in ("", "lockvar 1 g:src", "lockvar 1 g:list") for inside in LOCKS),
    "With(['A'], 'let d.new = 1', 'let d.new = 2', 'unlet d.new', 'let d.one += 5', 'let d.one = 6')",
    "With(['A', 'B', 'A'], 'let d.new = 1', 'call dictwatcherdel(d, \"*\", \"A\")', 'let d.new = 2', 'call dictwatcherdel(d, \"*\", \"A\")', 'let d.new = 3', 'call dictwatcherdel(d, \"*\", \"A\")')",
    "With([['o*', 'A'], ['one', 'B'], ['tw', 'A'], ['', 'B'], ['*o', 'A']], 'let d.one = 3', 'let d.two = 3', 'let d[\"*o\"] = 1', 'let d[\"\"] = 1')",
    "With(['Out', 'A'], 'let d.new = 1', 'let d.new = 2')",
    "With(['A', 'Out', 'B'], 'let d.new = 1', 'let d.new = 2', 'call dictwatcherdel(d, \"*\", \"Out\")')",
    "With(['OutB', 'B', 'A'], 'let d.new = 1', 'let d.new = 2')",
    "With(['B', 'OutB', 'A'], 'let d.new = 1', 'let d.new = 2')",
    "With(['More'], 'let d.new = 1', 'let d.new = 2')",
    "With(['More', 'A'], 'let d.new = 1')",
    "With(['Nest', 'A'], 'let d.new = 1', 'let d.inner = 5')",
    "With(['A', 'Nest', 'Nest'], 'let d.new = 1')",
    "With(['Throw', 'A'], 'let d.new = 1', 'let d.two = 1')",
    "With([Tag(1), Tag(2)], 'let d.new = [1]', 'call add(d.new, 2)', 'let d.new += [3]', 'call remove(d, \"new\")')",
    "With(['A'], 'call extend(d, {\"one\": 5, \"six\": 6})', 'call extend(d, {\"one\": 7}, \"keep\")', 'call filter(d, \"v:key != \\\"two\\\"\")', 'call map(d, \"v:val . 1\")')",
    "With(['A'], 'let [d.one, d.two] = [8, 9]', 'let d.l = [1, 2]', 'let d.l[0] = 3', 'lockvar d.one | let d.one = 1', 'for d.one in [1, 2] | endfor')",
    "With(['A'], 'call dictwatcheradd(d, \"*\", \"\")', 'call dictwatcheradd([], \"*\", \"A\")', 'call dictwatcheradd(d, [], \"A\")', 'call dictwatcheradd(d, \"*\", 3)')",
    "With(['A'], 'call dictwatcherdel(d, \"*\", \"B\")', 'call dictwatcherdel(d, \"\", \"A\")', 'call dictwatcherdel(d, \"*\", {-> 1})', 'let d.one = 2')",
    "With(['A', 'B'], 'let e = copy(d) | let e.one = 9', 'let e = deepcopy(d) | let e.two = 9', 'let d.end = 1')",
    "Gone(40)", "[Gone(200), With(['A'], 'let d.x = 1')]",
    *(f"Scope('{scope}:', {value})" for scope in "gbwtl" for value in ("1", "'text'")),
    "Scope('s:', 1)", "[Scope('l:', 1), Scope('l:', 5), Scope('b:', 1)]",
    "[dictwatcheradd(b:, 'changedtick', Tag('t')), setline(1, 'x'), setline(1, 'y'), len(g:log), g:log[0][:1]]",
    "[dictwatcheradd(b:, '*', 'A'), execute('new | let b:x = 1 | call dictwatcheradd(b:, \"*\", \"B\") | let b:y = 1 | bwipe!'), len(g:log), execute('let b:z = 1'), g:log[-1][:2]]",
    "[dictwatcheradd(g:, 'lua_*', 'A'), luaeval('(function() vim.g.lua_x = 1; vim.g.lua_x = {2}; vim.g.lua_x = nil; return 1 end)()'), map(g:log, 'v:val[:2]')]",
    "[dictwatcheradd(g:, 'api_*', 'A'), nvim_set_var('api_x', 1), nvim_set_var('api_x', 2), nvim_del_var('api_x'), map(g:log, 'v:val[:2]')]",
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
