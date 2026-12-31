#!/usr/bin/env python3
"""What a script function keeps, against nvim 0.12.6: its lines, arguments, defaults, profile and :defer.

See dict_typed_reads_parity.py for how a case runs.
usage: function_text_parity.py [binary]
"""

from dict_typed_reads_parity import compare

START = "let g:out = []\nfunc! Note(...) abort\ncall add(g:out, copy(a:000))\nendfunc\n"
DEFINITIONS = [
    "func! F()\nendfunc",
    "func! F(a, b = 1, c = [a:b], ...) abort\nreturn [a:a, a:b, a:c, a:000]\nendfunc",
    "func! F(a = {'k': [1, 'x']}, b = 'one, two)')\n  return [a:a,\n        \\ a:b,\n\n        \\ 3]\nendfunc",
    "func! F(...)\nlet l:v = [1,\n\"\\ a comment\n\\ 2]\n\nreturn l:v + a:000\nendfunc",
    "func! F(...)\nlet l:v =<< trim END\n  one\n\n    two\nEND\nreturn l:v\nendfunc",
    "func! F(...) range dict\nreturn 1 | endfunc",
    "func! F(a)\nreturn '\u00e9\u4e2d' .. a:a\nendfunc",
    "func! F(a, a)\nendfunc",
    "func! F(a = 1, b)\nendfunc",
    "func! F(1a)\nendfunc",
    "func! F(a b)\nendfunc",
    "func! F(a , b)\nendfunc",
    "func! F(a, firstline)\nendfunc",
    "let g:L = {a, b -> [a, b]}",
    "let g:L = {a, a -> a}",
    "let g:L = {... -> a:000}",
    "let g:L = { -> 'x' }",
    "let g:L = {a -> a",
]


def define(body: str, sourced: bool = False) -> str:
    lines = ", ".join("'" + line.replace("'", "''") + "'" for line in body.split("\n"))
    # Only a file joins the lines that continue one.
    run = f"call writefile([{lines}], 'function.vim')\nsource function.vim" if sourced else f"call execute([{lines}])"
    return START + f"let g:text = ''\ntry\n{run}\ncatch\nlet g:text = v:exception\nendtry\n"


SHOW = "let g:text ..= substitute(execute('silent! verbose function F'), 'Last set from [^\\n]*', '', 'g')\n"
CASES = [("g:text", "{}", define(body, sourced) + SHOW) for body in DEFINITIONS for sourced in (False, True)]
CASES += [("[g:text, g:r]", "{}", define(body, True) + "silent! let g:r = F(1, 2)") for body in DEFINITIONS if body.startswith("func")]
CASES += [("[g:text, get(g:, 'r', 'none'), v:errmsg]", "{}", define(body) + f"silent! let g:r = {name}({args})")
          for body in DEFINITIONS for name in (["g:L"] if body.startswith("let") else ["F"])
          for args in ("", "1", "1, 2", "1, 2, 3, 4", "v:null, []")]

# A function with its body in the text of the command itself, and what follows it. Each has its :endfunction:
# nvim would take the lines of the script that runs the cases for the rest of the body.
IN_ONE_COMMAND = [
    r"func! F()\nreturn 1\nendfunc",
    r"func! F()\nreturn 1\nendfunc | let g:b = 2\nlet g:c = 3",
    r"func! F()\nreturn 1\nendfunc\nlet g:b = 2 | let g:c = 3",
    r"func! F()\nreturn 1\nendfunc \n  \n let g:b = 2",
    r"func! F()\nreturn 1\nendfunc\n",
    r"func! F()\nreturn 1\nendfunc junk\nlet g:b = 2",
    r"func! F()\nfunc! g:Inner()\nendfunc\nreturn 1\nendfunc\nlet g:b = 2",
    r"func! F()\nlet x =<< END\nendfunc\nEND\nreturn x\nendfunc\nlet g:b = 2",
    r"func! F{'x'}()\nreturn 1\nendfunc\nlet g:b = Fx()",
    r"func! g:d.f()\nreturn 1\nendfunc\nlet g:b = g:d.f()",
    r"func! g:locked.f()\nreturn 1\nendfunc\nlet g:b = 2",
    r"func! g:d.a.b.c()\nreturn 1\nendfunc",
    r"func! F()\nreturn 1\nendfunc\nnosuchcommand",
    r"func! F()\nreturn 1\nendfunc | func F | let g:b = 2",
    r"func NoSuch | let g:b = 2",
    r"func /^F\\d*$/ | let g:b = 2",
    r"func /^F$",
    r"func /^F$/ junk",
    r"if 0\nfunc! F()\nreturn 1\nendfunc\nlet g:b = 1\nendif\nlet g:c = 2",
]
CASES += [
    ("[g:text, get(g:, 'b'), get(g:, 'c'), exists('*F') ? string(F()) : '']", "{}",
     "silent! unlockvar g:locked\nunlet! g:b g:c\nsilent! delfunc F\nlet g:d = {'a': {}}\nlet g:locked = {}\nlockvar g:locked\nlet g:text = ''\n"
     f"try\nlet g:text = execute(\"exe \\\"{body.replace(chr(92), chr(92) * 2).replace(chr(34), chr(92) + chr(34))}\\\"\", '')\n"
     "catch\nlet g:text = v:exception\nendtry\n")
    for body in IN_ONE_COMMAND
]
CASES += [("[@a, @b, $S3, &cms]", "{}",
           "let @a = 'x'\nlet @a .= 'y'\nlet @b = ''\nlet @b .= 'z'\nlet $S3 = 'p'\nlet $S3 .= 'q'\nlet &cms = 'a%s'\nlet &cms .= 'b'")]

