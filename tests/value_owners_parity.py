#!/usr/bin/env python3
"""Who has a value, as a script sees it, as in nvim 0.12.6: copies, locks, cycles, deep nesting and Lua.

A text is counted, a container is changed while it is read, and a Lua function lends its texts to the call that it
makes. usage: value_owners_parity.py [binary]
"""

import sys

from _same_answers import DEFAULT, _answers, compare

HEAD = r"""
func Note(...)
  call add(g:o, substitute(join(map(copy(a:000), {_, v -> string(v)}), ' | '), '0x\x\+', 'P', 'g'))
endfunc
func Try(lines)
  call add(g:o, join(a:lines, ' | '))
  try
    call writefile(a:lines, 'case.vim')
    source case.vim
  catch
    call add(g:o, substitute(v:exception, '0x\x\+', 'P', 'g'))
  endtry
endfunc
func Id(...)
  return a:0 == 1 ? a:1 : a:000
endfunc
func Keep(x, ...)
  let g:kept = [a:, a:000, a:x]
  return islocked('a:x')
endfunc
func Change(x)
  call add(a:x, 9)
  let g:kept = a:x
  return a:x
endfunc
func Fail(...)
  throw 'no ' .. string(a:000)
endfunc
func Default(a, b = a:a .. 'b', c = [a:a, a:b])
  return [a:, a:c]
endfunc
"""

SHORT, LONG = "a text of 29 bytes, not more..", "a text that is longer than the thirty bytes beside a count"
VALUES = ["0", "-7", "1.5", "''", "'x'", f"'{SHORT}'", f"'{LONG}'", "v:true", "v:null", "[]", "{}", "0z", "0z0102", "[1, [2, 'c']]", "{'a': {'b': [1]}}", "function('len')", "function('Id', [1])", "function('Id', [1], {'d': 1})", "{x -> x}", "v:_null_list", "v:_null_dict", "v:_null_string", "v:_null_blob"]  # fmt: skip

LUA = [
    ["lua V = {nil, 1, -2.5, 'x', '%s', 'a\\0b', true, vim.NIL, {}, vim.empty_dict(), {1, {2}}, {a = {b = 'c'}}}" % LONG]
    + [f"call Note(luaeval('vim.fn.{name}(V[_A])', {at}))" for name in ("Id", "string", "type") for at in range(2, 13)],
    ["call Note(luaeval('vim.fn.Id(\"a\", \"%s\", {\"b\"}, 1, \"\")'))" % LONG],
    ["call Note(luaeval('vim.fn.Keep(\"%s\", \"y\", {1})'), g:kept)" % LONG, "lua collectgarbage()", "call Note(g:kept)"],
    ["call Note(luaeval('{pcall(vim.fn.Fail, \"a\", \"%s\", {1})}')[0])" % LONG],
    ["call Note(luaeval('{pcall(vim.fn.len, 1)}')[0], luaeval('{pcall(vim.fn.strlen, \"%s\", 2)}')[0])" % LONG],
    ["call Note(luaeval('vim.fn.Default(\"%s\")')[1])" % LONG, "call Note(luaeval('vim.fn.Default(\"a\", \"b\")')[1])"],
    ["call Note(luaeval('vim.call(\"Id\", \"%s\", 2)'))" % LONG, "call Note(luaeval('vim.fn.call(\"Id\", {\"q\", {1}})'))"],
    ["call Note(luaeval('vim.fn.Id(vim.fn.function(\"len\"))([[1]])'))"],
    ["call Note(luaeval('vim.fn.Id(function(x) return x .. \"%s\" end)')('q'))" % LONG],
    ["let g:f = luaeval('function(...) return {...} end')", "call Note(g:f(1, '%s', [2]), call(g:f, ['a']))" % LONG],
    ["call Note(map(['%s', 'b'], luaeval('function(k, v) return v .. k end')))" % LONG],
    ["let g:l = [1]", "lua local l = vim.g.l; l[2] = '%s'; vim.g.l = l" % LONG, "call Note(g:l)"],
    ["let g:d = {'k': '%s'}" % LONG, "lua local a = vim.g.d.k; vim.g.d = {k = 1}; vim.g.r = a", "call Note(g:r, g:d)"],
    ["lua vim.g.t = '%s'; local t = vim.g.t; vim.g.t = nil; vim.g.u = t" % LONG, "call Note(g:u, exists('g:t'))"],
    ["lua vim.b.t = {1, '%s'}; vim.w.t = vim.b.t; vim.t.t = vim.w.t; vim.b.t = nil" % LONG, "call Note(w:t, t:t, exists('b:t'))"],
    ["call Note(nvim_eval('[\"%s\", {\"a\": 1}]'), nvim_call_function('Id', ['%s', [1]]))" % (LONG, LONG)],
]

