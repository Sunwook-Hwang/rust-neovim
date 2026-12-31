#!/usr/bin/env python3
"""An index expression that removes or replaces the container it indexes.

`let g:c[F()] = 1` finds `g:c`, then runs F(), which may `:unlet g:c`, assign another value to it,
empty it, or drop the Dictionary it is in. The generated matrix is container x what F() does x
index form x statement. While the variable or item that holds the container survives, nvim has a
defined answer and rvim must give the same one. When F() frees it, nvim reads freed memory; rvim
then has to answer with the new value of that name or with an ordinary error, and stay alive.
The same goes for `:let [a[F()], b] = list`, where F() removes the items being assigned.

Usage: lvalue_container_removed_parity.py BINARY [--seed N] [--share N]
"""

from __future__ import annotations

import argparse
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
TIMEOUT = 300
PART = 1500

PRELUDE = r"""
set nomore
let s:out = []
func Do(value)
  for command in g:do
    exe command
  endfor
  " Take the memory that was freed, so that a stale pointer finds something else there.
  let g:fill = map(range(24), '[{"x": "stale"}, "stale", 0z0102]')
  return a:value
endfunc
let g:Lam = {value -> Do(value)}
func State()
  return join(map(['c', 'p', 'keep', 'y', 'z', 'src'],
        \ {_, name -> name .. '=' .. (has_key(g:, name) ? string(g:[name]) : '-')}))
endfunc
func Reset(setup)
  silent! redir END
  for name in ['c', 'p', 'keep', 'y', 'z', 'src', 'loc', 'fill']
    if has_key(g:, name) | call remove(g:, name) | endif
  endfor
  for name in ['c', 'keep']
    if has_key(b:, name) | call remove(b:, name) | endif
  endfor
  let g:y = 'old'
  let g:z = 'old'
  exe a:setup
endfunc
func Here(statement)
  if g:local
    let c = deepcopy(g:c)
    unlet g:c
    let g:loc = l:
  endif
  let error = ''
  try
    exe a:statement
  catch
    let error = v:exception
  endtry
  return error .. (g:local ? ' c=' .. string(get(l:, 'c', 'gone')) : '')
endfunc
func Quiet(statement)
  let v:errmsg = ''
  silent! exe a:statement
  return v:errmsg
endfunc
func Case(id, local, setup, do, statement)
  call writefile([a:id], g:progress, 'S')
  let g:local = a:local
  let g:do = a:do
  call Reset(a:setup)
  let line = a:id .. ' ' .. Here(a:statement) .. ' | ' .. State()
  if !a:local
    call Reset(a:setup)
    let line ..= ' || ' .. Quiet(a:statement) .. ' | ' .. State()
  endif
  call add(s:out, substitute(line, '\n', '\\n', 'g'))
endfunc
"""


class Place(NamedTuple):
    """Where a container is, and how a function reaches it."""

    setup: str  # with {v} for the container
    path: str
    remove: str  # removes the item that holds the container
    parent: tuple[str, ...] = ()  # other commands that free that item
    local: int = 0


VALUES = {
    "list": ("[1, 2, [3]]", "1", "9"),
    "dict": ("{'a': 1, 'b': [2]}", "'b'", "'new'"),
    "blob": ("0z010203", "1", "9"),
}
PLACES = {
    "global": Place("let g:c = {v}", "g:c", "unlet! g:c"),
    "buffer": Place("let b:c = {v}", "b:c", "unlet! b:c"),
    "scope": Place("let g:c = {v}", "g:['c']", "unlet! g:c"),
    "local": Place("let g:c = {v}", "c", "call remove(g:loc, 'c')", local=1),
    "in_dict": Place("let g:p = {{'c': {v}}}", "g:p.c", "unlet! g:p.c",
                     ("unlet! g:p", "let g:p = {}", "let g:p = 0", "call filter(g:p, 0)")),
    "in_key": Place("let g:p = {{'c': {v}}}", "g:p['c']", "unlet! g:p.c", ("unlet! g:p",)),
    "in_list": Place("let g:p = [0, {v}]", "g:p[1]", "silent! call remove(g:p, 1)",
                     ("unlet! g:p", "let g:p = []", "silent! call remove(g:p, 0, -1)")),
    "deep": Place("let g:p = {{'l': [{{'c': {v}}}]}}", "g:p.l[0].c", "silent! call remove(g:p.l[0], 'c')",
                  ("unlet! g:p", "let g:p.l = []", "silent! call remove(g:p.l, 0)", "silent! unlet g:p.l")),
}
# F() may run in any of the two expressions of a range, and be called in any way.
INDEXES = ["[Do({i})]", "[{i}->Do()]", "[g:Lam({i})]", "[{{-> Do({i})}}()]", "[Do({i}):]", "[0:Do({i})]",
           "[Do({i}):Do({i})]", "[Do({i})][0]", "[Do({i})].k", "[[Do({i})][0]]", "[{i}][Do(0)]",
           "[str2nr(execute('echon Do({i})'))]"]
