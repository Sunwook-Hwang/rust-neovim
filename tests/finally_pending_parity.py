#!/usr/bin/env python3
"""What waits while a `:finally` clause runs is kept until its `:endtry`, whatever the clause does.

`:return`, `:throw`, `:break`, `:continue`, `:finish` or an error leaves a `:try` or `:catch`, and the
`:finally` clause has a `:try` of its own, a loop, a call of a function that does the same, or leaves
too and replaces what waits. Each program notes the lines that it ran, v:exception, v:throwpoint and
what the caller got. It runs as a function that is compiled (with locals in slots, and as source text),
as one that is read line by line, as an `abort` one, below `:silent!`, by `:execute` and as a script.
A matrix of such programs and some hundred random ones must answer as nvim 0.12.6.
"""

from __future__ import annotations

import itertools
import os
import random
import sys

from _same_answers import compare_in_slots

LEAVE = {
    "none": [], "return": ["return"], "value": ["return 'v' .. a:n"], "error": ["return NoSuchFunc()"],
    "throw": ["throw 'x' .. a:n"], "break": ["break"], "continue": ["continue"], "call": ["call NoSuchFunc()"],
    "let": ["let nothing = no_such_variable"], "finish": ["finish"], "command": ["nosuchcommand"], "leave": ["call Leave(a:n)"],
}


class Program:
    """The lines of one program; `note` writes down that a place was reached."""

    def __init__(self, plain: bool) -> None:
        self.lines: list[str] = []
        self.count = 0
        self.plain = plain

    def note(self) -> None:
        self.count += 1
        what = f"{self.count}" if self.plain else f"'{self.count} ' .. v:exception .. ' ' .. v:throwpoint"
        self.lines.append(f"call add(a:o, {what})")

    def add(self, *lines: str) -> None:
        for line in lines:
            self.count += "a:n" in line
            self.lines.append(line.replace("a:n", str(self.count)))

    def loop(self, body) -> None:
        name = f"i{len(self.lines)}"
        self.add(f"let {name} = 0", f"while {name} < 2", f"let {name} += 1")
        body()
        self.note()
        self.add("endwhile")


def inner(p: Program, kind: str) -> None:
    """What the outer `:finally` clause does before it goes on."""
    if kind == "loop":
        p.loop(lambda: p.add(f"if i{len(p.lines) - 3} == 1", "continue", "endif", "break"))
    elif kind == "calls":
        p.add("call add(a:o, Quiet(a:o))", "call add(a:o, Returns(a:o))")
    elif kind == "if":
        p.add("if 1")
        inner(p, "finally")
        p.add("else")
        p.note()
        p.add("endif")
    elif kind != "nothing":
        p.add("try")
        p.note()
        if kind == "deeper":
            inner(p, "finally")
        if kind in ("catches", "all"):
            p.add("throw 'in'")
        if kind == "returns":
            p.add("return 'inner'")
        if kind == "throws":
            p.add("throw 'inner'")
        if kind in ("catches", "all"):
            p.add("catch /in/")
            p.note()
        if kind != "catches":
            p.add("finally")
            p.note()
            if kind in ("deeper", "all"):
                inner(p, "finally")
        p.add("endtry")
    p.note()


KINDS = ["nothing", "finally", "catches", "all", "loop", "calls", "if", "deeper", "returns", "throws"]


def matrix(turn: int = 0):
    """The first leave stands in the `:try` or in the `:catch`, the second one at the end of the clause.

    Where it stands, what is around it and what is noted take turns; `turn` begins with another one.
    """
    everything = itertools.product(LEAVE, KINDS, ("none", "value", "return", "throw", "break", "error"))
    for number, (first, kind, second) in enumerate(everything, turn):
        place = ("try", "try", "catch")[number % 3]
        around = "loop" if {first, second} & {"break", "continue"} else ("bare", "try", "loop", "bare")[number % 4]
        plain = number // 2 % 2 == 0
        p = Program(plain)

        def body() -> None:
            p.add("try")
            p.note()
            if place == "catch":
                p.add("throw 'first'", "catch /first/")
                p.note()
            p.add(*LEAVE[first])
            p.note()
            p.add("finally")
            p.note()
            inner(p, kind)
            p.add(*LEAVE[second])
            p.note()
            p.add("endtry")
            p.note()

        if around == "loop":
            p.loop(body)
        elif around == "try":
            p.add("try")
            body()
            p.add("finally")
            p.note()
            p.add("endtry")
        else:
            body()
        p.note()
        p.add("return 'end'")
        yield p.lines