LISTS = [
    # The lock of a blob is one of its variable.
    ["let q = 0z01", "lockvar q", "let p = q", "let l = [q]", "call Note(islocked('q'), islocked('p'), islocked('l[0]'))"],
    # An empty container that comes to the place of a null one: only a List takes the lock of the place away.
    *[
        [f"let l = [v:_null_{kind}, 1]", "lockvar 3 l", f"silent! unlet l[0][{key}]", "call Note(islocked('l[0]'), l)", "let l[0] = 5"]
        for kind, key in (("list", 0), ("dict", "'a'"), ("blob", 0))
    ],
    # A sum of two Numbers wraps, has no lock and leaves its operands.
    ["let [a, b] = [v:numbermax, v:numbermin]", "lockvar a", "let s = a + 1", "let s -= 1", "call Note(s is a, a + 1, b - 1, a - b, b + b, -a - a - 3, a . 1 + 1)"],
    # A name that is no name is no `v:lua`.
    ["call Note(string(v:lua), v:lua is v:lua, type(v:lua))", "let F = function('len')", "call Note(F is v:lua, F([1]))"],
    # One level has the next one twice: its end is no recursion.
    ["let l = []", "for i in range(300000)", "  let l = [l, l]", "endfor", "let l = 0", "call Note('gone')"],
    ["let l = []", "for i in range(300000)", "  let d = {'x': l}", "  let l = [d, d]", "endfor", "unlet d", "let l = 0", "call Note('gone')"],
    ["let l = [1, 2, 3]", "for x in l | call Note(x) | if x == 1 | call remove(l, 0) | call add(l, 4) | endif | endfor", "call Note(l)"],
    ["let l = [1, 2, 3]", "let k = l", "call extend(l, l)", "call extend(l, l, 1)", "call Note(l, k is l)"],
    ["let l = range(5)", "let l[1:2] = l[2:4][:1]", "let l[3:] = copy(l)", "call Note(l)"],
    ["let l = [3, 1, 2]", "call Note(sort(copy(l), {a, b -> [add(l, a), a - b][1]}), len(l) > 3)"],
    ["let l = ['b', 'a']", "call Note(join(l, '-'), string(l + l), l + [l], repeat([l], 2), reverse(l), l)"],
    ["let l = [[1]]", "let c = copy(l)", "let d = deepcopy(l)", "call add(l[0], 2)", "call Note(l, c, d)"],
    ["let l = [1]", "call add(l, l)", "call Note(l, len(l[1][1]), l[1] is l)", "let d = deepcopy(l)", "call Note(d[1] is d)"],
    ["let l = [1]", "call add(l, l)", "echo join(l)", "call Note(string(l))"],
    ["let l = [1]", "call add(l, l)", "call json_encode(l)"],
    ["let l = [1]", "call add(l, l)", "let d = {'l': l}", "call add(l, d)", "unlet l d", "call test_garbagecollect_now()", "call Note(1)"],
    ["let l = [1]", "for i in range(20000) | let l = [l] | endfor", "let c = l", "unlet l", "unlet c", "call Note(1)"],
    ["let d = {}", "for i in range(20000) | let d = {'d': d} | endfor", "let d = 0", "call Note(d)"],
    ["let l = [1]", "for i in range(120) | let l = [l] | endfor", "lockvar 101 l", "call Note(1)"],
    ["let l = [1, [2]]", "lockvar 1 l", "let l[1][0] = 3", "call Note(l, islocked('l'), islocked('l[0]'), islocked('l[1][0]'))", "let l[0] = 1"],
    ["let l = [1, [2]]", "lockvar l", "call Note(islocked('l[1]'))", "let k = l[1]", "unlockvar l", "call add(k, 3)", "call Note(l)"],
    ["let l = [1, 2]", "lockvar l[0]", "call Note(islocked('l[0]'), islocked('l'))", "let l[1] = 3", "call map(l, 'v:val + 1')"],
    ["let d = {'a': 1, 'b': [1]}", "lockvar d.a", "let d.b += [2]", "call Note(d)", "let d.a = 2"],
    ["let d = {'a': 1}", "lockvar 1 d", "let d.a = 2", "call Note(d)", "let d.b = 1"],
    ["let l = [1, 2]", "lockvar 2 l", "let l += [3]"],
    ["let s = 'a'", "lockvar s", "let s .= 'b'"],
    ["const c = [1, '%s']" % LONG, "call Note(islocked('c'), islocked('c[1]'))", "let c[1] .= 'x'"],
    ["let t = '%s'" % LONG, "let u = t", "let t .= '!'", "let l = [t, u]", "let l[0] .= '?'", "call Note(t, u, l)"],
    ["let d = {'t': 'x'}", "let e = d", "let d.t .= '%s'" % LONG, "let d['n'] = d.t", "call Note(d, e.n)"],
    ["let l = [1, 2]", "call Note(Change(l), g:kept is l)", "call Note(Keep(l), g:kept)", "call add(g:kept[2], 5)", "call Note(l)"],
    ["call Note(Keep(1, '%s'))" % LONG, "let g:kept[1][0] = 2", "call Note(g:kept)"],
    ["call Note(Keep('a', 2))", "let g:kept[0].x = 'b'", "call Note(g:kept)", "let g:kept[0].y = 1"],
    ["call Note(Default('a'), Default('%s', 1))" % LONG],
    ["let b = 0z0102", "let c = b", "let b[0] = 9", "let d = copy(b)", "let b += 0z05", "call Note(b, c, d)", "for x in b | call remove(b, 0) | call Note(x) | endfor"],
    ["let d = {'a': 1, 'b': 2}", "for [k, v] in items(d) | let d[k .. k] = v | call remove(d, k) | endfor", "call Note(d)"],
    ["let F = function('Id', ['%s'])" % LONG, "let G = function(F, [2])", "call Note(F(), G(3), get(G, 'args'), F == G, F is F)"],
    ["let d = {'n': 1}", "func d.f() dict", "return self", "endfunc", "let F = d.f", "let d.n = 2", "call Note(F().n)", "unlet d", "call Note(F().n)"],
    ["call Note(map({'a': 1}, {k, v -> [k, v, l:]})['a'][:1], filter({'a': 1, 'b': 2}, 'v:key == \"b\"'))"],
    ["call Note(map([1, 2], 'map([3, 4], \"v:key .. v:val\") + [v:key, v:val]'))"],
    ["call Note(reduce(['%s', 'b'], {a, v -> a .. v}), reduce([], {a, v -> a}, [1]))" % LONG],
    ["let l = ['a', 'b']", "call Note(map(l, {i, v -> i == 0 ? [add(l, 'c'), v][1] : v .. i}))"],
    ["call Note(type(printf('%p', {})))", "let l = []", "call Note(id(l) ==# id(l), printf('%p', l) ==# printf('%p', l))"],
]


