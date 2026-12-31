#!/usr/bin/env python3
"""Functions with bound arguments and a dictionary, against nvim 0.12.6.

What function(), funcref(), get(), call(), :defer, lambdas and methods make of a partial, and what is
left of its parts when the last reference to it goes. See dict_typed_reads_parity.py for how a case
runs.
usage: partials_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from dict_typed_reads_parity import ROOT, compare

SETUP = """func! Sum(...) abort
return [a:000, a:0]
endfunc
func! Self(...) dict
return [get(self, 'n', 'none'), a:000]
endfunc
func! Fixed(a, b = 2, ...)
return [a:a, a:b, a:000]
endfunc
let g:o = {'n': 1, 'f': function('Self'), 'g': function('Self', ['x'])}
"""
MADE = ["function('Sum')", "function('Sum', [])", "function('Sum', [1, [2], {'a': 3}])", "function('Self', g:o)",
        "function('Self', ['a'], g:o)", "function(function('Self', ['a'], g:o), ['b'])", "function(function('Self', g:o), {'n': 7})",
        "funcref('Sum')", "funcref('Sum', [1])", "funcref('Self', [1], g:o)", "function(funcref('Fixed', [1]), [2])", "g:o.f", "g:o.g",
        "{x -> x}", "function({x, y -> [x, y]}, [1])", "function('len')", "function('add', [[1]])", "function(function('len'), g:o)",
        "function('Fixed', range(3))", "function('Sum', range(18))", "function(function('Sum', range(9)), range(9))"]
ASKED = ("[get(g:P, 'name') =~ 'lambda' ? 'lambda' : get(g:P, 'name'), type(get(g:P, 'func')), get(g:P, 'dict'), get(g:P, 'args'), "
         "get(g:P, 'arity'), get(g:P, 'none', 'default'), type(g:P)]")
CASES = [(call, "{}", SETUP + "let g:P = " + made) for made in MADE for call in (
    ASKED, "call(g:P, [8, 9])", "g:P(8)", "substitute(string(g:P), '<lambda>\\d*', 'L', 'g')",
    "[g:P == copy(g:P), g:P is copy(g:P), g:P == function('Sum', [1]), g:P == " + made + ", g:P is " + made + "]")]
CASES += [(call, "{}", SETUP + setup) for call, setup in [
    ("function('Sum', 5)", ""), ("function('Sum', [1], 5)", ""), ("function('Sum', {}, [1])", ""),
    ("function('Sum', v:_null_list)", ""), ("function('Sum', v:_null_dict)", ""), ("function('Self', [1], v:_null_dict)", ""),
    ("function('NoSuch', [1])", ""), ("funcref('NoSuch')", ""), ("function('', [1])", ""), ("function('Sum', range(21))", ""),
    ("function(v:_null_partial, [1])", ""), ("get(v:_null_partial, 'name', 4)", ""), ("call(v:_null_partial, [])", ""),
    ("v:_null_partial == v:_null_partial", ""), ("call('Self', [1], {'n': 3})", ""), ("call(g:o.g, [1], {'n': 3})", ""),
    ("reduce([1, 2], function('Fixed', ['a']), 0)", ""), ("map([1, 2], function('Sum', ['a']))", ""),
    ("sort([3, 1, 2], function({o, a, b -> o * (a - b)}, [-1]))", ""), ("filter([1, 2, 3], function({n, i, v -> v > n}, [1]))", ""),
    ("[g:q.f(), g:q.g(5), g:q is g:o]", "let g:q = copy(g:o)\nlet g:q.n = 2"),
    ("[g:F(), g:G(1)]", "let g:F = g:o.f\nlet g:G = g:o.g\nunlet g:o\ncall garbagecollect()"),
    ("[g:q.f(), g:q.g(), g:q.h()]", "let g:q = {'n': 5, 'f': g:o.f, 'g': function('Self', {'n': 6}), 'h': function('Self', [1])}"),
    # Parts that refer to the partial, or are the last to refer to something else.
    ("len(g:l)", "let g:l = []\ncall add(g:l, function('Sum', [g:l]))\nlet g:l = [1]\ncall garbagecollect()"),
    ("[string(g:l[0])[:20], len(g:l)]", "let g:l = []\ncall add(g:l, function('Sum', [g:l]))\ncall garbagecollect()"),
    ("g:o.n", "let g:o.me = function('Self', [g:o], g:o)\ncall garbagecollect()\nlet g:o = {'n': 8}\ncall garbagecollect()"),
    ("g:x", "let g:x = [1]\nlet g:P = function('Sum', [g:x, [g:x]])\nunlet g:P"),
    ("exists('*g:P')", "let g:P = function('Sum', [function('Sum', [function('Sum', [1])])])\nlet g:P = 0"),
    ("g:P()", "let g:P = function({a -> a}, [[1, {'b': [2]}]])\ncall garbagecollect()"),
    ("g:P()", "let g:P = 1\nfor i in range(300)\nlet g:P = function('Sum', [g:P])\nendfor\nlet g:P = function('Sum')"),
    ("[g:n, g:C()]", "let g:n = 0\nfunc! Count()\nlet n = 0\nreturn {-> extend(l:, {'n': n + 1}).n}\nendfunc\nlet g:C = Count()\ncall g:C()"),
    ("g:seen", "let g:seen = []\nfunc! D()\ndefer add(g:seen, 1)\nlet F = function('add', [g:seen])\ndefer F(2)\nendfunc\ncall D()"),
    ("g:seen", "let g:seen = []\nfunc! D()\nlet F = function('Self', g:o)\ndefer F(2)\nendfunc\ntry\ncall D()\ncatch\nlet g:seen += [v:exception]\nendtry"),
    ("g:seen", "let g:seen = []\ncall timer_start(0, function({l, id -> add(l, id > 0)}, [g:seen]))\nsleep 30m\ncall garbagecollect()"),
    ("[json_encode([1])->len(), msgpackdump([function('Sum', [1])])]", ""), ("json_encode(function('Sum', [1]))", ""),
    ("deepcopy(g:P)()", "let g:P = function('Sum', [[1]])"), ("luaeval('_A[1](5)', [function('Sum', [1])])", ""),
    ("luaeval('_A.f(5)', {'f': function('Self', [1], g:o)})", ""), ("[v:lua.type(1), string(v:lua)]", ""), ("call(v:lua.string.rep, ['a', 3])", ""),
    ("[function(g:o.f) == g:o.f, function(g:o.f, [1]) == g:o.f, get(function(g:o.f), 'dict') is g:o]", ""),
    ("g:o.k.f()", "let g:o.k = {'n': 'k', 'f': g:o.f}"), ("[islocked('g:P'), g:P()]", "let g:P = function('Sum', [[1]])\nlockvar 5 g:P\nunlockvar g:P"),
    ("v:lua.foo(1 2) .. 'x'", ""), ("1->v:lua.foo(2 3)", ""), ("len(1 2)", ""), ("g:o.f(1 2)", ""), ("v:lua.type(" + "1, " * 20 + "1)", ""),
    # The function that runs, its variable or its arguments go while the call is under way.
    ("[g:P(1), exists('g:P')]", "func! Gone(...)\nunlet g:P\ncall garbagecollect()\nreturn a:000\nendfunc\nlet g:P = function('Gone', [[7]])"),
    ("[g:d.f(), g:d]", "let g:d = {'n': [1]}\nfunc g:d.f() dict\nlet g:d = 0\nreturn self.n\nendfunc"),
    ("[1]->g:P(2)", "let g:P = function('Sum', ['b', 'c'])"),
    ("1->g:P()", "let g:P = function('Sum', range(20))"), ("[3]->{l, x -> l + [x]}(4)", ""), ("'ab'->g:P()", "let g:P = function('len')"),
    ("g:P(1)", "func! Old(...)\nreturn 'old'\nendfunc\nlet g:P = funcref('Old')\nfunc! Old(...)\nreturn 'new'\nendfunc"),
    ("g:P(1)", "func! Dead(...)\nreturn 1\nendfunc\nlet g:P = funcref('Dead')\ndelfunc Dead"),
    ("[g:G('Sum')(1), call('g:Sum', [2]), call('s:None', []), call('<SID>None', [])]", "let g:G = {n -> function(n)}"),
    ("call(repeat('s:Long', 1) .. repeat('x', 60), [])", ""), ("call('Sum', range(21))", ""), ("call('nosuch#name', [1])", ""),
    ("call('NoSuch', [])", "func! Make()\nfunc! g:NoSuch()\nreturn 5\nendfunc\nendfunc\nau FuncUndefined NoSuch call Make()"),
    ("g:made", "let g:made = []\nau FuncUndefined Late* let g:made += [expand('<amatch>')]\ncall call('g:LateName', [1])"),
    ("[Fin(), g:seen]", "let g:seen = []\nfunc! Fin()\ndefer NoSuchDeferred()\ndefer add(g:seen, 2)\ntry\nreturn add(g:seen, 0)->len()\nfinally\ncall add(g:seen, 1)\nendtry\nendfunc"),
    ("sort([3, 1, 2], g:o.cmp, g:o)", "func g:o.cmp(a, b) dict\nreturn (a:a - a:b) * self.n\nendfunc"),
    ("[g:r, line('.')]", "call setline(1, range(5))\nlet g:r = []\nfunc! Each() range\nlet g:r += [[a:firstline, a:lastline]]\nendfunc\nfunc! Line(x)\nlet g:r += [line('.'), a:x]\nendfunc\n2,4call Each()\n2,3call Line(line('.'))"),
]]

# A call that fails before the function runs leaves a value without a kind. What the uses of it say.
FAILED = SETUP + """let g:Q = function(function('Sum', range(20)), range(5))
func! Ret()
return call(g:Q, [])
endfunc
func! Arg(...)
return a:0
endfunc
func! Use(command)
let [l, d, n] = [[1, 2], {'a': 1}, 1]
redir => m
silent! exe a:command
redir END
return [split(m, '\\n', 1), len(l), len(d), type(n)]
endfunc
"""
USES = [
    "call %s", "echo %s", "echon %s 1", "echomsg %s", "let n = Ret()", "echo Ret()", "call add(l, %s)", "let l += [%s]", "let l[0] = %s", "let d.x = %s",
    "let d.x = [%s] | echo d.x", "let [n, l] = [%s, 1]", "for i in %s | endfor", "for i in [%s] | let n = i | endfor", "let n += %s", "let n .= %s", "exe %s",
    "if %s | endif", "while %s | break | endwhile", "throw %s", "echo %s ?? 3", "echo {-> %s}()", "echo Arg(%s)", "echo Arg([%s])",
    "echo map([1, 2], {-> %s})", "let l = map([1, 2], {-> %s}) | echo l", "let l = mapnew([1, 2], g:Q) | echo l", "let l = extend(l, [%s])",
    "call insert(l, %s)", 'call extend(d, {"q": %s})', "let l = repeat([%s], 3)", "let l = [%s] + [1]", "let l = [%s, [%s], [2]] | unlet l | let l = []",
    'let l = {"a": [%s], "b": [[%s]]} | let l = 1', "let d.y = copy([%s])", 'let d.y = deepcopy({"a": [%s]})', "let l = reverse([%s, 1])",
    "let l = sort([%s, 1])", "let l = uniq([%s, %s])", "echo [%s] == [%s]", "echo index([%s], 1)", "echo json_encode([1, %s])", "echo msgpackdump([%s])",
    'echo string({"a": %s})', 'echo join([1, %s], "-")', "echo flatten([%s, [1]])", "let g:z = %s | echo g:z | let n = g:z | unlet g:z", "let $ZZ = %s",
    "let @a = %s", "let &tw = %s", 'echo luaeval("_A", %s)', 'echo luaeval("_A", [%s])', 'echo type(luaeval("vim.fn.call(vim.g.Q, {})"))',
    'echo get({"a": %s}, "a")', "echo get([%s], 0)", "echo max([%s])", 'echo call("Arg", [%s])', "call timer_start(0, g:Q) | sleep 20m",
    'echo function("Arg", [%s])()', 'echo function("Arg", [%s])', "lockvar l | let l = %s", 'echo items({"a": %s})', 'echo values({"a": %s})', "defer Arg(%s)",
    'echo printf("%s", %s)', "return %s", 'call setbufvar(1, "x", %s) | echo b:x', 'call setreg("a", %s)', 'call writefile([%s], "/dev/null")',
    "echo reduce([1, 2], g:Q)", "echo reduce([1, 2], g:Q, 0)", "echo indexof([1], g:Q)", "echo foreach([1], g:Q)", "let l = foreach([1], g:Q)",
    'echo eval("%s")', "echo garbagecollect()", "eval %s", "let v:errmsg = %s", "let v:oldfiles = [%s]",
    "call assert_equal(1, %s) | echo v:errors | let v:errors = []", "call setline(1, %s)", "call append(0, [%s])", "call setqflist([%s])",
    'call setqflist([{"text": "a", "user_data": %s}]) | echo getqflist()',
]
# Where a value is looked at, copied, taken along or released. nvim ends with a signal when a locked list or a watched item
# had it, or an operator like += changes it in its place.
USES += [
    "echo reduce([%s, 1], {a, b -> 7})", "echo reduce([1, %s], {a, b -> 7}, 0)", "echo reduce([1], {a, b -> 7}, %s)", "echo indexof([1, %s], {i, v -> 0})",
    "let l = sort([%s, 1], {a, b -> 0})", "let l = uniq([%s, 1], {a, b -> 1})", "let l = uniq([1, %s, 2], {a, b -> 0})", "echo filter([%s, 1], {i, v -> 0})",
    'echo filter([%s, 1], "0")', 'echo map([%s, 1], "0")', 'echo map({"a": %s}, "0")', 'echo filter({"a": %s}, {k, v -> 0})', 'echo mapnew({"a": %s}, "1")',
    'echo foreach([%s], "let n = 3")', 'echo foreach({"a": %s}, "let n = 3")', "for [a, b] in [[%s, 1]] | let n = a | endfor", "let [n; l] = [1, %s]",
    "let [n; l] = [1, %s, %s]", "let l[0:0] = [%s]", "let l[0:1] = [%s, 3]", "let l[0:0] += [%s]", "let l = [%s, 1][0:0]", "let n = [%s, 1][0]",
    "echo [%s, 1][1]", 'let n = {"a": %s}.a', 'let n = {"a": %s}["a"]', 'echo {"a": %s, "b": 2}.b', "let l = [%s] | let n = l[0]",
    "let l = [%s] | let l[0] = 1", "let l = [%s] | call remove(l, 0)", "let l = [%s, 1] | call remove(l, 0, 1)",
    'let d = {"a": %s} | call remove(d, "a")', 'let d = {"a": %s} | let d.a = 1', 'let d = {"a": %s} | unlet d.a', "let l = [%s, 1] | unlet l[0]",
    "echo index([1, %s], 1)", "echo index([%s], 1, 0, 1)", "echo count([%s, 1], 1)", 'echo count({"a": %s}, 1)', 'echo has_key({"a": %s}, "a")',
    "echo len([%s])", "echo empty([%s])", "echo empty(%s)", "echo type([%s][0])", "echo type(%s)", "echo max([1, %s])", 'echo min({"a": %s})',
    "echo flatten([[%s], 1])", "echo flattennew([[%s], 1])", "let l = extendnew([1], [%s])", 'let d = extendnew({}, {"a": %s})',
    'call extend(d, {"a": %s}, "keep")', 'call extend(d, {"q": 1}, %s)', "let l = [[1, 2], [%s]] | echo l[1][0]", 'let l = items({"a": %s})[0]',
    "let l = keys({'a': %s})", 'echo setline(1, ["a", %s])', 'echo append(0, ["a", %s])', 'echo setbufline("%", 1, [%s])', 'call setreg("a", ["b", %s])',
    'call setreg("a", {"regcontents": [%s]})', 'echo system(["echo", %s])', 'echo systemlist("cat", [%s])', 'echo writefile(["a", %s], "/dev/null")',
    "echo cursor([%s, 1])", 'echo setpos(".", [0, %s, 1, 0])', 'echo matchfuzzy([%s, "ab"], "a")', 'echo matchfuzzy([{"t": %s}], "a", {"key": "t"})',
    "echo setmatches([%s])", "echo setqflist([1, %s])", 'echo setqflist([], "r", {"title": %s})', 'echo setqflist([], "r", {"context": %s})',
    'echo setqflist([], "r", {"items": [%s]})', "echo sign_placelist([%s])", "echo sign_define([%s])", 'echo settagstack(1, {"items": [%s]})',
    "echo join([%s])", 'echo join([%s, %s], ",")', "echo str2list(%s)", "echo list2str([97, %s])", 'echo nvim_call_function("len", [[%s]])',
    'echo nvim_set_var("zz", [%s])', "echo nvim_buf_set_lines(0, 0, -1, 0, [%s])", 'let g:zz = [%s] | echo nvim_get_var("zz")',
    'let g:zz = %s | echo get(g:, "zz", 4)', 'let g:zz = {"a": %s} | echo getbufvar(1, "zz", 4)', 'let b:zz = %s | echo getbufvar(1, "zz", 4)',
    "let b:zz = %s | echo b:zz | unlet b:zz", "let b:zz = [%s] | let b:zz[0] = 1 | unlet b:zz",
    'let d = {} | call dictwatcheradd(d, "*", {d, k, c -> 0}) | let d.a = %s | unlet d.a',
    'let d = {"a": %s} | call dictwatcheradd(d, "*", {d, k, c -> 0}) | call extend(d, {"a": 1})', "let l = copy([%s, 1]) | let n = l[0]",
    "echo deepcopy([[%s]])", "let l = [%s] | echo l == l | echo l is l", "let l = [1] * %s", "let l = [%s] + [%s]", "let l = slice([%s, 1], 0, 1)",
    "let l = [1, %s] | let l = l[1:]", "echo tabpagebuflist(%s)", 'echo digraph_setlist([[%s, "a"]])', "echo digraph_setlist([%s])",
    'echo luaeval("_A[1]", [%s])', "lua vim.g.zz = {vim.g.Q}", "echo execute([%s])", 'echo execute(["echo 1", %s])', "echo call({... -> a:0}, [%s, %s])",
    "echo call({a -> a}, [%s])", "echo {a -> 1}(%s)", "let F = function({a, b -> 1}, [%s]) | echo F(2)", 'let l = get(function("Arg", [%s]), "args")',
    'let d.F = function("Arg", [%s], d) | let n = d.F()', 'echo substitute("a", "a", {m -> %s}, "")', "call timer_start(0, {t -> %s}) | sleep 20m",
    "let l = sort([3, 1], {a, b -> %s})", "let l = uniq([3, 1], {a, b -> %s})", "echo filter([1, 2], {i, v -> %s})", "echo tempname(%s)",
    "let l = [%s] | for i in l | let l[0] = 1 | endfor", "let l = [[%s]] | for i in l | let n = i[0] | endfor", 'let l = split("a b")->add(%s)',
    "echo string([[%s], [%s]])", "let l = [%s] | let g:zz = l | unlet g:zz | echo len(l)", 'echo nvim_call_function("len", [[1, %s]])',
    'let g:zz = {"a": 1, "b": [%s]} | echo nvim_get_var("zz")', 'let g:zz = [1, [2, %s], 3] | echo nvim_get_var("zz")',
]
# As an argument, in the data for the API, Lua, msgpack and a job, and as an operand.
USES += """\
echo rpcnotify(0, "x", %s)
echo rpcnotify(0, "x", [%s])
echo rpcrequest(99, "x", [%s])
echo rpcnotify(99, "x", {"a": %s})
echo msgpackdump([[1, %s]])
echo msgpackdump([{"a": %s}])
echo msgpackdump([1, %s, 2])
echo msgpackdump([1, %s], "B")
echo msgpackdump(%s)
echo json_encode({"a": %s})
echo json_encode(%s)
echo json_encode([[%s], 1])
echo string(%s)
echo string([1, [%s], 2])
echo writefile(%s, "/dev/null")
echo writefile([1, %s, "a"], "/dev/null", "b")
echo setreg("a", %s, "c")
echo setreg("a", "b", %s)
echo setreg("a", {"regcontents": "a", "regtype": %s})
echo setreg("a", [[%s]])
echo setreg(%s, "a")
echo timer_start(0, %s)
echo timer_start(%s, {t -> 1})
echo timer_start(0, {t -> 1}, {"repeat": %s})
echo timer_start(0, {t -> 1}, %s)
echo jobstart(%s)
echo jobstart([%s])
echo jobstart(["true", %s])
echo chansend(99, [%s])
echo chansend(99, %s)
echo nvim_exec_autocmds("User", {"pattern": "x", "data": %s})
echo nvim_exec_autocmds("User", {"pattern": %s})
echo nvim_echo([[%s]], 0, {})
echo nvim_echo([["a", %s]], 0, {})
echo nvim_buf_set_text(0, 0, 0, 0, 0, [%s])
echo nvim_buf_set_lines(0, 0, -1, 0, ["a", %s])
echo nvim_call_function("string", [%s])
echo nvim_call_function("string", [[1, %s]])
echo nvim_call_function("string", [{"a": 1, "b": %s}])
echo nvim_set_var("zz", {"a": 1, "b": %s}) | echo g:zz
echo nvim_set_var("zz", [1, [2, %s]]) | echo g:zz
echo nvim_set_option_value("tw", %s, {})
echo nvim_set_keymap("n", "x", "y", {"silent": %s})
echo nvim_create_namespace(%s)
echo nvim_buf_set_extmark(0, 1, 0, 0, {"end_col": %s})
echo nvim_eval(%s)
echo nvim_command(%s)
echo nvim_input(%s)
echo nvim_put([%s], "c", 1, 1)
echo nvim_exec_lua("return ...", [%s])
echo nvim_exec_lua("return ...", [1, %s, 2])
echo nvim_exec_lua("return {...}", [{"a": %s}])
echo luaeval("vim.inspect(_A)", %s)
echo luaeval("vim.inspect(_A)", [1, %s, 2])
echo luaeval("vim.inspect(_A)", {"a": %s})
echo v:lua.vim.inspect(%s)
echo v:lua.vim.inspect([%s])
let g:zz = [%s] | echo luaeval("vim.inspect(vim.g.zz)") | unlet g:zz
let g:zz = %s | echo luaeval("vim.inspect(vim.g.zz)") | unlet g:zz
let g:zz = [%s] | lua vim.g.zz = vim.g.zz
let g:zz = {"a": %s} | echo luaeval("vim.fn.len(vim.g.zz)") | unlet g:zz
echo luaeval("vim.fn.string(_A)", [%s])
echo sort([2, 1], "n", %s)
echo sort([2, 1], %s)
echo uniq([2, 1], %s)
echo map([1], %s)
echo filter([1], %s)
echo filter({"a": 1}, %s)
echo map("ab", %s)
echo reduce("ab", {a, b -> %s})
echo call(%s, [])
echo call("len", %s)
echo call("len", [[1]], %s)
echo function(%s)
echo function("len", %s)
echo function("Arg", [], %s)
echo printf("%d", %s)
echo printf("%f", %s)
echo printf("%*d", %s, 1)
echo printf("%S", [%s])
echo dictwatcheradd({}, "*", %s)
echo dictwatcheradd({}, %s, {a -> 1})
echo dictwatcheradd(%s, "*", {a -> 1})
echo setloclist(0, [], "r", {"title": %s})
echo setqflist([], " ", {"lines": [%s]})
echo setqflist([], " ", {"lines": %s})
echo setqflist([], " ", {"items": %s})
echo setqflist([], " ", {"idx": %s})
echo setqflist([], " ", {"quickfixtextfunc": %s})
echo setqflist([{"lnum": %s, "bufnr": 1}])
echo setqflist([{"text": %s, "bufnr": 1}])
echo setqflist([{"text": "a", "bufnr": %s}])
echo setqflist([], "r", %s)
echo getqflist(%s)
echo settagstack(1, {"items": [{"tagname": %s, "from": [0, 1, 1, 0]}]})
echo settagstack(1, {"curidx": %s})
echo matchadd("Error", "a", %s)
echo matchadd("Error", "a", 10, -1, {"window": %s})
echo matchaddpos("Error", [%s])
echo matchaddpos("Error", [[1, %s]])
echo searchcount({"pattern": %s})
echo searchcount({"pos": [1, %s, 0]})
echo complete(1, [%s])
echo sign_place(0, "", "x", 1, {"lnum": %s})
echo sign_define("x", {"text": %s})
echo sign_define([{"name": %s}])
echo sign_unplace("*", {"id": %s})
echo winrestview({"lnum": %s})
echo setcharsearch({"char": %s})
echo getregion([0, 1, 1, 0], [0, 1, 1, %s])
echo getregion([0, 1, 1, 0], [0, 1, 1, 0], {"type": %s})
echo mapset("n", 0, {"lhs": "x", "rhs": %s})
echo mapset({"lhs": "x", "rhs": "y", "mode": %s})
echo prompt_setcallback(1, %s)
echo ctxset({"regs": %s})
echo setcellwidths([%s])
echo setcellwidths([[0x1000, 0x1001, %s]])
echo cursor(1, %s)
echo win_splitmove(1, 2, {"vertical": %s})
echo json_decode([%s])
echo msgpackparse([%s])
echo readfile("/dev/null", "", %s)
echo search("a", "n", 0, 0, {-> %s})
echo searchpair("a", "", "b", "n", {-> %s})
echo substitute("ab", "a", %s, "")
echo substitute(%s, "a", "b", "")
echo assert_true(%s) | echo v:errors | let v:errors = []
echo assert_equal([%s], [1]) | echo v:errors | let v:errors = []
echo assert_match("a", %s) | echo v:errors | let v:errors = []
echo assert_inrange(1, 2, %s) | echo v:errors | let v:errors = []
let l = [1] | let l[%s] = 2
let l = [1, 2] | let l[0:%s] = [2]
let d = {%s: 1}
let d[%s] = 2
echo l[%s]
echo l[%s:]
echo d[%s]
echo "abc"[%s]
echo %s . "a"
echo %s .. "a"
echo 1 + %s
echo -%s
echo !%s
echo %s == 1
echo %s is 1
echo %s =~ "a"
echo %s && 1
echo %s ? 1 : 2
echo %s->len()
echo {x -> x}(%s)
echo [1, 2]->index(%s)
let &tw = %s
let &sw += %s
let @a .= %s
let v:statusmsg = %s
let v:count = %s
execute "echo 1" %s
echohl %s
let [a, b] = %s
unlet d[%s]
lockvar 1 l[%s]""".splitlines()
USES += ["echo id(%s)", "echo copy(%s)", "echo deepcopy(%s, 1)", "echo [copy(%s)]", "let x = deepcopy(%s) | echo type(x)"]
CASES += [("Use(%r)" % use.replace("%s", "call(g:Q, [])").replace("'", "\""), "{}", FAILED) for use in USES]
CASES += [("call(function('Sum', range(%d)), range(%d))" % bound, "{}", SETUP) for bound in [
    (19, 0), (19, 1), (19, 2), (20, 0), (20, 1), (20, 5), (0, 20), (0, 21)]]

# `:const` locks what the failed call left, which ends nvim with a signal; here it says what `:let` says.
KEPT = SETUP + """let g:Q = function(function('Sum', range(20)), range(5))
%s
echomsg 'after'
"""
LOCKED = [("let x = call(g:Q, [])", "const x = call(g:Q, [])"), ("let x = [call(g:Q, [])]", "const x = [call(g:Q, [])]"),
          ("let [x, y] = [call(g:Q, []), 1]", "const [x, y] = [call(g:Q, []), 1]")]


def locked_after_failed_call(binary):
    failed = 0
    with tempfile.TemporaryDirectory() as directory:
        script = Path(directory) / "kept.vim"
        for pair in LOCKED:
            said = []
            for command in pair:
                script.write_text(KEPT % command)
                run = subprocess.run([binary, "--clean", "--headless", "-S", script, "+qa!"], capture_output=True, text=True,
                                     timeout=60, env=editor_env(directory))
                said.append((run.returncode, run.stderr))
            if said[0] != said[1] or said[1][0] or "E118" not in said[1][1] or "after" not in said[1][1]:
                failed = 1
                print("FAIL", pair[1], said)
    return failed


if __name__ == "__main__":
    BINARY = str(Path(sys.argv[1] if len(sys.argv) > 1 else os.environ.get("RVIM", ROOT / "rvim")).resolve())
    raise SystemExit(locked_after_failed_call(BINARY) or compare(CASES))
