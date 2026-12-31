#!/usr/bin/env python3
"""Changes, copies and comparisons of Lists and Dictionaries, against nvim 0.12.6: values, errors,
sharing and locks, with containers that hold themselves and callbacks that change what is walked.

See dict_typed_reads_parity.py for how a case runs.
usage: list_dict_change_parity.py [binary]
"""

import re

from dict_typed_reads_parity import compare

LISTS = {
    "empty": "let l = []", "null": "let l = v:_null_list", "one": "let l = [7]",
    "numbers": "let l = [3, 1, 2, 3, 10]", "texts": "let l = ['b', 'a', 'B', '', '10', '9', \"\\u00e9\", 'b']",
    "mixed": "let l = [2, 'a', 1.5, '2', v:true, v:null, 0z01, 'A', 10, -1.0e20, 1.0e-3]",
    "nested": "let l = [[1, [2, [3]]], {'a': [4]}, [], [1, [2, [3]]]]",
    "shared": "let s = [5]\nlet l = [s, s, {'s': s}]",
    "itself": "let l = [1, 0, 2]\nlet l[1] = l", "twice": "let l = [0, 0]\nlet l[0] = {'l': l}\nlet l[1] = l[0]",
    "calls": "let l = [function('len'), function('len', [1]), function('Same'), function('len')]",
}
RANGES = ["0", "-1", "2", "9", "-9", ":", "1:", ":1", "1:2", "2:1", "-2:", "-9:9", "9:", "0:-9"]
READS = [
    *(f"let g:r = l[{at}]" for at in RANGES), *(f"let g:r = slice(l, {part})" for part in ("0", "1, 2", "1, -1", "-2", "3, 1", "9")),
    "let g:r = l + [1]", "let g:r = [1] + l", "let g:r = l + l", "let g:r = l + v:_null_list", "let g:r = v:_null_list + l",
    "let g:r = copy(l)", "let g:r = deepcopy(l)", "let g:r = deepcopy(l, 1)", "let g:r = deepcopy(l) == l",
    "let g:r = deepcopy([l, l])\nlet g:n = g:r[0] is g:r[1]", "let g:r = deepcopy([l, l], 1)\nlet g:n = g:r[0] is g:r[1]",
    "let g:r = copy(l)\nlet g:n = map(range(len(l)), 'g:r[v:val] is l[v:val]')", "let g:r = l == copy(l)", "let g:r = l ==? copy(l)",
    "let g:r = [l] == [deepcopy(l)]", "let g:r = l == []", "let g:r = [] == l", "let g:r = l == reverse(copy(l))",
    "let g:r = {'l': l} == {'l': copy(l)}", "let g:r = index(l, copy(l))", "let g:r = index(l, 'B', 0, 1)", "let g:r = count(l, 3)",
    "let g:r = l is l", "let g:r = l > []", "let g:r = l ?? 'none'", "let g:r = empty(l)", "let g:r = join(l, ',')",
    "let g:r = luaeval('_A', l)", "let g:r = luaeval('{_A, #_A}', l)", "let g:r = string(l)", "let g:r = json_encode(l)",
    "let g:r = nvim_eval('g:l')", "let g:l = l\nlet g:r = nvim_get_var('l')", "let [g:r, g:n; g:e] = l",
]
SORTS = ["''", "1", "0", "'1'", "'i'", "'n'", "'N'", "'f'", "'l'", "'x'", "2", "v:true", "1.5", "[]", "{a, b -> 0}", "{a, b -> a is b ? 0 : 1}",
         "{a, b -> 'x'}", "{a, b -> []}", "{a, b -> string(b) == string(a) ? 0 : string(b) > string(a) ? 1 : -1}", "'Same'", "'1x'", "''.'N'",
         "function('Same')", "function('Same'), {}", "'Same', []", "function('Same', [1])", "v:_null_partial", "'len'", "'nope'", "1, []"]
