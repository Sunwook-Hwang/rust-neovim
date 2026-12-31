#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of the texts that the editor puts in v: variables, and of what it reads from them.

usage: vim_variable_texts_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SCRIPT = r"""
set nomore noswapfile
let g:out = []
func Log(...)
  call add(g:out, string(a:000))
endfunc

" The locale and the program.
call Log(v:lang, v:ctype, v:lc_time, v:collate, type(v:progpath), v:progpath =~ '^/', v:progname ==# $TEXTS_NAME)
language messages C
call Log(v:lang)

" 'option' values around OptionSet, which see nothing afterwards.
au OptionSet * call Log(expand('<amatch>'), v:option_new, v:option_old, v:option_oldlocal, v:option_oldglobal, v:option_type, v:option_command)
set shiftwidth=3 | setlocal shiftwidth=4 | setglobal shiftwidth=5 | set wrap! | setlocal comments= | set path=a,b
au! OptionSet
call Log(v:option_new, v:option_old, v:option_type, v:option_command)

" Exceptions inside of each other.
try
  throw 'one'
catch
  call Log(v:exception, v:throwpoint =~ 'line \d\+$')
  try
    throw ''
  catch
    call Log(v:exception, empty(v:throwpoint))
  endtry
  call Log(v:exception, empty(v:throwpoint))
endtry
call Log(v:exception, v:throwpoint)

" Folds.
call setline(1, ['/* one */', 'two', 'three', 'four'])
2,3fold | 1,3fold
call Log(foldtextresult(1))
set foldtext=string([v:foldstart,v:foldend,v:folddashes,v:foldlevel])
call Log(foldtextresult(1), v:folddashes)
normal! zE

" readdir() with v:val and with an argument, inside of another v:val.
call mkdir('d/sub', 'p') | call writefile([], 'd/a') | call writefile([], 'd/b')
call Log(map([1, 2], {_, n -> readdir('d', {name -> name != 'a'})}), map(['x'], 'readdir("d", "v:val == ''a'' ? -1 : 1") + [v:val]'))
call Log(readdir('d', 'v:val < "b"'), readdir('d', 0))
try
  call Log(readdir('d', {n -> []}))
catch
  call Log(v:exception, exists('v:val'))
endtry

" Warnings, the message about a readonly file, and the command for a swap file.
new | set readonly
let v:warningmsg = ''
call setline(1, 'x')
call Log(v:warningmsg)
au BufReadPre,BufRead f* call Log(expand('<amatch>:t'), v:swapcommand)
call writefile(['1', '2', '3'], 'f1') | call writefile(['1'], 'f2')
set nomodified
edit +2 f1 | edit +/3 f1 | edit! f2
call Log(v:swapcommand)

" The session, the environment of a job, and the end.
let v:this_session = 'before'
mksession! s.vim
call Log(fnamemodify(v:this_session, ':t'))
call jobwait([jobstart(['sh', '-c', 'echo "$NVIM" > server'])])
call Log(readfile('server') ==# [v:servername])
au QuitPre * call Log('quit', v:exitreason)
au ExitPre * call Log('exit', v:exitreason) | call writefile(g:out, $TEXTS_OUT)
au VimLeave * call Log('leave', v:exitreason) | call writefile(g:out, $TEXTS_OUT)
new | quit
call Log(v:exitreason)
qall!
"""


# OptionSet stays quiet until the editor has started, so the script comes after that.
def run(binary, directory, name):
    work = directory / name
    work.mkdir()
    script, out = directory / "texts.vim", work / "out"
    script.write_text(SCRIPT)
    env = editor_env(binary) | {"TEXTS_OUT": str(out), "TEXTS_NAME": Path(binary).name, "NVIM_LOG_FILE": str(directory / "log")}
    start = (f"lua vim.schedule(function() local ok, message = pcall(vim.cmd.source, '{script}') "
             "if not ok then vim.fn.writefile({message}, vim.env.TEXTS_OUT) vim.cmd('cquit') end end)")
    done = subprocess.run([binary, "--clean", "--headless", "-n", "-c", start], cwd=work, env=env,
                          capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
    assert out.exists(), f"{name} rc={done.returncode}\n{done.stderr}"
    return out.read_text().splitlines()


def main():
    with tempfile.TemporaryDirectory() as directory:
        directory = Path(directory)
        want = run(str(pinned_nvim()), directory, "nvim")
        got = run(str(Path(sys.argv[1]).resolve()), directory, "rvim")
    print("\n".join(want)) if "-v" in sys.argv else None
    assert len(want) > 25, want
    wrong = [f" nvim {a}\n rvim {b}" for a, b in zip(want, got, strict=False) if a != b]
    assert not wrong and len(want) == len(got), "\n".join(wrong or [str(want), str(got)])
    print(f"vim_variable_texts_parity: OK ({len(want)} rows)")


if __name__ == "__main__":
    main()
