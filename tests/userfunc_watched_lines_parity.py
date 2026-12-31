#!/usr/bin/env python3
"""A running function looks at each line at what nvim 0.12.6 looks at there (#867).

A line of a function, or a function that it calls, sets 'verbose', goes on with a paused profile, sets a
breakpoint or steps in the debugger. The lines behind it are read with that, in compiled functions too:
their messages, counts and stops are those of nvim. Each function below runs once for each of the places
where it calls T(), which turns the watch on there.
usage: userfunc_watched_lines_parity.py [binary]
"""

from __future__ import annotations

# mode: bare --clean

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
FUNCTIONS = {
    "Plain": ("", """
let a = T(1)
" a comment

let b = a +
      \\ T(2)
  : let c = b * 2
call T(3)
return [a, b, c, T(4)]
"""),
    "If": ("", """
let r = []
if T(0)
  let r += [1]
elseif T(1)
  let r += [T(2)]
  if T(0)
    let r += [3]
  else
    let r += [T(4)]
    " in the else part
    let r += [5]
  endif
else
  let r += [T(6)]
endif
if T(1)
  let r += [7]
endif
return r
"""),
    "While": ("", """
let i = 0
let r = []
while i < T(3)
  let i += 1
  let j = 0

  while T(j) < 3
    let j +=
          \\ T(1)
    if j == 2
      continue
    endif
    let r += [i * 10 + j]
  endwhile
  if i == T(2)
    break
  endif
endwhile
while T(0)
  let r += [99]
endwhile
return r
"""),
    "Try": ("", """
let r = []
try
  let r += [T(1)]
  try
    let r += [2]
    call T(3)
  finally
    call T(4)
    let r += [5]
  endtry
finally
  let r += [T(6)]
endtry
return r
"""),
    "Throw": ("", """
let r = [T(1)]
try
  call Raise(T(2))
  let r += [2]
finally
  call add(g:seen, T(3))
  try
    call T(4)
  finally
    call add(g:seen, T(5))
  endtry
  call add(g:seen, 6)
endtry
return r
"""),
    "Return": ("", """
let i = 0
while i < 3
  let i += 1
  try
    if i == 2
      return [i, T(5)]
    endif
  finally
    call add(g:seen, T(i))
    call add(g:seen, 0)
  endtry
endwhile
return T(9)
"""),
    "Override": ("", """
try
  return T(1)
finally
  if T(1)
    return T(2)
  endif
endtry
"""),
    "Error": ("", """
let a = T(1)
let b = Missing(T(2))
let c = T(3)
if Missing(T(4))
  let c = 4
elseif T(1)
  let c = 5
else
  let c = 6
endif
while Missing(T(5))
  let c = 7
endwhile
return [a, c]
"""),
    "Abort": (" abort", """
let a = T(1)
let b = T([]) + T(2)
let c = T(3)
return [a, c]
"""),
    "TryError": ("", """
try
  let a = T([]) + T(1)
  call add(g:seen, 1)
finally
  let b = T(2)
  call add(g:seen, b)
endtry
return 3
"""),
    "Nested": ("", """
let a = Plain()
if len(a) > T(2)
  let a += If()
endif
return a
"""),
    "Off": ("", """
let a = T(1)
let &verbose = 0
let b = T(2)
return a + b
"""),
}
MODES = {
    "verbose12": ("", "set verbose=12", "set verbose=0"),
    "verbose14": ("", "set verbose=14", "set verbose=0"),
    "verbose15": ("", "set verbose=15", "set verbose=0"),
    # A function is profiled from its next call on.
    "profile": ("profile! start {work}/{key}.prof | profile func {name} | try | silent! call {name}() | catch | endtry | profile pause",
                "profile continue", "profile stop"),
}
# What a line changes for the lines behind it, without a look at each line.
LATER = """function! {name}()
{first}
let a = [T(1), 1]
let a += ['x' == 'X', 'x' =~ 'X', 'x' ==# 'X', 'ax' =~ 'A\\nx']
if 'x' == 'X'
  let a += [T(2), 2]
endif
let a += [T(3), T(4), 3]
let a += [exists('*Later'), exists('*LaterDict'), T(5), v:profiling, 4]
return a
endfunction"""
CHANGES = {
    "ignorecase": "set ignorecase",
    "smartcase": "set ignorecase smartcase",
    "cpoptions": "set cpoptions=",
    "depth": "set maxfuncdepth=1",
    "debug": "set debug=throw",
    "gone": "silent! delfunction {name}",
    "other": 'silent! execute "function! {name}()\\nreturn 1\\nendfunction"',
    "encoding": "scriptencoding latin1",
    "error": "silent! echoerr 'an error'",
    "verbosefile": "set verbosefile=said",
}
SETUP = """
set nomore
let g:seen = []
let g:n = 0
let g:when = 0
let g:how = ''
function! T(v)
  let g:n += 1
  if g:n == g:when | execute g:how | endif
  return a:v
endfunction
function! Raise(v)
  let g:n += 0
  throw 'raised ' .. a:v
endfunction
function! Run(key, name, when, before, how, after)
  let [g:n, g:when] = [0, 0]
  execute a:before
  let [g:n, g:when, g:how, g:seen] = [0, a:when, a:how, []]
  let v:errmsg = ''
  let ran = {}
  let ran.said = execute('try | let ran.result = ' .. a:name .. '() | catch | '
        \\ .. 'let ran.thrown = v:exception .. " " .. v:throwpoint | endtry', 'silent!')
  execute a:after
  let [ran.n, ran.seen, ran.errmsg, ran.key] = [g:n, g:seen, v:errmsg, a:key]
  call writefile([json_encode(ran)], $OUT, 'a')
endfunction
"""
# The debugger shows its stops on the screen only; what it asks for comes from the typed keys.
STOPS = {
    # The line of a stop is in the function that runs already.
    "break": ("Plain If While Throw", "breakadd func {line} {name}", "cont"),
    "step": ("Plain If While Try Throw Return Nested", "execute 'breakadd func 1 Quiet' | call Quiet()", "step"),
    "next": ("Plain Throw", "execute 'breakadd func 1 Quiet' | call Quiet()", "next"),
    "finish": ("Plain Nested", "execute 'breakadd func 1 Quiet' | call Quiet()", "finish"),
}