CHANGES = [
    "let g:r = sort(l)", "let g:r = uniq(l)", *(f"let g:r = {name}(l, {how})" for name in ("sort", "uniq") for how in SORTS),
    *(f"let g:r = flatten{new}(l{depth})" for new in ("", "new") for depth in ("", ", 0", ", 1", ", 2", ", -1", ", 'x'")),
    *(f"let l[{at}] = {to}" for at in RANGES for to in ("8", "[8]", "[8, 9]", "l", "[]", "v:_null_list", "'x'")
      # A list that is put into its own open end grows for ever, in nvim as well.
      if to != "l" or at[-1] != ":" or at == ":"),
    *(f"let l[{at}] {op}= {to}" for at in ("0", "1", "0:1", ":", "1:2", "-1", "5:") for op, to in (
        ("+", "1"), ("+", "[1]"), ("+", "[1, 2]"), (".", "'x'"), (".", "['x', 'y']"), ("*", "[2, 3]"), ("-", "l"), ("+", "l"), (".", "l"), ("+", "[l, l]")) 
      # nvim reads the freed text of the item when a list is appended to its own texts.
      if to != "l" or (at != "5:" and op != ".")),
    *(f"let l {op}= {to}" for op, to in (("+", "[1]"), ("+", "l"), ("+", "v:_null_list"), ("+", "1"), ("-", "[1]"), (".", "'x'"))),
    *(f"let g:r = extend(l, {what})" for what in ("[1, 2]", "l", "[1, 2], 0", "l, 1", "[1], -1", "[1], 9", "v:_null_list", "{}", "[l, l]")),
    *(f"let g:r = insert(l, {what})" for what in ("0", "l", "9, 1", "9, -1", "9, 99", "9, []")), "let g:r = add(l, l)", "let g:r = add(l, 0)",
    *(f"let g:r = remove(l, {what})" for what in ("0", "-1", "1, 2", "2, 1", "0, -1", "99", "[]")), "let g:r = reverse(l)",
    "let g:r = reduce(l, {a, b -> [a, b]})", "let g:r = reduce(l, {a, b -> add(a, b)}, l)",
    "let g:r = repeat(l, 2)", "lockvar l", "lockvar 0 l", "lockvar 1 l", "lockvar 3 l\nunlockvar 2 l", "lockvar! l\nunlockvar l",
    "const g:c = l",
    # What a callback does to the list under way.
    *(f"let g:r = {how}(l, {{a, b -> [{do}, {then}][1]}})" for do in (
        "garbagecollect()", "len(l) < 12 ? add(l, 0) : 0", "len(l) > 1 ? remove(l, 0) : 0", "len(l) > 0 ? remove(l, 0, -1) : 0",
        "len(l) < 12 ? insert(l, 'n') : 0", "sort(l, 'n')", "reverse(l)", "map(l, 0)")
      for how, then in (("sort", "string(a) > string(b)"), ("uniq", "string(a) != string(b)"), ("map", "a"), ("filter", "a % 2"), ("foreach", "0"), ("reduce", "b"))),
]
DICTS = {
    "empty": "let d = {}", "null": "let d = v:_null_dict", "some": "let d = {'a': 1, 'b': [1], 'c': {'d': 'x'}, '': 0, '10': 2.5}",
    "many": "let d = {}\nfor i in range(40)\nlet d['k' .. i] = i\nendfor", "itself": "let d = {'x': 1}\nlet d.d = d\nlet d.l = [d, d]",
    "shared": "let s = {'v': 0}\nlet d = {'a': s, 'b': s, 'c': [s]}", "calls": "let d = {'n': 1}\nfunction d.f(...)\nreturn self.n\nendfunction\nlet d.g = d.f",
}
DICT_LINES = [
    "let g:r = copy(d)", "let g:r = deepcopy(d) == d", "let g:r = deepcopy([d, d])\nlet g:n = g:r[0] is g:r[1]", "let g:r = deepcopy(d, 1)",
    "let g:r = deepcopy(d)\nlet g:n = map(sort(keys(d)), 'g:r[v:val] is d[v:val]')", "let g:r = [d] == [copy(d)]", "let g:r = d == {}", "let g:r = {} == d",
    "let g:r = d ==? copy(d)", "let g:r = d ?? 'none'", "let g:r = keys(d)", "let g:r = values(d)", "let g:r = items(d)",
    "let g:r = keys([])", "let g:r = values(1)", "let g:r = extend(d, {'a': 5, 'z': 6})", "let g:r = extend(d, {'a': 5}, 'keep')", "let g:r = extend(d, {'a': 5}, 'error')",
    "let g:r = extend(d, d)", "let g:r = extendnew(d, {'z': d})", "let g:r = remove(d, 'a')", "let g:r = remove(d, 'nope')", "let d.new = d",
    "let d.a += 1", "let d.b += [2]", "let d.a .= 'x'", "let d['new'] = 1", "let d[''] = 1", "let g:r = has_key(d, 'a')", "let g:r = max(d)", "let g:r = count(d, 1)",
    "let g:r = json_encode(d)", "let g:r = string(d)",
    # The item to lock can hold the dictionary that it is in.
    "let d.me = d\nlockvar! d.me", "let d.me = d\nlockvar 3 d.me\nunlockvar 2 d.me",
    "let g:r = sort(keys(luaeval('_A', d)))", "let g:d = d\nlet g:r = nvim_get_var('d')", "let F = d.f\nlet g:r = [F(), F == d.g, F is d.f]",
    *(f"let g:r = {how}(d, {{k, v -> [{do}, {then}][1]}})" for do in ("garbagecollect()", "len(d) < 60 ? extend(d, {{k .. 'n': 1}}) : 0", "has_key(d, 'a') ? remove(d, 'a') : 0",
                                                                      "remove(d, k)", "filter(d, 0)", "extend(d, {{k: 'over'}})")
      for how, then in (("map", "v"), ("filter", "k > 'b'"), ("foreach", "0"), ("mapnew", "k"))),
]
DICT_LINES = [line.replace("{{", "{").replace("}}", "}").replace("\\n", "\n") for line in DICT_LINES]
WATCHED = [
    *(f"let g:w = []\nfunction! W(d, k, v)\ncall add(g:w, [a:k, sort(keys(a:v))])\n{body}\nendfunction\ncall dictwatcheradd(d, '{pattern}', 'W')\nsilent! {do}\n"
      f"silent! call dictwatcherdel(d, '{pattern}', 'W')\nlet g:r = g:w"
      for body in ("", "silent! unlet a:d[a:k]", "silent! unlet a:d.a", "call garbagecollect()", "if len(a:d) < 50\nlet a:d[a:k .. 'w'] = 1\nendif")
      for pattern in ("*", "a", "k*") for do in ("let d.a = 5", "unlet! d.a", "call extend(d, {'a': 1, 'k1': 2, 'zz': 3})", "call map(d, '0')",
                                                 "call filter(d, 'v:key > \"b\"')", "call remove(d, 'k1')", "let d.a += 1", "call dictwatcherdel(d, 'a', 'W')")),
]
DEEP = [
    "let l = []\nfor i in range({n})\nlet l = [l]\nendfor\nlet g:r = {do}", "let l = {{}}\nfor i in range({n})\nlet l = {{'l': l, 'n': i}}\nendfor\nlet g:r = {do}",
]
DEEP_CASES = [form.format(n=n, do=do) for form in DEEP for n in (98, 99, 100, 101, 150)
              for do in ("len(string(deepcopy(l)))", "0\nlet g:c = deepcopy(l)\nlet g:r = g:c == l", "len(string(deepcopy([l, l], 1)))")]
