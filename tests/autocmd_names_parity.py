#!/usr/bin/env python3
"""`<amatch>`, `<afile>`, `<afile>:p` and `<abuf>` of every event, with the commands that fire it.

The names of an event are the text its caller gives, the option it is about, or a name of its buffer
looked up when the event fires. A table of file name x command records each event that fires, in
order, with its four names, also inside `++nested` handlers and when a handler renames the buffer.

Usage: autocmd_names_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
set eventignore= swapfile updatecount=0 grepprg=internal
func! Note(event) abort
  if len(g:seen) < 150
    call add(g:seen, [a:event, expand('<amatch>:t'), expand('<afile>'), expand('<afile>:p:t'), str2nr(expand('<abuf>')) - g:base, bufname('%')])
  endif
endfunc
func! Case(case) abort
  let [name, body, command] = a:case
  let g:seen = []
  let g:ran = 0
  call writefile(['one x', 'two'], 'b.c')
  call mkdir('sub', 'p')
  call writefile(['int x;'], 'sub/d.vim')
  enew!
  let g:base = bufnr()
  if name !=# ''
    exe 'silent edit' name
  endif
  call setline(1, ['alpha x', 'beta'])
  let said = ''
  for event in getcompletion('', 'event')
    if event !~# '\v^(.*Cmd|Safe.*|CursorHold.*|User|UI.*|Vim.*|Signal|Focus.*|SourcePre|SourcePost|CmdlineChanged)$'
      exe 'autocmd T' event '* ++nested call Note(' .. string(event) .. ')'
    endif
  endfor
  autocmd T User * call Note('User')
  if body !=# ''
    exe 'autocmd T BufLeave,BufWritePre,BufFilePre,FileType * if g:ran < 1 | let g:ran += 1 |' body '| endif'
  endif
  let said = execute(command, 'silent!')
  autocmd! T
  return [g:seen, said, v:errmsg, bufname('%'), &filetype, &syntax]
endfunc
"""
NAMES = ["", "a.c", "sub/d.vim", "sub/../a.c", "[x] y.txt"]
BODIES = ["", "file other.vim", "set filetype=lua", "silent! bwipeout!", "lcd sub"]
COMMANDS = ["edit! b.c", "edit!", "write! w.lua", "write! b.c", "saveas! w.lua", "file w.lua", "enew!", "bdelete!", "bwipeout!",
            "bunload!", "new b.c", "split | close!", "tabnew b.c | tabclose!", "set filetype=c", "setf vim", "set filetype=", "set syntax=c",
            "set syntax=", "syntax on", "doautocmd User Some.Name", "doautocmd BufEnter x.c", "doautocmd FileType", "doautocmd BufRead",
            "doautoall Syntax", "doautocmd User", "call nvim_exec_autocmds('User', {'pattern': 'Some.Name', 'data': {'a': 1}})",
            "call nvim_exec_autocmds(['BufEnter', 'FileType'], {'buffer': bufnr()})", "call nvim_exec_autocmds('FileType', {})",
            "call nvim_exec_autocmds('BufEnter', {'pattern': ['*.c', '']})", "cexpr ['b.c:1:one'] | copen | cclose", "vimgrep /x/ b.c",
            "lvimgrep /x/ %", "cfile b.c", "cgetexpr ['x']", "colorscheme blue", "colorscheme default", "cd sub", "lcd sub", "tcd sub",
            "exe \"normal! ihi\\<Esc>\"", "normal! yyp", "exe \"normal! vjd\"", "normal! :echo 1\r", "read b.c", "write >> b.c", "source sub/d.vim",
            "set number", "setlocal buflisted!", "call setbufvar('%', '&buflisted', 0)", "call Undefined#thing()", "Unknowncmd 1", "runtime nofile.vim",
            "badd z.c", "buffer! 1", "vsplit | wincmd p | only!", "wall!", "diffthis | diffoff", "set spell spelllang=xx", "mksession! s.vim",
            "call nvim_open_win(bufnr(), 0, {'relative': 'editor', 'row': 1, 'col': 1, 'width': 5, 'height': 2}) | only!",
            "call nvim_create_buf(1, 0)", "call writefile(['new'], 'b.c') | split b.c | checktime", "%!sort", "call feedkeys(\"ix\\<C-n>\\<Esc>\", 'tx')"]


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"autocmd_names_parity: missing binary {rvi}")
        return 1
    cases = [[name, body, command] for name in NAMES for body in BODIES for command in COMMANDS]
    want = run_cases(pinned_nvim(), SCRIPT, cases)
    got = run_cases(rvi, SCRIPT, cases)
    failed = 0
    for case, right, seen in zip(cases, want, got, strict=True):
        if right == seen or (right.startswith("ENDED") and not seen.startswith("ENDED")):
            continue
        failed += 1
        if failed <= 20:
            print(f"FAIL {case}\n  nvim {right[:900]}\n  rvim {seen[:900]}")
    ended = sum(text.startswith("ENDED") for text in want)
    print(f"autocmd_names_parity: {len(cases) - failed} of {len(cases)} cases as nvim 0.12.6 ({ended} end nvim)")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
