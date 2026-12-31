#!/usr/bin/env python3
"""`:let name op= value` changes a variable, or refuses to, as nvim 0.12.6 does.

`let r.=x` without a space is another command than `let r .= x`: the dot makes the variable a place
like a List item, so `:lockvar 0`, watchers and the text of the errors differ. Compares the result,
the error and what a watcher saw for every operator, with and without the space, over values of all
types, variables of all scopes, locked, fixed, constant and watched ones.
usage: compound_assign_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

# With a space before it the operator works on a plain variable in place, without on the place.
OPERATORS = [space + op for op in (".=", "..=", "+=", "-=", "*=", "/=", "%=") for space in ("", " ")]
RIGHT = [
    "'b'", "3", "1.5", "[1]", "{}", "0z01", "v:true", "v:null", "function('tr')", "v:_null_string",
    "v:_null_list", "-9223372036854775807-1", "'0x1f'",
]  # fmt: skip
LEFT = [
    "'a'", "'12'", "12", "1.5", "[1]", "{'k':1}", "0z02", "v:true", "v:null", "function('tr')",
    "v:_null_string", "v:_null_list", "v:_null_dict", "v:_null_blob",
]  # fmt: skip
WATCH = "call dictwatcheradd({0}, '{1}', g:Watcher)"
# What runs before the assignment, and the name it assigns to.
NAMES = [
    ("let g:r='a' | lockvar g:r", "g:r"),
    ("let g:r='a' | lockvar 0 g:r", "g:r"),
    ("let g:r=5 | lockvar g:r", "g:r"),
    ("let g:r=1.5 | lockvar g:r", "g:r"),
    ("const g:r=5", "g:r"),
    ("const g:r=1.5", "g:r"),
    ("let g:r=1.5 | " + WATCH.format("g:", "r"), "g:r"),
    ("let g:r=[1] | lockvar g:r", "g:r"),
    ("let g:r=[1] | lockvar 0 g:r", "g:r"),
    ("let g:r=5 | lockvar 0 g:r", "g:r"),
    ("const g:r='a'", "g:r"),
    ("const g:r=[1]", "g:r"),
    ("let g:r='a' | " + WATCH.format("g:", "r"), "g:r"),
    ("let g:r=4 | " + WATCH.format("g:", "r"), "g:r"),
    ("let g:d={'k':'a'} | " + WATCH.format("g:d", "k"), "g:d.k"),
    ("let g:d={'k':'a'}", "g:d.k"),
    ("let g:d={'k':'a'}", "g:d['k']"),
    ("let g:d={'k':'a'} | lockvar g:d", "g:d.k"),
    ("let g:l=['a',1]", "g:l[0]"),
    ("let g:l=['a',1]", "g:l[1]"),
    ("let g:r='a'", "g:{'r'}"),
    ("let b:r='a'", "b:r"),
    ("let w:r='a'", "w:r"),
    ("let t:r=4", "t:r"),
    ("let s:r='a'", "s:r"),
    ("let $RVIM_R='a'", "$RVIM_R"),
    ("let @a='a'", "@a"),
    ("let &l:cms='%s'", "&l:cms"),
    ("let &sw=4", "&sw"),
    ("let v:errmsg='a'", "v:errmsg"),
    ("let v:warningmsg='x'", "v:warningmsg"),
    ("let g:['']='x'", "g:"),
    ("let g:l=[1]", "[a,b]"),
    ("", "g:nosuch"), ("", "s:nosuch"), ("", "l:nosuch"), ("", "nosuch#x"), ("", "b:changedtick"),
    ("", "b:"), ("", "9x"), ("", "g:9x"), ("", "x:y"), ("", "g:a-b"),
]  # fmt: skip
# The variables of a function call; `outer` belongs to the call around a closure.
LOCALS = ["a:x", "a:000", "a:0", "a:1", "l:x", "x", "l:v", "v", "self", "l:", "a:", "a:firstline", "outer"]

SCRIPT = r"""
let g:out = []
let g:Watcher = {d, k, v -> extend(g:log, [string(v)])}
func Value(name)
  try
    let text = string(eval(a:name))
    return len(text) < 300 ? text : 'long'
  catch
    return 'E ' .. v:exception
  endtry