# These leave the script in nvim instead of going to :catch.
SILENT = [*(f"let g:r = l[{at}] is l" for at in RANGES[:5]), *(f"unlet l[{at}]" for at in RANGES), "let g:r = l ? 1 : 2", "lockvar l[0]",
          "lockvar l[0:1]", "let g:r = [islocked('l'), islocked('l[0]')]", "let g:r = l + 1", "let g:r = l[[]]", "let g:r = l[1:[]]", "let g:r = l == {}",
          # The item to lock can hold the list that it is in.
          "lockvar! l[1]", "lockvar 2 l[1]\nunlockvar 1 l[1]", "lockvar! l[0:1]"]
SILENT_DICT = ["let g:r = d ? 1 : 0", "unlet d.a", "unlet d.nope", "lockvar d", "lockvar 1 d", "lockvar! d\nunlockvar 1 d", "lockvar d.a", "let g:r = d.nope",
               "let g:r = [islocked('d'), islocked('d.a')]", "let g:r = call(d.f, [], {'n': 9})", "let g:r = d.g()", "let g:r = d + d", "let g:r = d == []"]


# What nvim does not end on such a list, or ends by using up its stack.
ENDLESS = [(LISTS["itself"], "flattennew(l)"), (LISTS["itself"], "let l[:] += l"), (LISTS["twice"], "lockvar!"), (LISTS["twice"], ", 1)"),
           (DICTS["itself"], "lockvar!"), (DICTS["itself"], ", 1)")]


def tried(line: str) -> str:
    return f"try\n{line}\ncatch\nlet g:e = v:exception\nendtry\n"


START = "silent! unlockvar 1 d\nunlet! l d s g:c g:l g:d F\nfunction! Same(a, b) dict\nreturn a:a is a:b ? 0 : 1\nendfunction\nlet g:e = ''\nlet g:r = 'none'\nlet g:n = 0\n"
SEEN = "[g:e, g:n, string(g:r), string({0}), islocked('{0}'), type(g:r) == type({0}) && g:r is {0}]"


def cases(name: str, containers: dict[str, str], lines: list[str], silent: list[str]) -> list[tuple[str, str, str]]:
    seen = SEEN.replace("{0}", name)
    runs = [tried(line) for line in lines] + ["silent! " + line.replace("\n", "\nsilent! ") for line in silent]
    return [(seen, "{}", f"{START}{made}\n{run}") for made in containers.values() for run in runs
            if not any(made == of and part in run for of, part in ENDLESS)]


CASES = cases("l", LISTS, READS + CHANGES, SILENT) + cases("d", DICTS, DICT_LINES, SILENT_DICT) + cases("l", {"": ""}, DEEP_CASES, [])
CASES += [(SEEN.replace("{0}", "d"), "{}", f"{START}{made}\n{line}") for made in DICTS.values() for line in WATCHED if "null" not in made]
# The script that runs the cases has a g:d of its own.
CASES = [(re.sub(r"\bd\b", "h", seen), base, re.sub(r"\bd\b", "h", run)) for seen, base, run in CASES]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
