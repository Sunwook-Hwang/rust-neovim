#!/usr/bin/env python3
"""The variables of a function call when its frame served another call before, against nvim 0.12.6.

rvim keeps the frames of calls that are over. No call may see what another one left: recursion, closures
and dictionaries that keep `a:` or `l:`, functions that are deleted or replaced while they run, exceptions
through several calls and garbage collection inside a call. See dict_typed_reads_parity.py for how a case
runs.
usage: call_frame_parity.py [binary]
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from dict_typed_reads_parity import ORACLE, ROOT, compare

FRAMES = """func! All(...) abort
return a:
endfunc
func! Some(x, y = a:x * 2, ...) abort
let l:own = a:
let l:more = a:000
return [keys(a:), a:000, a:y, len(l:), exists('l:left')]
endfunc
func! Leave(x) abort
let l:left = a:x
lockvar! a:
lockvar a:000
throw 'out'
endfunc
func! Down(n, ...) abort
return a:n ? [keys(a:), copy(a:000), Down(a:n - 1, a:n, 'x'), a:n, a:0] : All(a:n, a:000)
endfunc
func! Make(x, ...) abort
let l:y = a:0
return [{z -> [a:x, l:y, z, keys(a:), a:000]}, a:000, a:]
endfunc
func! Lines() range abort
call add(g:r, [a:firstline, a:lastline])
return [a:firstline, a:lastline, a:0, a:000, g:r]
endfunc
func! Bad(x = no_such_variable, ...) abort
return keys(a:)
endfunc
func! Catch(call) abort
try
return eval(a:call)
catch
return v:exception
endtry
endfunc
func! Many() abort
for i in range(60)
let l:['v' .. i] = i
endfor
unlet l:v3 l:v40
return len(l:)
endfunc
func! Few(...) abort
let l:zebra = 1
let l:yak = 2
let l:ant = 3
unlet l:yak
return [keys(l:), get(l:, 'v5', 'none'), a:]
endfunc
func! Counter() abort
let l:count = 0
func! Up(by = 1) closure abort
let l:count += a:by
return [l:count, keys(l:), keys(a:)]
endfunc
return funcref('Up')
endfunc
func! Keep(x, ...) abort
let l:own = a:x
let g:kept_a = a:
let g:kept_l = l:
return a:0
endfunc
func! Collect(x, ...) abort
let l:me = [a:x]
call add(l:me, l:me)
call garbagecollect(1)
sleep 1m
return [a:x, a:000, len(l:me), keys(l:), keys(a:)]
endfunc
func! Cycle(x) abort
let l:me = l:
let l:args = a:
return {-> [a:x, keys(l:), keys(a:)]}
endfunc
func! Gone(x, ...) abort
let l:y = a:x
try
delfunc Gone
catch
let g:after = v:exception
endtry
return [a:x, l:y, a:000, keys(a:), Few(1)]
endfunc
func! New(x, ...) abort
let l:y = a:x
try
execute "func! New(z) abort\\nreturn ['new', a:z, keys(a:)]\\nendfunc"
catch
let g:after = v:exception
endtry
return ['old', a:x, l:y, a:000, keys(a:)]
endfunc
func! Deep(n, ...) abort
let l:here = a:n
if a:n == 0
throw 'from below'
endif
try
call Deep(a:n - 1, a:n)
finally
call add(g:r, [a:n, l:here, a:000, keys(a:), keys(l:)])
endtry
endfunc
func! Half(n) abort
try
return a:n ? Half(a:n - 1) : no_such_function()
catch /E117/
call add(g:r, [a:n, keys(a:)])
throw 'again ' .. a:n
endtry
endfunc
func! Later(x, ...) abort
let l:y = a:x
defer Note(a:x, l:y)
call Few(1, 2)
return a:000
endfunc
func! Note(...) abort
call add(g:r, a:)
endfunc
func! Watch(x) abort
let g:seen = []
call dictwatcheradd(l:, '*', {d, k, v -> add(g:seen, k)})
let l:one = a:x
return g:seen
endfunc
func! Obj() dict abort
return [keys(self), keys(l:), keys(a:)]
endfunc
let g:o = {}
func! g:o.drop(x, ...) dict abort
let l:y = a:x
unlet g:o.drop
call garbagecollect(1)
sleep 1m
return [a:x, l:y, a:000, keys(a:), sort(keys(self)), Few(1)]
endfunc
func! g:o.swap(x, ...) dict abort
let l:y = a:x
let g:o.swap = {z -> ['new', z, a:x, keys(a:)]}
return ['old', a:x, l:y, a:000, keys(a:), g:o.swap(5), Few(1)]
endfunc
func! Rest(x, ...) abort
let g:rest = a:000
return len(a:000)
endfunc
func! Given(x, y = 'why' .. a:x, z = [a:y]) abort
return {-> [a:x, a:y, a:z, keys(a:)]}
endfunc
func! Outer(x) abort
let l:o = a:x
func! Middle(y) closure abort
let l:m = l:o + a:y
let l:o += 10
return {z -> [a:x, l:o, a:y, l:m, z, {-> [l:o, l:m, z, a:x]}()]}
endfunc
return Middle(a:x * 2)
endfunc
func! Finally(x) abort
let l:y = 'y' .. a:x
try
return [l:y]
finally
if a:x == 1
return
elseif a:x == 2
return 'last ' .. l:y
elseif a:x == 3
call Few(1)
elseif a:x == 4
throw 'gone'
endif
endtry
endfunc
func! Hold(x, ...) abort
execute a:1
call garbagecollect(1)
sleep 1m
return [a:x, a:000[1:], get(a:, 2, 'none')]
endfunc
func! Hide(x, ...) abort
let g:v = 'g' .. repeat('n', 40)
let g:v = [a:x]
let g:C = {-> [a:x, a:000]}
return a:x
endfunc
func! Change(x, ...) abort
call add(a:x, len(a:x))
call extend(a:000[0], {'more': a:000})
return [a:x, len(a:1), a:1.more is a:000]
endfunc
func! Pair(k, v) abort
call add(g:pairs, a:)
return [a:k, a:v, v:key, v:val]
endfunc
func! Nested(k, v) abort
let l:in = map([a:k .. 'x', 'y'], {k, v -> [k, v, a:k, v:val, v:key]})
return [l:in, a:k, a:v, v:key, v:val]
endfunc
let g:Self = {x -> [execute('let g:Self = {y -> [y, "new"]}'), x, g:Self(x + 1), Few(x)]}
let g:n = range(20)
let g:r = []
let g:pairs = []
"""

CASES = [(call, "{}", FRAMES) for call in [
    "[All(1, 2), All(3), All()]", "[All(), Some(1), All(2), Some(1, 2, 3), Some(4)]", "[call('All', g:n), All(1), call('Some', g:n), Some(1)]",
    "[Catch('Leave(1)'), Some(1), Catch('Leave(2)'), All(3)]", "[Down(3), All(1)]", "[Down(12), Down(1), Some(1, 2, 3)]",
    "map([Make(1), Make(2, 3), Make(4, 5, 6)], {_, m -> [m[0](7), m[1], m[2]]})", "[map(range(5), 'Make(v:val, v:val)[0](v:val)'), All(8)]",
    "[Lines(), All(), append(0, ['a', 'b', 'c']), execute('1,3call Lines()'), All(1), Lines()]", "[Catch('Bad()'), Catch('Bad(1)'), Catch('Bad(1, 2)'), Catch('Some()')]",
    "[Catch('Some(1, no_such_variable)'), Some(1), All(1)]", "[call({-> keys(l:)}, [1]), All(1), call({x, ... -> [x, a:000]}, [1, 2]), Some(1)]",
    "[map([3, 1, 2], 'Some(v:val)'), sort([3, 1, 2], {a, b -> Some(a - b)[2]})]", "[All(All(All(1))), Some(Some(1)[2])]",
    "[execute('let g:a = All(1, 2) | let g:b = All(3) | call garbagecollect(1)'), g:a, g:b, All(4)]",
    "[Many(), Few(1), Many(), Few(), Few(1, 2, 3)]",
    "[Many(), map(range(12), 'Few(v:val)'), Many(), Few(9)]",
    "[Counter()(), Few(1), Up(5), All(2), Up(), Up(1)]",
    "[map([Counter(), Counter()], 'v:val(2)'), Some(1), Up(3)]",
    "[Keep(1, 2), g:kept_a, g:kept_l, Some(3), All(4), g:kept_a, g:kept_l, Keep(5), g:kept_a, g:kept_l]",
    "[Keep(1, 2), execute('call garbagecollect(1) | sleep 1m | unlet g:kept_a'), Few(1), g:kept_l, execute('unlet g:kept_l'), All(1), Keep(7, 8, 9), g:kept_a]",
    "[Collect(1), Collect(2, 3), Some(1), Collect(4, 5, 6)]",
    "[map([1, 2, 3], 'Cycle(v:val)()'), execute('call garbagecollect(1) | sleep 1m'), All(1), Few(2)]",
    "[Gone(1, 2), g:after, exists('*Gone'), All(1), Some(2)]",
    "[New(1, 2), get(g:, 'after', ''), Catch('New(3)'), All(1)]",
    "[Catch('Deep(6)'), g:r, All(1), Some(2), Few(3)]",
    "[Catch('Half(4)'), g:r, All(1), Some(2), Few(3)]",
    "[Catch('Deep(12)'), Catch('Deep(12)'), len(g:r), g:r[-1], Down(9)]",
    "[Later(1, 2), g:r, All(3)]",
    "[g:o.drop(1, 2), has_key(g:o, 'drop'), All(1), Some(2)]",
    "[g:o.swap(1, 2), g:o.swap(3), All(1), g:o.swap(4), Some(2)]",
    "[g:Self(1), g:Self(5), All(1)]",
    "[Watch(1), Few(2), Watch(3), Few(4), g:seen]",
    "[call('Obj', [], {'k': 1}), All(1), call('Obj', [], {'j': 1, 'i': 2}), Few(1)]",
    "[Rest(1, 'a', 'b'), All(5, 6), g:rest, Rest(2, 'c'), g:rest, execute('unlet g:rest'), Rest(3), g:rest, Some(1, 2, 3)]",
    "[Rest(1, [1], [2]), execute('let g:old = g:rest | call add(g:old[0], g:old) | unlet g:rest | call garbagecollect(1)'), All(1), len(g:old), g:old[1]]",
    "[Given(1)(), Given(2, 'b')(), Given(3, 'b', 'c')(), All(1), Given(4)()]",
    "map([Outer(1), Outer(2), Outer(3)], {_, F -> [F(7), F(8)]}) + [All(1), Middle(1)(2), Outer(4)(1)]",
    "[map([1, 2, 3, 5], 'Finally(v:val)'), Catch('Finally(4)'), Few(1), Finally(3)]",
    "[{-> execute('return 3')}(), {-> [execute('return [1]'), 'x']}(), All(1), {-> execute('return \"text\"') .. 'y'}()]",
    "[len(map(range(300), {i -> Make(i, i)})), map(range(100), {i -> Cycle(i)})[70](), All(1)]",
    "[Catch('Some(1, 2, no_such_variable)'), Catch('All(1)(2)'), Few(1), Down(2)]",
    # The place that an argument came from gets another value, or goes, while the call shows it.
    "[Hold(g:n, 'let g:n = 0'), g:n, All(1)]",
    "[execute('let g:v = {\"k\": [\"text\", 1.5]}'), Hold(g:v.k, 'unlet g:v.k'), g:v, Hold(g:v, 'unlet g:v', g:v), exists('g:v')]",
    "[execute('let g:v = repeat(\"long \", 30)'), Hold(g:v, 'let g:v = 1', g:v .. 'er'), Hold(g:v, 'unlet g:v', 0z0102), All(1)]",
    "[execute('let g:v = [[1], \"let g:v = []\", {}, 0z01]'), call('Hold', g:v), g:v, Some(1)]",
    "[execute('let g:v = [[1], \"call remove(g:v, 0, -1)\", {\"a\": 1}]'), call('Hold', g:v), g:v, Some(1)]",
    "[execute('let g:v = [function(\"All\", [1]), \"let g:v[0] = 0\", {-> 3}]'), call('Hold', g:v)[0](2), g:v[0], Some(1)]",
    "[execute('let g:v = \"first\"'), g:v->Hide(g:v, [g:v]), g:v, g:C(), All(1), execute('unlet g:v'), g:C()]",
    "[Hold(['only here'], 'let g:x = 1', {'and': 'here'}), Hold('only ' .. 'here', 'let g:x = 1', 'and ' .. 'here'), All(1)]",
    "[Change([1], {}), Change([[]], {'a': 1})[0], All(1)]",
    "[sort([3, 1, 2], {a, b -> Hold(a - b, 'let g:x = 1')[0]}), All(1)]",
    # A function that is given v:key and v:val.
    "[map(['a', 'b'], function('Pair')), map({'k': [1]}, function('Pair')), map(0z0102, {k, v -> Pair(k, v)[1] + 1}), map(g:pairs, {_, a -> [a.k, a.v]})]",
    "[mapnew(['long ' .. repeat('text', 20)], function('Pair')), execute('call garbagecollect(1) | sleep 1m'), g:pairs[0].v, All(1)]",
    "[map(['a', 'b'], function('Nested')), map({'a': 1}, function('Nested')), All(1)]",
    "[filter([1, 'x', []], {k, v -> type(Pair(k, v)[2]) == type(0)}), len(g:pairs), g:pairs[1].v, g:pairs[2].v, exists('v:key')]",
    "[execute('let g:v = [[1], [2], [3]]'), Catch('map(g:v, {k, v -> [execute(\"let g:v[k] = 0\"), v]})'), g:v]",
    "[map([1, 2], function('All')), map(['x'], function('All', ['bound'])), Catch('map([1], function(\"Obj\"))'), All(1)]",
    "[map('añb', {i, c -> [i, c]->string()}), mapnew('xyz', {i, c -> Pair(i, c)[1] .. c .. v:val}), len(g:pairs), All(1)]",
    "[Catch('map([1, 2], {k, v -> Leave(v)})'), Catch('filter([1], {k, v -> no_such})'), All(1), Some(2)]",
]]

# A function cannot be deleted while the frames of two of its calls are kept: something has their `a:`,
# `a:000`, `l:` or a closure, or had it and no garbage collection came since. A collection in a case
# above would free the list of the cases, so this is a script of its own.
KEPT = r"""let v:testing = 1
let g:out = []
func Try(name)
  try
    exe 'delfunction ' .. a:name
    call add(g:out, a:name .. ': deleted')
  catch
    call add(g:out, a:name .. ': ' .. v:exception)
  endtry
