#!/usr/bin/env python3
"""Commands the editor runs itself (do_cmdline_cmd) act and fail as in nvim 0.12.6.

Every way in: foreach() with a command, nvim_command(), "+cmd", --cmd, -c, $VIMINIT, -t, `:sign jump`, a tag that is a
command, window and Normal mode keys, contexts and :syntax. Also what an error looks like when :execute, an autocommand and
a function are nested, and where the recursion stops.

usage: command_text_callers_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
let g:out = ['env ' .. get(g:, 'from_env', '-') .. ' pre ' .. get(g:, 'from_pre', '-')]
function! Note(name) abort
  call add(g:out, a:name .. ': ' .. join([winnr('$'), winnr(), fnamemodify(bufname(), ':t'), line('.'), col('.'), &buftype, bufnr('$') > 0, mode(1), v:errmsg]))
  let v:errmsg = ''
endfunction
function! Try(name, cmd) abort
  let l:caught = ''
  try
    execute a:cmd
  catch
    let l:caught = v:exception .. ' @ ' .. substitute(v:throwpoint, '\S*/', '', 'g')
  endtry
  call add(g:out, a:name .. ' caught: ' .. l:caught)
  call Note(a:name)
  redir => l:said
  execute 'silent! ' .. a:cmd
  redir END
  call add(g:out, a:name .. ' said: ' .. substitute(l:said, '\S*/', '', 'g'))
  call Note(a:name .. ' silent')
endfunction
let g:n = 0
for s:body in ['let g:n += v:val', '', 'let g:n += nope', 'throw "mine"', 'let s:body = "gone" | let g:n += 1', 'let g:n += 1 | bogus | let g:n += 10', "let g:n += 1\nlet g:n += 5", '" comment', 'call foreach([1, 2], "let g:n += v:val")', "\xff"]
  call Try('foreach ' .. s:body, 'call foreach([1, 2, 3], s:body)')
  call add(g:out, 'n=' .. g:n)
endfor
call Try('foreach null', 'call foreach([1, 2, 3], v:_null_string)')
call Try('foreach null dict', 'call foreach(#{a: 1}, v:_null_string)')
call Try('foreach string', 'call foreach("abc", "let g:n += len(v:val)")')
for s:cmd in ['', 'let g:n += 1', 'bogus', 'throw "x"', 'echoerr "y"', "let g:n += 1\nlet g:n += 1", 'echo nope', 'normal! :', 'execute "bogus"']
  call Try('api ' .. s:cmd, 'call nvim_command(s:cmd)')
  call add(g:out, 'n=' .. g:n)
endfor

" A command that is no text: the error of the wrong type does not end the function.
function! After(expr) abort
  let g:after = 'no'
  let g:got = eval(a:expr)
  let g:after = 'yes'
endfunction
for s:arg in ['[]', '{}', 'v:_null_string', '""', '1.5', 'function("tr")', '"normal! \<Esc>"', '"bogus"', '"let g:n += 1"']
  for s:name in ['assert_beeps', 'assert_nobeep', 'assert_fails']
    call Try(s:name .. s:arg, 'call After(' .. string(s:name .. '(' .. s:arg .. ')') .. ')')
    call add(g:out, join([g:after, string(get(g:, 'got', '-')), string(v:errors)]))
    let v:errors = []
  endfor
endfor

" An error under :execute, an autocommand and a function.
function! Inner(x) abort
  execute 'call foreach([1], ' .. string(a:x) .. ')'
endfunction
augroup nest
  autocmd User A execute 'call Inner("doautocmd User B")'
  autocmd User B call nvim_command('call Inner("let g:n += nope")')
  autocmd User R call Again()
augroup END
call Try('nested', 'doautocmd User A')
let g:depth = 0
function! Again() abort
  let g:depth += 1
  call nvim_command('call Again()')
endfunction
for s:max in [20, 60]
  let &maxfuncdepth = s:max
  let g:depth = 0
  call Try('function depth', 'call Again()')
  call add(g:out, 'depth ' .. g:depth)
endfor
set maxfuncdepth=1000
let g:depth = 0
call Try('command depth', 'call Again()')
call add(g:out, 'depth ' .. g:depth)
let g:depth = 0
let s:deep = 'let g:depth += 1 | execute s:deep'
call Try('execute depth', 'execute s:deep')
call add(g:out, 'depth ' .. g:depth)
let g:depth = 0
let g:body = 'let g:depth += 1 | call foreach([1], g:body)'
call Try('foreach depth', 'call foreach([1], g:body)')
call add(g:out, 'depth ' .. g:depth)

edit a.txt
for s:cmd in ['edit +3 b.txt', 'edit +/five b.txt', 'edit +bogus a.txt', 'split +let\ g:n=7|2 b.txt', 'buffer +2 a.txt', 'buffer +bogus b.txt',
      \ 'sbuffer +$ a.txt', 'bnext +4', 'view + b.txt', 'only']
  call Try(s:cmd, s:cmd)
endfor
call add(g:out, 'n=' .. g:n)
sign define one text=>>
call sign_place(5, '', 'one', 'a.txt', #{lnum: 4})
bdelete a.txt
call Try('sign jump', 'sign jump 5 file=a.txt')
set tags=tags
for s:tag in ['line', 'text', 'cmd', 'bad', 'missing', 'boom']
  call Try('tag ' .. s:tag, 'tag ' .. s:tag)
  call add(g:out, 'n=' .. g:n)
endfor
%bwipe!
edit b.txt
for s:keys in ["\<C-w>n", "3\<C-w>n", "2\<C-w>v", "\<C-w>c", "2\<C-w>q", "\<C-w>o", "\<C-w>z", "g&", "gUU", "ZX", "\<C-w>\<C-z>", "*", "g*", "\<C-]>"]
  let v:errmsg = ''
  silent! execute 'normal! ' .. s:keys
  call Note('keys ' .. strtrans(s:keys))
  call add(g:out, join(getline(1, 3), '/'))
endfor
%bwipe!
edit b.txt
silent! 1s/line/LINE/
silent! normal! g&
call add(g:out, join(getline(1, '$'), '/'))
"""
RUNS = {
    "plain": ([], {}),
    "options": (["--cmd", "let g:from_pre = 1 | bogus", "--cmd", "let g:from_pre += 1", "-c", "let g:n = 5"], {"VIMINIT": "let g:from_env = 1"}),
    "errors": (["--cmd", "throw 'early'", "-c", "bogus", "-c", "let g:n = 6"], {"VIMINIT": "let g:from_env = nope"}),
    "tag": (["-t", "text"], {}),
    "missing tag": (["-t", "nothing"], {}),
    "stdin": (["-"], {}),
}
END = "call writefile(g:out + [execute('messages'), 'n=' .. get(g:, 'n', '-'), bufname(), line('.')], 'result') | qa!"