def call(*arguments: object) -> str:
    """A call of Run() with the texts and numbers of `arguments`."""
    quoted = ("'" + a.replace("'", "''") + "'" if isinstance(a, str) else str(a) for a in arguments)
    return f"call Run({', '.join(quoted)})"


def definitions() -> str:
    lines = [SETUP, "function! Quiet()", "  let g:n += 0", "endfunction"]
    for name, (flags, body) in FUNCTIONS.items():
        lines += [f"function! {name}(){flags}", body.strip("\n"), "endfunction"]
        # The variables of this one are in the dictionary "l:" all the time.
        lines += [f"function! {name}Dict(){flags}", "const dict = 1", body.strip("\n"), "endfunction"]
    return "\n".join(lines)


def places(name: str) -> int:
    """A number of calls of T() that the function does not reach; the last runs turn nothing on."""
    return {"While": 24, "Nested": 16}.get(name, 12)


def run(binary: Path, work: Path, script: str, out: Path, *options: str) -> tuple[str, int]:
    (work / "script.vim").write_text(definitions() + "\n" + script + "\nqa!\n")
    command = [str(binary), "--headless", "--clean", "-i", "NONE", *options, "-c", f"source {work}/script.vim", "-c", "cquit 9"]
    done = subprocess.run(command, cwd=work, env=editor_env(binary, work / "home", OUT=str(out)),
                          stdin=subprocess.DEVNULL, capture_output=True, timeout=100, check=False)
    return done.stderr.decode(errors="replace").replace("\r", ""), done.returncode