endfunc
func Rest(...)
  return a:000
endfunc
func Args(x, ...)
  return a:
endfunc
func Locals(x)
  let l:y = a:x
  return l:
endfunc
func Self()
  let l:me = l:
endfunc
func ArgsInLocals(...)
  let l:me = [a:, a:000]
endfunc
func Lambda(x)
  return {-> a:x}
endfunc
func LambdaPlain(x)
  return {-> 1}
endfunc
func LambdaLocal()
  let l:q = 3
  return {-> l:q}
endfunc
func LambdaAndArgs(...)
  return [{-> a:0}, a:000]
endfunc
func Nothing(...)
  return copy(a:000)
endfunc
func Raise(...)
  let g:held = a:000
  throw 'x'
endfunc
let r = {}
let more = [Rest(1), Args(1), Locals(1), Lambda(1), LambdaPlain(1), LambdaLocal(), LambdaAndArgs(1)]
call Self()
call ArgsInLocals([1])
call Nothing(1)
let g:held2 = []
try | call Raise([8]) | catch | endtry
let g:held2 = g:held
let r.Rest = Rest(1, [2])
let r.Args = Args([1], 2)
let r.Locals = Locals([1])
call Self()
call ArgsInLocals([1])
let r.Lambda = Lambda([4])
let r.LambdaPlain = LambdaPlain([4])
let r.LambdaLocal = LambdaLocal()
let r.LambdaAndArgs = LambdaAndArgs(5)
call Nothing(1)
try | call Raise([7]) | catch | endtry
let names = ['Rest', 'Args', 'Locals', 'Self', 'ArgsInLocals', 'Lambda', 'LambdaPlain', 'LambdaLocal', 'LambdaAndArgs', 'Nothing', 'Raise']
call add(g:out, '-- held')
for n in names | call Try(n) | endfor
call add(g:out, string([r.Rest, r.Args.x, r.Args['000'], r.Locals.y, g:held]))
call add(g:out, '-- collected while held')
call test_garbagecollect_now()
for n in names | if exists('*' .. n) | call Try(n) | endif | endfor
call add(g:out, string([r.Rest, r.Args.x, r.Args['000'], r.Locals.y, g:held, r.Lambda(), r.LambdaLocal()]))
let r.LambdaAndArgs = r.LambdaAndArgs[1]
let more[-1] = more[-1][1]
call add(g:out, '-- the closure went, its a:000 is held')
call Try('LambdaAndArgs')
let r = {}
unlet g:held g:held2 more
call add(g:out, '-- not held, not collected')
for n in names | if exists('*' .. n) | call Try(n) | endif | endfor
call add(g:out, '-- collected')
call test_garbagecollect_now()
for n in names | if exists('*' .. n) | call Try(n) | endif | endfor
call writefile(g:out, $RESULT)
qa!
"""


def kept(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="call-frame-") as home:
        result = Path(home) / "result"
        (Path(home) / "kept.vim").write_text(KEPT)
        argv = [str(binary), "--clean", "-u", "NONE", "--headless", "-i", "NONE", "-n", "-S", "kept.vim"]
        env = editor_env(binary, home) | {"RESULT": str(result)}
        done = subprocess.run(argv, env=env, cwd=home, capture_output=True, text=True, timeout=60)
        return [f"exit {done.returncode}", done.stderr, *(result.read_text().splitlines() if result.exists() else [])]


def compare_kept() -> int:
    want, got = kept(ORACLE), kept(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve())
    if want == got and len(want) > 40:
        print(f"PASS ({len(want)} lines about kept calls)")
        return 0
    print("FAIL (kept calls)", *(f"nvim: {w}\nrvim: {g}" for w, g in zip(want, got) if w != g), len(want), len(got), sep="\n")
    return 1


if __name__ == "__main__":
    raise SystemExit(compare(CASES) | compare_kept())
