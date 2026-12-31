#!/usr/bin/env python3
"""Window and buffer commands go on as in nvim when an autocommand takes a window or a buffer away.

Each case has the files a and b in two windows and c in a second tab page, one autocommand that runs
once in the middle of the command, and the command. The messages, the layout of every tab page and
the buffers are compared afterwards.
"""

import json
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path

from _editor_env import editor_env, oracle_path

EVENTS = [
    "BufLeave", "WinLeave", "BufWinLeave", "BufHidden", "BufUnload", "BufDelete", "BufWipeout", "BufNew", "BufAdd",
    "BufReadPre", "BufReadPost", "BufEnter", "WinEnter", "WinNew", "WinNewPre", "WinClosed", "BufFilePre", "BufFilePost", "TabLeave", "TabEnter",
    "TabClosed", "TabNew", "none",
]  # fmt: skip
ACTIONS = [
    "let g:seen = [bufnr(), winnr(), expand('<afile>')]", "close", "only", "wincmd p | close", "split", "bwipeout! a", "bwipeout! b",
    "buffer c", "tabclose", "enew", "file taken",
]  # fmt: skip
# nvim itself never ends with these.
ENDLESS = [("BufReadPre", "tabclose"), ("BufReadPost", "tabclose"), ("BufEnter", "tabclose")]
# nvim reads the buffer that the autocommand of the split has freed.
FREED = ("bwipeout! b", "sbuffer b")
COMMANDS = [
    "split", "vsplit d", "new", "vnew", "only", "close", "quit", "quit!", "wincmd p", "wincmd T", "wincmd H", "wincmd x",
    "wincmd ^", "wincmd f", "wincmd P", "wincmd o", "wincmd c", "wincmd q", "wincmd n", "wincmd W", "wincmd 2w", "buffer c", "sbuffer b",
    "buffer nofile", "buffer [ab]", "bnext", "bdelete", "bdelete b", "bdelete nofile", "bwipeout", "bwipeout b", "bunload a", "3bdelete",
    "edit d", "edit #", "file e", "file b", "0file", "saveas! f", "ball", "sball", "tab sball", "tabnew", "tabclose", "tabonly", "tabmove 0",
    "vimgrep /x/j d c", "call bufadd('g')", "call bufload(bufadd('d'))", "call win_execute(win_getid(1), 'close')", "call win_gotoid(win_getid(2))",
    "call win_splitmove(win_getid(1), win_getid(2))", "call nvim_win_set_buf(0, bufadd('d'))", "call nvim_win_close(win_getid(2), v:true)",
    "call nvim_set_current_win(win_getid(2))", "call nvim_buf_delete(bufnr('b'), {'force': v:true})", "call win_move_separator(0, 3)",
    "call nvim_open_win(bufnr('c'), v:true, {'relative': 'editor', 'row': 1, 'col': 1, 'width': 9, 'height': 3})",
]  # fmt: skip
# What a buffer without a file is called, and the messages that name buffers.
PLAIN = [
    "ls!", "file", "2file", "copen | file | ls", "lopen | file", "lgetexpr 'a:1:x' | lopen | file | ls!", "enew | file | ls", "setlocal buftype=nofile | file | ls",
    "enew | setlocal buftype=nofile | file | ls", "enew | setlocal buftype=prompt | file | ls", "enew | setlocal buftype=acwrite | file | ls",
    "setlocal modified | bdelete", "setlocal modified nohidden | buffer c", "setlocal modified nohidden | only | edit d", "setlocal modified | tabs",
    "bwipeout a b", "bwipeout 99", "buffer 99", "bdelete x*", "sbuffer *", "file c", "file ./a", "file sub/../a", "edit sub/../b", "edit ./a", "let @/ = 'x' | vimgrep // * | ls!",
    "set laststatus=2 statusline=%f\\ %F\\ %t\\ %a\\ %P | redrawstatus | echo nvim_eval_statusline(&stl, {})", "enew | echo nvim_eval_statusline('%f %F %t %a %P', {})",
    "copen | echo nvim_eval_statusline('%f %t %a %P', {})", "keepalt edit d | echo bufname('#')", "edit d | echo bufname('#')", "call setline(1, range(9)) | setlocal noeol nofixeol | call nvim_open_term(0, {})",
    "call setline(1, ['a', '', \"b\\nc\"]) | call nvim_open_term(0, {}) | sleep 200m | echo getline(1, '$')",
    "call nvim_open_term(0, {}) | sleep 200m | echo getline(1, '$')", "call nvim_open_term(nvim_create_buf(v:false, v:true), {})",
    "saveas! f | ls", "write g | ls | echo bufname('#')", "write! b", "update", "recover", "set title | redraw | echo v:progname != ''",
    "echo nvim_eval_statusline(' %a', {'use_winbar': v:true})", "wincmd v | wincmd = | resize 5 | echo winlayout()", "botright cwindow | ls!",
    "lgetexpr 'a:1:x' | tab split | lopen | tabclose | ls! | echo getbufinfo('%')[0].windows == [win_getid()]",
    "lgetexpr 'a:1:x' | lopen | wincmd p | tab split | lopen | 2wincmd w | tabclose | ls!",
    "tab split | lgetexpr 'a:1:x' | lopen | tabnext | 2tabclose | ls!", "lgetexpr 'a:1:x' | tab split | lopen | tabonly | ls! | tabclose 2 | ls!",
]  # fmt: skip
SCRIPT = r"""
set nofsync noswapfile hidden shortmess=aoOTI
let g:clipboard = {'name': 'fake', 'copy': {'+': {l,t->0}, '*': {l,t->0}}, 'paste': {'+': {->[]}, '*': {->[]}}, 'cache_enabled': 0}
func State() abort
  let tabs = [tabpagenr(), winnr(), map(getwininfo(), '[v:val.tabnr, v:val.winnr, v:val.bufnr, v:val.width, v:val.height]')]
  return [tabs, map(getbufinfo(), '[v:val.bufnr, fnamemodify(v:val.name, ":t"), v:val.listed, v:val.loaded, v:val.hidden, len(v:val.windows), v:val.changed]'), bufname('#'), get(g:, 'seen', '')]
endfunc
let s:part = json_decode(join(readfile('../part'), ''))
for [s:event, s:action, s:command] in s:part
  augroup once
    autocmd!
  augroup END
  silent! %argdelete
  silent! unlet g:seen
  set nomodified laststatus=2 statusline= title&
  silent! tabonly!
  silent! only!
  silent! enew!
  silent! %bwipeout!
  call setqflist([], 'f')
  silent edit a
  silent split b
  silent tabedit c
  silent tabfirst
  if s:event !=# 'none'
    exe 'augroup once'
    exe 'autocmd' s:event '* ++once ++nested' s:action
    exe 'augroup END'
  endif
  let s:text = ''
  let v:errmsg = ''
  try
    let s:text = execute(s:command, 'silent!')
    " :vimgrep names the file it reads each time that the clock shows another second.
    if s:command =~# "vimgrep"
      let s:text = substitute(s:text, "\\n\\f\\+\\ze\\(\\n\\|$\\)", "", "g")
    endif
  catch
    let s:text = 'caught ' .. v:exception
  endtry
  call writefile([substitute(string([s:event, s:action, s:command, s:text, v:errmsg, State()]), "\n", '\\n', 'g')], '../out', 'aS')
endfor
qa!
"""