def files(home: Path) -> None:
    (home / "a.txt").write_text("".join(f"line {i} five\n" if i == 5 else f"line {i}\n" for i in range(1, 9)))
    (home / "b.txt").write_text("".join(f"line b{i}\nfive\n" for i in range(1, 7)))
    (home / "tags").write_text(
        "bad\ta.txt\tnosuchcommand\nboom\ta.txt\tlet g:n = nope\ncmd\ta.txt\tlet g:n = 42 | 3\n"
        "line\ta.txt\t6\ntext\ta.txt\t/^line 7$/\n"
    )


def result(binary: Path, args: list[str], env: dict[str, str]) -> list[str]:
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(os.path.realpath(scratch))
        files(home)
        (home / "s.vim").write_bytes(SCRIPT.encode())
        command = [str(binary), "--headless", "-n", "-i", "NONE", "-u", "NONE" if "VIMINIT" not in env else "NORC", *args, "-c", "source s.vim", "-c", END]
        if "VIMINIT" in env:
            command = [part for part in command if part not in ("-u", "NORC")]
        done = subprocess.run(command, cwd=home, env={**editor_env(binary, scratch), **env}, input=b"from stdin\n", capture_output=True, timeout=120)
        path = home / "result"
        text = path.read_bytes().decode(errors="backslashreplace") if path.exists() else "(no result)"
        said = done.stderr.decode(errors="backslashreplace")
        return (f"exit {done.returncode}\n{text}\n{said}").replace(str(home), "HOME").replace("\r", "").splitlines()


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    total = failures = 0
    for name, (args, env) in RUNS.items():
        want, got = result(ORACLE, args, env), result(binary, args, env)
        total += len(want)
        if len(want) < 150:
            failures += 1
            print(f"FAIL {name}: nvim gave {len(want)} lines: {want[-5:]}")
        want, got = (lines + [""] * (max(len(want), len(got)) - len(lines)) for lines in (want, got))
        for expected, actual in zip(want, got):
            if expected != actual:
                failures += 1
                if failures <= 12:
                    print(f"FAIL {name}\n  nvim {expected[:300]!r}\n  rvim {actual[:300]!r}")
    print(f"FAIL: {failures} of {total} lines differ" if failures else f"PASS: {total} lines")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