DEFER = """func! D(n) abort
%s
endfunc
let g:r = 'none'
try
let g:r = D(2)
catch
call add(g:out, v:exception)
endtry
"""
DEFER_BODIES = [
    "defer Note(1)\ndefer Note(2, a:n)\ndefer Note()\nreturn 7",
    "for i in range(12)\ndefer Note(i)\nendfor",
    "defer Note('before')\nthrow 'oops'",
    "defer Note(a:n)\nif a:n > 0\ncall D(a:n - 1)\nendif\ncall Note('body', a:n)",
    "defer add(g:out, 'builtin')\ndefer Note('user')",
    "defer execute('throw \"in defer\"')\ndefer Note('first')",
    "let l:list = [1]\ndefer Note(l:list)\ncall add(l:list, 2)",
    "defer call('Note', ['through call'])\nunlet! g:gone\nreturn a:",
]
CASES += [("[g:out, g:r]", "{}", START + DEFER % body) for body in DEFER_BODIES]

CLOSURES = [
    "func! Outer()\nlet n = 0\nfunc! Inner() closure\nlet n += 1\nreturn n\nendfunc\nreturn funcref('Inner')\nendfunc\n"
    "let g:A = Outer()\ncall g:A()\nlet g:B = Outer()\n%s\nlet g:r = [g:A(), g:A(), g:B()]",
    "func! Outer(n)\nlet l:n = a:n\nreturn [{-> l:n}, {x -> execute('let l:n = x')}, {-> a:n}]\nendfunc\n"
    "let g:A = Outer(3)\nlet g:B = Outer(4)\n%s\ncall g:A[1](9)\nlet g:r = [g:A[0](), g:A[2](), g:B[0]()]",
]
CASES += [("g:r", "{}", START + "try\n" + body % middle + "\ncatch\nlet g:r = v:exception\nendtry") for body in CLOSURES
          for middle in ("", "call garbagecollect()", "let g:B = g:A", "silent! delfunc! Outer")]

PROFILE = """func! P(n)
let l:x = [a:n,
\\ 2]
if a:n
return P(a:n - 1)
endif
return l:x
endfunc
let g:file = tempname()
exe 'profile start' g:file
profile func P
call P(2)
%s
profile dump
let g:lines = map(readfile(g:file), {_, l -> substitute(l, '\\d\\+\\.\\d\\+', 'T', 'g')})
call map(g:lines, {_, l -> substitute(l, '^    Defined: .*', 'Defined', '')})
call map(g:lines, {_, l -> substitute(l, '  *T', ' T', 'g')})
call filter(g:lines, {_, l -> l !~ 'P()$' && l !~ '^FUNCTIONS SORTED'})
"""
CASES += [("g:lines", "{}", PROFILE % middle) for middle in (
    "", "call P(0)", "profile pause\ncall P(1)\nprofile continue", "delfunc P",
    "func! P(n)\nreturn 1\nendfunc\ncall P(1)", "func! P(n)\nlet l:a = 1\nlet l:b = 2\nlet l:c = 3\nlet l:d = 4\nlet l:e = 5\nlet l:f = 6\nlet l:g = 7\nreturn l:g\nendfunc\ncall P(1)\ncall P(2)")]
JOINED = "func! P(n)\nlet l:x = [a:n,\n\\ 2,\n\\ 3]\nlet l:y =<< END\n  a\nEND\nreturn [l:x, l:y]\nendfunc"
CASES += [("[g:text, g:r, g:lines]", "{}", define(JOINED, True) + "let g:r = P(1)\n" + PROFILE[PROFILE.index("let g:file"):] % "")]

if __name__ == "__main__":
    raise SystemExit(compare(CASES))