def wild(plain: bool, seed: int):
    """A random program: blocks in blocks, up to five deep."""
    r = random.Random(seed)
    p = Program(plain)

    def block(depth: int, loops: bool) -> None:
        for _ in range(r.randint(1, 3)):
            k = r.random()
            p.note()
            if k < 0.45 and depth < 5:
                p.add("try")
                block(depth + 1, loops)
                caught = r.random() < 0.3
                if caught:
                    p.add(r.choice(["catch", "catch /x/", "catch /E117/"]))
                    block(depth + 1, loops)
                if not caught or r.random() < 0.6:
                    p.add("finally")
                    block(depth + 1, loops)
                p.add("endtry")
            elif k < 0.55 and depth < 5:
                p.loop(lambda: block(depth + 1, True))
            elif k < 0.62 and depth < 5:
                p.add(r.choice(["if 1", "if 0", "if NoSuchFunc()"]))
                block(depth + 1, loops)
                p.add("else")
                block(depth + 1, loops)
                p.add("endif")
            elif k < 0.85:
                names = [n for n in LEAVE if loops or n not in ("break", "continue")]
                p.add(*LEAVE[r.choice(names)])

    block(0, False)
    p.note()
    return p.lines


HEAD = r"""
func! Quiet(o)
  try
    call add(a:o, 'q1')
  finally
    call add(a:o, 'q2')
    try
      call add(a:o, 'q3')
    finally
      call add(a:o, 'q4')
    endtry
    call add(a:o, 'q5')
  endtry
endfunc
func! Returns(o)
  try
    return 'given'
  finally
    call add(a:o, 'r1')
    call Quiet(a:o)
    call add(a:o, 'r2')
  endtry
endfunc
func! Leave(n)
  if a:n % 2
    throw 'x' .. a:n
  endif
  return NoSuchFunc()
endfunc
func! Lines(o, lines)
  execute join(a:lines, "\n")
  return 'after'
endfunc
func! Run(way, lines)
  let o = []
  let g:o1 = o
  let v:errmsg = ''
  let result = 'nothing'
  let lines = copy(a:lines)
  if a:way =~# '^script'
    call map(lines, {_, l -> substitute(substitute(l, 'a:o', 'g:o1', 'g'), '^return\>.*', 'finish', '')})
  elseif a:way !=# 'execute'
    if a:way =~# 'read'
      call insert(lines, 'execute ""')
    endif
    execute "func! F(o) " .. (a:way =~# 'abort' ? 'abort' : '') .. "\n" .. join(lines, "\n") .. "\nendfunc"
  endif
  let result = 'nothing'
  let outside = ''
  try
    if a:way =~# 'silent'
      silent! let result = F(o)
    elseif a:way ==# 'script'
      call nvim_exec2(join(lines, "\n"), {})
    elseif a:way ==# 'execute'
      let result = Lines(o, lines)
    else
      let result = F(o)
    endif
    call add(o, 'went on')
  catch
    let outside = v:exception .. ' ' .. v:throwpoint
  finally
    call add(o, 'last')
  endtry
  return [a:way, result, outside, v:errmsg, v:exception, o]
endfunc
"""
WAYS = ["compiled", "read", "abort", "abort read", "silent", "silent read", "execute", "script"]
UNTRIED = r"""
" Without a :try around the call an error does not end the function, and an exception that nobody catches
" ends the callback of the timer.
func! Untried(way, lines)
  let [g:way, g:o1, g:result, v:errmsg] = [a:way, [], 'nothing', '']
  execute "func! F(o) " .. (a:way =~# 'abort' ? 'abort' : '') .. "\n" .. join((a:way =~# 'read' ? ['execute ""'] : []) + a:lines, "\n") .. "\nendfunc"
  silent! let g:result = F(g:o1)
  call add(g:o1, 'went on')
endfunc
func! Note()
  call add(g:o, string([g:way, g:result, v:errmsg, g:o1]))
  let g:left -= 1
  if g:left == 0
    call writefile(g:o, 'out')
    qa!
  endif
endfunc
let g:left = len(s:untried)
for [s:way, s:lines] in s:untried
  call timer_start(0, function({w, l, t -> Untried(w, l)}, [s:way, s:lines]))
  call timer_start(0, {-> Note()})
endfor
" The timers run when the script is done.
finish
"""


def main() -> int:
    first = int(os.environ.get("SEED", "0"))
    programs: list[tuple[str, list[str]]] = []
    # Every program is compiled and read; the other ways take turns.
    for number, lines in enumerate(matrix(first)):
        programs += [("compiled", lines), ("read", lines), (WAYS[2 + number % 6], lines)]
    for seed in range(first, first + 300):
        lines = wild(seed % 2 == 0, seed)
        programs += [("compiled", lines), ("read", lines), (WAYS[2 + seed % 6], lines)]

    def text(lines: list[str]) -> str:
        return "[" + ", ".join("'" + line.replace("'", "''") + "'" for line in lines) + "]"

    script = [HEAD]
    script += [f"call add(g:o, string(Run('{way}', {text(lines)})))" for way, lines in programs]
    script.append("let s:untried = []")
    for number, lines in enumerate(matrix(first + 1)):
        if number % 3 == 0:
            script += [f"call add(s:untried, ['{way}', {text(lines)}])" for way in ("compiled", "read", "abort", "abort read")]
    script.append(UNTRIED)
    return compare_in_slots(sys.argv, "\n".join(script), 1000)


if __name__ == "__main__":
    raise SystemExit(main())