# nvim adds to the list for as long as there is memory: it walks what it adds.
ALONE = """
let l = range(5)
let l[3:] = l
call add(g:o, string(l))
"""


def cases() -> list[list[str]]:
    each = []
    for value in VALUES:
        each.append([
            f"let g:v = {value}",
            "let g:w = g:v",
            "let l = [g:v, g:v]",
            "let d = {'v': g:v}",
            "unlet g:v",
            "let r = [g:w ==# l[1], g:w is d.v, type(d.v), empty(l[0])]",
            "unlet g:w",
            "call Note(r, l, d, Id(l[0]), call('Id', [l[1], 2]), deepcopy(d))",
            "let l[0] = 5",
            "call Note(l, d)",
        ])  # fmt: skip
        each.append([f"let g:v = {value}", "call Note(luaeval('vim.fn.Id(vim.g.v)'), luaeval('vim.fn.Id(_A)', g:v))"])
        each.append([f"let g:v = {value}", "lockvar g:v", "call Note(islocked('g:v'))", "let g:v = 1"])
        each.append([f"let l = [{value}]", "let l[0] .= 'b'", "call Note(l)"])
        each.append([f"let x = {value}", "let x += 1", "call Note(x)"])
    return each + LUA + LISTS


def main() -> int:
    quote = lambda text: "'" + text.replace("'", "''") + "'"
    alone = _answers(sys.argv[1] if len(sys.argv) > 1 else DEFAULT, ALONE, 1, 20)
    if alone != ["run 0: exit 0, said ''", "[0, 1, 2, 0, 1, 2, 0, 1]"]:
        print(f"FAIL: a list that goes into a range of itself gives {alone}")
        return 1
    return compare(sys.argv, HEAD + "\n".join(f"call Try([{', '.join(map(quote, case))}])" for case in cases()), seconds=20)


if __name__ == "__main__":
    sys.exit(main())