STATEMENTS = [
    "let {x} = 5", "let {x} = [6, 7]", "let {x} = 0z0607", "let {x} += 1", "let {x} ..= 'x'", "let {x} = function('len')",
    "const {x} = 1", "unlet {x}", "unlet! {x}", "unlet {x} g:y", "lockvar {x}", "lockvar 3 {x}", "unlockvar {x}",
    "for {x} in [1, 2] | endfor", "for [{x}, g:y] in [[1, 2], [3, 4]] | endfor", "let [{x}, g:y] = [1, 2]",
    "let [g:y; {x}] = [1, 2, 3]", "let [{x}; g:y] = [1, 2, 3]", "let [g:y, {x}, g:z] = [1, 2, 3]", "let [{x}, g:y] += [1, 2]",
    "let {x} -= 1", "const [{x}, g:y] = [1, 2]", "for [g:y; {x}] in [[1, 2], [3, 4]] | endfor", "redir => {x} | echon 7 | redir END", 'let g:y = islocked("{x}")',
    "call {x}()", "delfunction {x}", "function! {x}() dict\nreturn 1\nendfunction",
]


class Case(NamedTuple):
    name: str
    local: int
    setup: str
    do: tuple[str, ...]
    statement: str
    defined: bool


def quote(text: str) -> str:
    text = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    return f'"{text}"'


def surviving(place: Place, kind: str) -> list[tuple[str, ...]]:
    """What F() can do that leaves the item with the container where it is."""
    path = place.path if not place.local else "g:loc.c"
    out = [(f"let {path} = {value}",) for value in ("[7, 8, 9]", "{'b': 7, 'z': 8}", "0z0a0b0c")]
    out += {
        "list": [(f"silent! call remove({path}, 0, -1)",), (f"call extend({path}, range(40))",),
                 (f"call insert({path}, 0)",), (f"let {path} = v:_null_list",)],
        "dict": [(f"call filter({path}, 0)",), (f"let {path} = v:_null_dict",),
                 (f"for n in range(40) | let {path}['k' .. n] = n | endfor",)],
        "blob": [(f"silent! call remove({path}, 0, -1)",), (f"let {path} = v:_null_blob",)],
    }[kind]
    return out + [(f"lockvar {path}",)]


def freeing(place: Place) -> list[tuple[str, ...]]:
    """What F() can do that frees that item."""
    again = place.setup.replace("{{", "{").replace("}}", "}")
    ways = [(place.remove,), *((command,) for command in place.parent)]
    if not place.local:
        ways += [(way[-1], again.replace("{v}", value)) for way in ways[:2] for value in ("[7, 8, 9]", "{'b': 7}")]
    path = "g:loc.c" if place.local else place.path
    # Not freed, but no container any more: nvim takes the number for a pointer.
    return ways + [(f"let {path} = 77",)]


def crashes(kind: str, do: str, index: str, statement: str) -> bool:
    """Whether nvim has no answer even when the container stays."""
    if index.startswith("[0:") and "= {'b'" in do:
        return True  # The List becomes a Dictionary when nvim has seen that it may be sliced.
    # F() then frees the List that the first subscript found.
    inner = index.endswith("[Do(0)]")
    # A range of a List takes what it is assigned for a List.
    return inner or ":" in index and ("0z" in statement or statement.startswith("redir"))