def profiled(path: Path, work: Path) -> list[str]:
    """The counts and the lines of a profile, without the times."""
    if not path.exists():
        return ["no file"]
    lines = path.read_text().replace(str(work), "WORK").split("FUNCTIONS SORTED")[0].splitlines()
    return [line[:6] + line[28:] if re.match(r"[ \d]{5} |$", line) else re.sub(r"[\d.]{5,}", "T", line) for line in lines]


def answers(binary: Path) -> dict[str, object]:
    got: dict[str, object] = {}
    with tempfile.TemporaryDirectory(prefix="watched-lines-") as temporary:
        work = Path(temporary).resolve()
        (work / "home").mkdir()
        calls = []
        for mode, (before, how, after) in MODES.items():
            for function in FUNCTIONS:
                for name in (function, function + "Dict"):
                    for when in range(1, places(function) + 1):
                        key = f"{mode}-{name}-{when}"
                        start = before.format(work=work, key=key, name=name)
                        calls.append(call(key, name, when, start, how, after))
        for change, how in CHANGES.items():
            for name, first in (("Later", "\"' a comment"), ("LaterDict", "const dict = 1")):
                lines = LATER.format(name=name, first=first).replace("'", "''").splitlines()
                start = "execute " + " .. \"\\n\" .. ".join(f"'{line}'" for line in lines)
                after = "set verbosefile= ignorecase& smartcase& cpoptions& maxfuncdepth& debug&"
                for when in range(1, 7):
                    calls.append(call(f"{change}-{name}-{when}", name, when, start, how.format(name=name), after))
        out = work / "out"
        said, code = run(binary, work, "\n".join(calls), out)
        got["end"] = f"{code} {said}".replace(str(work), "WORK")
        for line in out.read_text().splitlines():
            ran = json.loads(line.replace(str(work), "WORK"))
            key = ran.pop("key")
            if key.startswith("profile"):
                ran["profile"] = profiled(work / f"{key}.prof", work)
            got[key] = ran
        # From the command line on.
        for level in (14, 15):
            said, code = run(binary, work, "call Plain()", work / "out-V", f"-V{level}")
            said = said.replace(str(work), "WORK").partition("calling Plain()")[2]
            got[f"option-V{level}"] = f"{code} {said.partition('continuing in WORK')[0]}"
        for mode, (names, how, answer) in STOPS.items():
            script = ["debuggreedy", "set verbose=0"]
            for name in names.split():
                for when in range(1, places(name) + 1, 3):
                    line = 2 + when % 7
                    script += [f"echo \"\\n== {name} {when}\\n\"",
                               f"call feedkeys(repeat(\"{answer}\\<CR>\", 60) .. repeat(\"cont\\<CR>\", 3), 't')",
                               call("x", name, when, "", how.format(line=line, name=name), "breakdel *"),
                               "while getchar(1) | call getchar(0) | endwhile"]
            said, code = run(binary, work, "\n".join(script), work / f"out-{mode}")
            for part in said.split("== ")[1:]:
                head, _, rest = part.partition("\n")
                got[f"{mode}-{head}"] = rest.replace(str(work), "WORK")
            got[f"{mode}-end"] = code
    return got


def main() -> int:
    binary = Path(sys.argv[1] if sys.argv[1:] else ROOT / "build/reovim/bin/nvim").resolve()
    want, got = answers(Path(pinned_nvim()).resolve()), answers(binary)
    wrong = [key for key in want | got if want.get(key) != got.get(key)]
    for key in wrong[:10]:
        a, b = str(want.get(key)), str(got.get(key))
        at = next((i for i, pair in enumerate(zip(a, b)) if pair[0] != pair[1]), min(len(a), len(b)))
        print(f"{key}\n  nvim: {a[max(0, at - 150) : at + 150]!r}\n  rvim: {b[max(0, at - 150) : at + 150]!r}")
    if wrong:
        print(f"FAIL: {len(wrong)} of {len(want)}:", " ".join(wrong[:80]))
        return 1
    print(f"ok: {len(want)} runs of functions that are looked at from one of their lines on")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
