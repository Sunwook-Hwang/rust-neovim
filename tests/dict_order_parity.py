#!/usr/bin/env python3
"""The order of the items of a dictionary, against nvim 0.12.6.

Items come in the order of the slots of nvim's hash table, which depends on the names, on what was
added and removed before, and on the sizes the table had. So random runs of adding and removing, with
sizes around every step at which the table grows or shrinks, must give the same order; also while a
walk is under way, in copies, in the scopes and for names of all lengths. See dict_typed_reads_parity.py
for how a case runs.
usage: dict_order_parity.py [binary]
"""

import random

from dict_typed_reads_parity import compare

SETUP = """func! Order(d) abort
return [join(keys(a:d)), string(a:d), json_encode(a:d), items(a:d) == map(keys(a:d), {_, k -> [k, a:d[k]]})]
endfunc
func! Run(d, steps) abort
let r = []
for [name, on] in a:steps
if on | let a:d[name] = len(a:d) | else | call remove(a:d, name) | endif
if len(r) == 0 || len(a:d) % 5 == 0 | call add(r, join(keys(a:d))) | endif
endfor
return r + [Order(a:d), Order(copy(a:d)), Order(deepcopy(a:d)), Order(extend({}, a:d)), Order(filter(copy(a:d), 'v:val % 3'))]
endfunc
func! Grow(n, drop) abort
let d = {}
for i in range(a:n) | let d['k' .. i] = i | endfor
let r = [join(keys(d))]
for i in range(0, a:n - 1, a:drop) | call remove(d, 'k' .. i) | endfor
let r += [join(keys(d))]
for i in range(a:n, a:n + 6) | let d['k' .. i] = i | endfor
return r + [Order(d)]
endfunc
func! Walk(n, change) abort
let d = {}
for i in range(a:n) | let d['w' .. i] = i | endfor
let seen = []
call map(d, a:change)
return [Order(d), join(sort(keys(d)))]
endfunc
func! Names(...) abort
let l:zebra = 1
let l:yak = 2
return [keys(l:), keys(a:), a:]
endfunc
func! Named(one, two = 5, ...) abort
let three = 3
unlet three
let four = 4
return [keys(l:), keys(a:), string(a:)]
endfunc
"""

def steps(chance: random.Random, count: int, keep: float) -> str:
    there: list[str] = []
    out = []
    for _ in range(count):
        if there and chance.random() > keep:
            name = there.pop(chance.randrange(len(there)))
            out.append([name, 0])
        else:
            letters = "abcdefghijklmnopqrstuvwxyz_0123456789"
            name = "".join(chance.choice(letters) for _ in range(chance.choice([1, 2, 3, 5, 8, 20, 21, 22, 23, 40])))
            if name in there:
                continue
            there.append(name)
            out.append([name, 1])
    return str(out)


CHANCE = random.Random(28)
CASES = [(f"Run({{}}, {steps(CHANCE, count, keep)})", "{}", SETUP) for count in (5, 14, 15, 16, 17, 30, 44, 60, 90, 180, 300)
         for keep in (1.0, 0.8, 0.6, 0.5)]
# The table grows at 15, 43 and 171 items, and with 1000 the step is another one.
CASES += [(f"Grow({n}, {drop})", "{}", SETUP) for n in (1, 13, 14, 15, 16, 42, 43, 44, 170, 171, 172, 683, 684, 1000, 1001, 1500, 2731)
          for drop in (1, 2, 3, 100)]
CASES += [(f"Walk({n}, {change})", "{}", SETUP) for n in (3, 14, 15, 43) for change in (
    "{k, v -> v % 2 ? v : string(remove(d, k))}", "{k, v -> extend(d, {k .. 'x': v}) is d}", "{k, v -> len(extend(d, {'y' .. v: 1}))}")]
CASES += [(call, "{}", SETUP + setup) for call, setup in [
    ("Names()", ""), ("Names(1)", ""), ("Names(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20)", ""),
    ("Named(1)", ""), ("Named(1, 2)", ""), ("Named(1, 2, 3, 4)", ""), ("call({-> [keys(l:), keys(a:)]}, [1, 2])", ""),
    ("call({x, y -> [keys(l:), keys(a:), x, y]}, [1, 2])", ""), ("call({firstline -> [keys(l:), firstline]}, [1])", ""),
    ("call({self -> [keys(l:), self]}, [1], {'o': 1})", ""), ("call({'f': {x -> [keys(l:), self.f is 1]}}.f, [1], {'f': 1})", ""),
    ("keys(v:)", ""), ("[map([1], {-> has_key(v:, 'val')}), has_key(v:, 'val')]", ""), ("map([1], 'join(keys(v:))')", ""),
    ("filter([1], 'has_key(v:, \"key\") && v:val == get(v:, \"val\")')", ""),
    ("[keys(b:), b:]", "let b:x = 1\nlet b:y = 2\nunlet b:x"), ("[b:changedtick is get(b:, 'changedtick'), b:changedtick - g:t]", "let g:t = b:changedtick\ncall setline(1, 'x')\nlet g:e = b:"),
    ("[g:e.changedtick - g:t, getbufvar('', 'changedtick') == g:e.changedtick]", "let g:e = b:\nlet g:t = b:changedtick\ncall setline(1, 'y')"),
    ("[g:e.changedtick > 0, keys(g:e)]", "new\nlet g:e = b:\nbwipe!"),
    ("[keys(w:), keys(t:), keys(s:)]", "let w:b = 1\nlet w:a = 1\nlet t:z = 1\nlet s:q = 1"),
    ("[islocked('b:changedtick'), islocked('v:count')]", ""), ("execute('let b:changedtick = 3')", ""), ("execute('unlet b:changedtick')", ""),
    ("remove(b:, 'changedtick')", ""), ("extend(b:, {'changedtick': 5})", ""), ("execute('unlet v:count')", ""), ("remove(v:, 'count')", ""),
    ("execute('let v:none_such = 1')", ""), ("extend(v:, {'none_such': 1})", ""), ("execute('let v:.none_such = 1')", ""),
    ("g: is g:", ""), ("[type(l:), type(a:)]", ""), ("json_encode({\"a\\x01b\": 1, '': 2, 'é': 3})", ""),
    ("luaeval('vim.tbl_count(vim.empty_dict())')", ""), ("luaeval('(function() local d = {} for i = 1, 60 do d[\"k\" .. i] = i end return d end)()')->keys()->sort()", ""),
    ("luaeval('{[\"a\\0b\"] = 1}')", ""), ("msgpackparse(msgpackdump([{'b': 1, 'a': 2}]))", ""),
]]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