def cases() -> list[Case]:
    out = []
    for where, place in PLACES.items():
        for kind, (value, *subscripts) in VALUES.items():
            setup = place.setup.format(v=value)
            ways = [(do, True) for do in surviving(place, kind)] + [(do, False) for do in freeing(place)]
            for do, defined in ways:
                # The container outlives the item when something else refers to it.
                for keep in ("", f" | let g:keep = {place.path}") if not place.local else ("",):
                    for index in INDEXES:
                        for subscript in subscripts:
                            x = place.path + index.format(i=subscript)
                            out += [Case(f"{where}/{kind}", place.local, setup + keep, do, statement.format(x=x),
                                         defined and not crashes(kind, do[-1], index, statement)) for statement in STATEMENTS]
    return out + sources() + others()


def others() -> list[Case]:
    """Scripts that run in another way than from the index of the statement itself."""
    part = "let g:p = {'c': {'f': function('get', [{'k': 3}])}}"
    watched = ("let g:p = {'c': [1, 2], 'n': 5} | let g:W = {d, k, v -> Do(0)} | call dictwatcheradd(g:p, '*', g:W)")
    typed = "let g:p = {'f': 1, 'd': {}} | let g:keep = 0"
    gone = [("unlet! g:p",), ("let g:p = {'c': [7, 8]}",), ("silent! unlet g:p.c",), ("silent! call remove(g:p, 'n')",)]
    out = [Case("watcher", 0, watched, do, statement, True) for do in gone for statement in
           ("let g:p.n = 6", "let g:p['n'] += 1", "let g:p.new = 1", "unlet g:p.n", "unlet g:p['c']",
            "let [g:p.n, g:y] = [1, 2]", "for g:p.n in [1, 2] | endfor")]
    out += [Case("argument", 0, part, (do,), statement, False)
            for do in ("unlet! g:p", "unlet g:p.c.f", "let g:p.c = 1", "call filter(g:p.c, 0)")
            for statement in ("call g:p.c.f(['k', Do(0)][0])", "call g:p.c[['f', Do(0)][0]]('k')", "call g:p.c.f('k', Do(0))",
                              "let g:y = g:p.c.f(['k', Do(0)][0])")]
    # An expression register runs F() while the body of the function is typed.
    out += [Case("typed", 0, typed, (do,), f'call feedkeys(":function! g:p.{key}()\\<CR>\\<C-R>=Do(\'\')\\<CR>return 4\\<CR>'
                                          'endfunction\\<CR>", "tx")', False)
            for do in ("unlet! g:p", "silent! unlet g:p.f", "let g:p = {}", "unlet g:p.f | let g:p.f = [1]", "let g:p.new = 1")
            for key in ("f", "new")]
    return out


def sources() -> list[Case]:
    """The List that `:let [...]` and `:for [...]` take their values from changes meanwhile."""
    out = []
    kept = ["let g:src[0] = 'new'", "let g:src[1] = 'new'", "if len(g:src) < 6 | call add(g:src, 'more') | endif", "let g:src = 0"]
    freed = ["silent! call remove(g:src, 0)", "silent! call remove(g:src, 1)", "silent! call remove(g:src, 0, -1)",
             "call filter(g:src, 0)"]
    forms = ["let [g:p[Do(0)], g:y] = g:src", "let [g:p[Do(0)]; g:y] = g:src", "let [g:y, g:p[Do(0)]] = g:src",
             "let [g:p[Do(0)], g:p[Do(1)]] = g:src", "let [g:y; g:p[Do(0)]] = g:src",
             "let [g:p[Do(0)], g:y] += g:src", "for [g:p[Do(0)], g:y] in [g:src] | endfor",
             "for [g:y; g:p[Do(0)]] in [g:src] | endfor", "for g:p[Do(0)] in g:src | endfor"]
    for value in ("['s1', 's2']", "[['s1'], {'s': 2}]", "[1, 2]"):
        for do, defined in [(do, True) for do in kept] + [(do, False) for do in freed]:
            for form in forms:
                out.append(Case("source", 0, f"let g:p = [0, 0] | let g:src = {value}", (do,), form, defined))
    return out