endfunc
func Case(before, command, name)
  let g:log = []
  silent! call dictwatcherdel(g:, 'r', g:Watcher)
  silent! unlockvar! g:r | silent! unlet g:r | silent! unlockvar! g:d
  silent! unlet s:r
  let error = ''
  try
    execute a:before
    execute a:command
  catch
    let error = v:exception
  endtry
  call add(g:out, [a:before, a:command, error, Value(a:name), g:log])
endfunc
func Outer(arg)
  let outer = 'c'
  func! Inner(x, ...) closure
    let v = 'q'
    let error = ''
    try
      execute g:command
    catch
      let error = v:exception
    endtry
    try
      let value = string(eval(g:name))
    catch
      let value = 'E ' .. v:exception
    endtry
    return [error, len(value) < 300 ? value : 'long']
  endfunc
  let result = Inner(a:arg, 'o')
  call add(g:out, [a:arg, g:command, result, outer])
endfunc
"""


def quoted(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


def script(out: str) -> str:
    cases = []
    for left in LEFT:
        for right in RIGHT:
            cases += [(f"let g:r={left}", f"let g:r{op}{right}", "g:r") for op in OPERATORS]
    for before, name in NAMES:
        for right in ("'b'", "3", "1.5", "[1]", "nosuch", "g:", name):
            cases += [(before, f"let {name}{op}{right}", name) for op in OPERATORS]
        cases += [(before, f"const {name}{op}3", name) for op in OPERATORS]
    # Without the space nobody asks whether the variable is read-only, and a Number becomes a String.
    for name in ("v:version", "v:echospace", "v:true", "v:numbermax", "v:t_string", "v:errors"):
        for right in ("'b'", "3", "1.5", "[1]"):
            cases += [("", f"let {name}{op}{right}", name) for op in OPERATORS]
        cases += [("", f"const {name}{op}3", name) for op in OPERATORS]
    # nvim goes on writing numbers into `v:count` after `v:count.='b'`, and takes them for texts; it
    # crashes for `v:hlsearch` too.
    for right in ("'b'", "3", "1.5", "[1]"):
        cases += [("", f"let v:count{op}{right}", "v:count") for op in OPERATORS if op[0] == " "]
    lines = [f"call Case({', '.join(map(quoted, case))})" for case in cases]
    for arg in ("'x'", "5", "[1]"):
        for name in LOCALS:
            for op in OPERATORS:
                for right in ("'b'", "3", "[2]"):
                    lines.append(f"let g:command = {quoted(f'let {name}{op}{right}')} | let g:name = '{name}'")
                    lines.append(f"call Outer({arg})")
    lines.append(f"call writefile(map(g:out, 'string(v:val)'), {quoted(out)})")
    return SCRIPT + "\n".join(lines) + "\nqall!\n"


def answers(binary: Path, home: str) -> list[str]:
    out = Path(home) / "out"
    out.unlink(missing_ok=True)
    source = Path(home) / "case.vim"
    source.write_text(script(str(out)))
    command = [str(binary), "--clean", "-n", "--headless", "-S", str(source)]
    done = subprocess.run(
        command, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=300, check=False
    )
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL: {binary} ended with {done.returncode}: {done.stderr[-400:]!r}")
    return out.read_text(errors="replace").splitlines()


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    with tempfile.TemporaryDirectory(prefix="compound-assign-") as home:
        expected, actual = answers(ORACLE, home), answers(binary, home)
    different = [pair for pair in zip(expected, actual, strict=True) if pair[0] != pair[1]]
    for want, got in different[:20]:
        print(f"nvim: {want}\nrvim: {got}")
    if len(expected) < 5000:
        print(f"FAIL: only {len(expected)} cases ran")
        return 1
    print(f"{'FAIL' if different else 'PASS'}: {len(expected) - len(different)}/{len(expected)} assignments")
    return int(bool(different))


if __name__ == "__main__":
    raise SystemExit(main())