def run_part(binary: str, home: Path, part: list[list[str]]) -> list[str]:
    work = home / "w"
    (work / "sub").mkdir(parents=True)
    for name in "abcd":
        (work / name).write_text(f"{name} x\nsecond\n")
    (home / "t.vim").write_text(SCRIPT)
    (home / "part").write_text(json.dumps(part))
    (home / "out").write_text("")
    try:
        done = subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "--headless", "-S", "../t.vim"],
            cwd=work, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
        )  # fmt: skip
        end = f"exit {done.returncode}"
    except subprocess.TimeoutExpired:
        end = "still running"
    lines = (home / "out").read_text().splitlines()
    shutil.rmtree(home)
    return [*lines, f"{part[0][:2]} {end}"]


def run(binary: str, top: Path, parts: list[list[list[str]]]) -> list[list[str]]:
    """The two editors get the same paths, as a name like b is also looked for in the directories."""
    with ThreadPoolExecutor(4) as pool:
        return list(pool.map(lambda job: run_part(binary, top / str(job[0]), job[1]), enumerate(parts)))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    parts = [
        [[event, action, command] for command in COMMANDS if (action, command) != FREED] for event in EVENTS[:-1] for action in ACTIONS if (event, action) not in ENDLESS
    ]  # fmt: skip
    parts.append([["none", "", command] for command in COMMANDS + PLAIN])
    with tempfile.TemporaryDirectory() as tmp:
        top = Path(tmp).resolve()
        ours, theirs = run(rvim, top, parts), run(str(oracle_path()), top, parts)
    failures = [
        pair for ours_part, theirs_part in zip(ours, theirs) for pair in zip_longest(ours_part, theirs_part, fillvalue="") if pair[0] != pair[1]
    ]  # fmt: skip
    results = sum(map(len, theirs))
    for got, want in failures[:12]:
        print(f"FAIL\n  rvim {got[:900]}\n  nvim {want[:900]}")
    print(f"window and buffer commands: {sum(map(len, parts))} cases, {results} results, {len(failures)} differ")
    return bool(failures) or results < 12000


if __name__ == "__main__":
    sys.exit(main())