def run(binary: Path, todo: list[tuple[int, Case]], **extra: str) -> dict[int, str]:
    """The answer to each case; a crash is the answer to the case it happened in."""
    answers: dict[int, str] = {}
    while todo:
        with tempfile.TemporaryDirectory() as tmp:
            out, script, progress = Path(tmp) / "out.txt", Path(tmp) / "s.vim", Path(tmp) / "progress"
            lines = [PRELUDE, f"let g:progress = '{progress}'"]
            for at, case in todo[:PART]:
                do = "[" + ", ".join(map(quote, case.do)) + "]"
                lines.append(f"call Case('{at}', {case.local}, {quote(case.setup)}, {do}, {quote(case.statement)})")
                lines.append(f"call writefile(s:out, '{out}', 'aS') | let s:out = []")
            script.write_text("\n".join([*lines, "qa!"]) + "\n")
            command = [str(binary), "-n", "-u", "NONE", "-i", "NONE", "--headless", "-S", str(script)]
            try:
                done = subprocess.run(command, env=editor_env(binary, tmp, **extra), cwd=tmp, stdin=subprocess.DEVNULL,
                                      capture_output=True, timeout=TIMEOUT)
                ended = f"rc={done.returncode} {done.stderr[-300:]!r}"
            except subprocess.TimeoutExpired:
                ended = "TIMEOUT"
            for line in out.read_text(errors="replace").splitlines() if out.exists() else []:
                at, _, answer = line.partition(" ")
                # The numbers of the functions depend on the cases before this one.
                answers[int(at)] = re.sub(r"function\('\d+'\)", "function(#)", answer)
            missing = [at for at, _ in todo[:PART] if at not in answers]
            if missing:
                stopped = int(progress.read_text()) if progress.exists() else missing[0]
                answers[stopped if stopped in missing else missing[0]] = f"ENDED {ended}"
                todo = [(at, case) for at, case in todo if at not in answers]
            else:
                todo = todo[PART:]
    return answers


def ordinary(answer: str) -> bool:
    """Whether `answer` is a result or a message, neither made of freed memory nor an internal error."""
    # A Blob that refuses its value ends a `:let [...]` with this one, in nvim too.
    answer = answer.replace("E685: Internal error: ex_let_vars()", "")
    return not answer.startswith(("ENDED", "<")) and "stale" not in answer and not re.search(r"E(341|685|315):", answer)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", default=str(ROOT / "rvim"))
    parser.add_argument("--seed", type=int, default=20261224)
    parser.add_argument("--share", type=int, default=40, help="run one in SHARE of the generated statements")
    parser.add_argument("--show", type=int, default=12)
    args = parser.parse_args()
    rvi = Path(args.binary).resolve()
    everything = cases()
    few = ("source", "watcher", "argument", "typed")
    source = [case for case in everything if case.name in few]
    rest = [case for case in everything if case.name not in few]
    todo = list(enumerate(random.Random(args.seed).sample(rest, len(rest) // args.share) + source))
    got = run(rvi, todo, MallocScribble="1", MallocGuardEdges="1")
    want = {}
    if ORACLE.is_file():
        want = run(ORACLE, [(at, case) for at, case in todo if case.defined])
    else:
        print(f"oracle {ORACLE} missing: only checking that rvim survives")
    fails = 0
    for at, case in todo:
        answer = got.get(at, "<missing>")
        expected = want.get(at)
        good = ordinary(answer) if expected is None else answer == expected
        if not good:
            fails += 1
            if fails <= args.show:
                print(f"FAIL {case.name} {case.setup!r} F()={case.do} {case.statement!r}\n     rvi ={answer[:400]}")
                if expected is not None:
                    print(f"     nvim={expected[:400]}")
    print(f"lvalue_container_removed_parity: {len(todo) - fails}/{len(todo)} pass, {len(want)} against the oracle")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
