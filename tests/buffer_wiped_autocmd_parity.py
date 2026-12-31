#!/usr/bin/env python3
"""The autocommands of a session stay when one of them wipes out the buffer that a command works on.

`:w name` in a buffer without a name runs BufDelete and BufWipeout for it. An autocommand that then
wipes the buffer out freed it before its buffer-local autocommands were removed by its number, which
was read as 0 from the freed buffer: the mark of all autocommands that are for no single buffer.

A table of event x what its autocommand does x command, in a buffer without a name and in a.txt.
Each case records the messages, the buffers and windows, the files, and which autocommands are left:
global ones, those of the buffer and those of another buffer.

nvim itself reads freed memory in some cases and may crash there; rvim only has to live.

Usage: buffer_wiped_autocmd_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
augroup Kept
  autocmd User Global let g:fired += 1
  autocmd BufEnter,BufRead,FileType * let g:fired += 1
augroup END
func! Kept() abort
  let left = nvim_get_autocmds({'group': 'Kept'})
  return [len(left), len(filter(copy(left), 'v:val.buflocal')), exists('#Kept#User#Global'), exists('#Kept#BufEnter#*')]
endfunc
func! Case(case) abort
  let [name, event, nested, body, command] = a:case
  let g:fired = 0
  call writefile(['b1', 'b2'], 'b.txt')
  silent edit b.txt
  let other = bufnr()
  augroup Kept
    autocmd! CursorHold
    autocmd CursorHold <buffer> let g:fired += 1
  augroup END
  if name ==# ''
    enew
  else
    exe 'silent edit' name
  endif
  let first = bufnr()
  autocmd Kept CursorHold <buffer> let g:fired += 1
  call setline(1, ['one', 'two'])
  let g:ran = 0
  exe 'autocmd T' event '*' nested 'if g:ran < 1 | let g:ran += 1 |' body '| endif'
  let said = execute(command, 'silent!')
  autocmd! T
  let error = v:errmsg
  doautocmd User Global
  let kept = Kept()
  let files = map(sort(readdir('.')), {_, f -> [f, isdirectory(f) ? 0 : readfile(f)]})
  let buffers = map(getbufinfo(), {_, b -> [b.bufnr - other, b.name, b.changed, b.loaded, b.listed, b.linecount]})
  let state = [g:ran, said, bufnr() - other, bufname('%'), winnr('$'), buffers, files, error, kept, g:fired > 0,
        \ bufexists(first), len(nvim_get_autocmds({'group': 'Kept', 'event': 'CursorHold'}))]
  autocmd! Kept CursorHold
  return state
endfunc
"""
NAMES = ["", "a.txt"]
EVENTS = ["BufDelete", "BufWipeout", "BufUnload", "BufNew", "BufAdd", "BufLeave", "BufEnter", "BufHidden", "BufWinLeave",
          "BufFilePre", "BufFilePost", "BufWritePre", "BufWritePost", "BufReadPre", "BufReadPost", "FileType", "Syntax", "OptionSet"]
BODIES = ["bwipeout!", "exe 'silent! bwipeout!' first", "call nvim_buf_delete(0, {'force': v:true})", "%bwipeout!", "bwipeout! b.txt",
          "bwipeout! | enew!", "bdelete!", "enew! | exe 'bwipeout!' bufnr('#')"]
COMMANDS = ["write! w.txt", "write w.txt", "saveas! w.txt", "file w.txt", "write! b.txt", "saveas! b.txt", "edit! w.txt", "edit! b.txt",
            "enew!", "bwipeout!", "bdelete!", "bunload!", "buffer! b.txt", "new", "read b.txt", "write >> b.txt", "wall!", "edit!",
            "call nvim_buf_set_name(0, 'w.txt')", "call nvim_buf_delete(0, {'force': v:true})", "call nvim_buf_delete(0, {'unload': v:true})",
            "bwipeout! b.txt", "setfiletype vim", "close!", "set nobuflisted", "set buflisted!",
            "call setbufvar('', '&buflisted', 0)", "call nvim_set_option_value('buflisted', v:false, {'buf': bufnr()})",
            "set nobuflisted buflisted", "set filetype=c syntax=vim", "doautocmd BufWipeout", "doautocmd BufDelete",
            "call nvim_exec_autocmds('BufWipeout', {'buffer': bufnr()})", "set modified! readonly!"]
# `:edit` looks its windows and buffers up again after each event: these close or change windows too.
WINDOW_BODIES = ["close!", "only!", "split", "wincmd p", "tabonly! | tabnew", "setlocal scrolloff=2 | bwipeout! b.txt"]
EDIT_COMMANDS = ["edit! +2 b.txt", "edit! +call\\ append(0,v:swapcommand) w.txt", "split b.txt", "split | edit! b.txt",
                 "setlocal scrolloff=1 | edit! b.txt", "drop b.txt", "view! b.txt", "find! b.txt", "badd +2 b.txt", "balt b.txt"]


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"buffer_wiped_autocmd_parity: missing binary {rvi}")
        return 1
    cases = [[name, event, nested, body.replace("first", "bufnr()") if "first" in body else body, command]
             for name in NAMES for event in EVENTS for nested in ("", "++nested") for body in BODIES for command in COMMANDS]
    # Every fifth case: each event meets each command with some of the bodies.
    cases = cases[::5]
    cases += [[name, event, nested, body, command] for name in NAMES for event in EVENTS for nested in ("", "++nested")
              for body in WINDOW_BODIES for command in EDIT_COMMANDS][::3]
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
    print(f"buffer_wiped_autocmd_parity: {len(cases) - failed} of {len(cases)} cases as nvim 0.12.6 ({ended} end nvim)")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
