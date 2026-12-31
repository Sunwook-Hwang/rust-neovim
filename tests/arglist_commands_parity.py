#!/usr/bin/env python3
"""The argument list commands and functions leave the lists, the index and the errors of nvim.

Each case starts with three arguments and runs a few commands. What the lists of all windows hold is
compared after each command, and also what an autocommand sees of a list while it grows.
"""

import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

from _editor_env import editor_env, oracle_path

FIRST = [
    "argadd x y", "0argadd x y", "$argadd x\\ 1 `=\"y\"`", "2argadd c", "argadd", "argedit x", "argedit x y | next",
    "arglocal", "arglocal x y", "arglocal | split", "split | arglocal | argadd z", "argglobal", "argglobal x",
    "argdelete b", "argdelete *", "argdelete nothing", "2argdelete", "1,2argdelete", "%argdelete", "argdelete [", "9argdelete",
    "next", "next x y z", "2next", "last", "argument 2", "argument 9", "previous", "rewind", "snext", "sargument 3",
    "argadd ./a b ../w/c | argdedupe", "last | argadd ./a ./c | argdedupe", "argadd nofile*", "args", "args x y", "args nofile*",
    "2 | setlocal nohidden modified | next", "set hidden | last", "file renamed | next", "edit other | file renamed | argadd",
    "argdo let g:out += [expand('%')]", "2,3argdo file %.n", "args ## x", "argadd ## | args", "tab all", "all", "drop b", "drop x y", "tab drop c",
    "tabedit c | tabfirst | drop c", "split b | tabedit x | drop b c", "tabedit c | tabfirst | tab drop c", "tabedit y | tabfirst | drop y",
    "edit x | b# | argadd # | bwipe! a", "cd sub | argadd s1 | args", "lcd sub | args", "let g:grow = 1 | argadd x y", "let g:grow = 1 | 0argadd x y z q",
    "let g:grow = 1 | args x y", "let g:change = 1 | argadd x y", "let g:change = 1 | args x", "let g:close = 1 | arglocal x y",
]  # fmt: skip
SECOND = ["", "argadd q", "next", "argdelete b", "argglobal", "arglocal | argdelete a", "wincmd w | args", "close", "sprevious"]
SCRIPT = r"""
let g:out = []
func Lists()
  let r = [argc(), argidx(), arglistid(), argv(), argc(-1), argv(-1, -1), argv(0), argv(1, -1), argv(7), argv(-3), arglistid(9), argc(9), argv(-1, 9), bufname('%'), &modified]
  for t in range(1, tabpagenr('$'))
    call add(r, map(range(1, tabpagewinnr(t, '$')), {_, w -> [bufname(tabpagebuflist(t)[w - 1]), arglistid(w, t), argc(win_getid(w, t)), argv(-1, win_getid(w, t))]}))
  endfor
  return r + [expand('##'), getcompletion('argdelete ', 'cmdline'), statusline#none()]
endfunc
func statusline#none()
  return nvim_eval_statusline('%a', {}).str
endfunc
func Added()
  if get(g:, 'grow')
    call add(g:out, ['added', expand('<afile>'), argc(), argidx(), argv(), getwinvar(0, '&buftype')])
  endif
  if get(g:, 'change')
    try | argadd changed | catch | call add(g:out, v:exception) | endtry
    try | arglocal | catch | call add(g:out, v:exception) | endtry
  endif
  if get(g:, 'close')
    try | split | close | catch | call add(g:out, v:exception) | endtry
  endif
endfunc
autocmd BufAdd * call Added()
for s:case in readfile('../cases')
  let g:grow = 0 | let g:change = 0 | let g:close = 0
  silent! tabonly! | silent! only! | silent! %bwipe! | set hidden& | exe 'cd' g:here | silent! argglobal
  silent! %argdelete | args a b c
  let s:n = 0
  for s:command in split(s:case, "\t")
    let s:n += 1
    try
      let s:text = execute(s:command)
    catch
      let s:text = v:exception
    endtry
    call add(g:out, [s:command, s:text, Lists()])
  endfor
endfor
exe 'cd' g:here | silent! tabonly! | silent! only! | silent! argglobal | args a b\ 1 c | split | arglocal x y | tabnew | set sessionoptions=buffers,tabpages,curdir
mksession! s.vim
call add(g:out, filter(readfile('s.vim'), 'v:val =~ "^\\S*arg"'))
argglobal | args a b | wshada! ../s.shada
call writefile(map(g:out, 'substitute(string(v:val), "\n", "\\\\n", "g")'), '../out')
qa!
"""
STARTUP = "call writefile([string([argc(), argidx(), argv(), v:argf, arglistid(), map(getbufinfo(), 'v:val.name'), winnr('$'), tabpagenr('$')])], '../start', 'a')"


def run(binary: str, cases: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        work = home / "w"
        (work / "sub").mkdir(parents=True)
        for name in ("a", "b", "c"):
            (work / name).write_text(f"{name}\n")
        (home / "t.vim").write_text(SCRIPT)
        (home / "cases").write_text("\n".join(cases) + "\n")

        def edit(*arguments: str) -> None:
            subprocess.run(
                [binary, "--clean", "-i", "NONE", "-n", "--headless", *arguments],
                cwd=work, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
            )  # fmt: skip

        edit("--cmd", "let g:here = getcwd()", "-S", "../t.vim")
        for files in (["a", "b"], ["-o", "a", "b", "c"], ["-O2", "a", "b", "c"], ["-p", "./a", "sub/../b"], ["-d", "sub", "a"], ["-d", "a", "sub"], ["--", "-x"], []):
            edit("-c", STARTUP, "-c", "qa!", *files)
        lines = (home / "out").read_text().splitlines() + (home / "start").read_text().splitlines()
        return [line.replace(str(home), "HOME") for line in lines]


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    cases = [f"{first}\t{second}" for first, second in product(FIRST, SECOND)]
    ours, theirs = run(rvim, cases), run(str(oracle_path()), cases)
    for error in ("E1156", "E163", "E165", "E480"):
        assert any(error in line for line in theirs), f"no case gives {error}"
    assert sum("['added'" in line for line in theirs) > 20
    failures = [(o, t) for o, t in zip(ours, theirs) if o != t]
    for got, want in failures[:12]:
        print(f"FAIL\n  rvim {got[:900]}\n  nvim {want[:900]}")
    print(f"argument lists: {len(cases)} cases, {len(theirs)} results, {len(failures)} differ")
    return bool(failures) or len(ours) != len(theirs)


if __name__ == "__main__":
    sys.exit(main())
