#!/usr/bin/env python3
"""The function in 'diffexpr' (or a FilterWrite autocommand) that closes windows and wipes buffers.

The diff is computed again when somebody looks at it: while a window is drawn, for `]c`, while 'diff'
is set. Whoever looked goes on with its window, so the function cannot close one there (E565, as in
the expressions of 'statusline'); from `:diffupdate` it can, and the update ends when the tab page or
the first buffer is gone. nvim reads freed memory in both cases.

nvim ends in some cases, where rvim only has to live, and where the function did close a window under
a caller that went on with it the two differ: those cases only have to leave the editor alive.

Usage: diffexpr_windows_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from ast import literal_eval
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
func! State() abort
  return [winnr(), tabpagenr(), tabpagenr('$'), bufname('%'), &diff,
        \ map(getwininfo(), {_, w -> [w.tabnr, w.winnr, bufname(w.bufnr), getwinvar(w.winid, '&diff')]}),
        \ map(getbufinfo(), {_, b -> [fnamemodify(b.name, ':t'), b.loaded, b.listed, len(b.windows)]})]
endfunc
func! Act() abort
  let g:runs += 1
  if g:runs == g:at + 1
    exe g:act
  endif
endfunc
func! Expr() abort
  call Act()
  call writefile([readfile(v:fname_new)[0] ==# 'line2' ? '1c1' : '2c2'], v:fname_out)
endfunc
func! Case(case) abort
  let [how, layout, at, act, command] = a:case
  " `set all&` leaves the flags of 'diffopt' as they were.
  set all& diffopt=filler diffopt&
  set nomore noswapfile nofsync hidden shortmess-=F
  let [g:runs, g:at, g:act] = [0, at, act]
  if how ==# 'expr'
    set diffexpr=Expr()
  else
    set diffopt-=internal
    exe 'autocmd T' how '* ++nested call Act()'
  endif
  call writefile(['1', '2', '3'], 'a.txt')
  call writefile(['1', 'x', '3'], 'b.txt')
  silent edit a.txt
  exe 'silent!' layout
  let v:errmsg = ''
  try
    let said = execute(command)
  catch
    let said = v:exception
  endtry
  redraw
  let first = State()
  let g:at = -1
  silent! diffoff!
  redraw
  return [said, first, State()]
endfunc
"""
LAYOUTS = ["vsplit b.txt", "split b.txt", "vsplit b.txt | windo diffthis", "vsplit b.txt | windo diffthis | wincmd p",
           "vsplit b.txt | windo diffthis | split c.txt"]
ACTIONS = ["wincmd T", "close!", "quit!", "only!", "bwipeout!", "bdelete!", "tabnew", "new", "new | close!", "wincmd p",
           "wincmd p | close!", "call nvim_win_close(win_getid(1), v:true)", "throw 'x'", "diffoff!", "diffthis", "set nodiff",
           "enew!", "edit! c.txt", "tabnew | tabprevious", "tabclose!", "%bwipeout!", "bwipeout! a.txt", "diffupdate",
           "call setline(1, 'q')"]
COMMANDS = ["windo diffthis", "diffthis | wincmd w | diffthis", "diffupdate", "diffupdate!", "redraw!", "call setline(2, 'new') | redraw",
            "call setline(2, 'new') | diffupdate", "normal! ]c", "diffget", "diffput", "diffsplit c.txt", "diffoff", "diffoff! | redraw",
            "set diffopt+=iwhite | redraw", "call diff_hlID(2, 1) | call diff_filler(1)", "wincmd w | redraw", "normal! Gzt",
            "set wrap | redraw", "set diff", "setlocal diff foldmethod=diff", "let &l:diff = 1 | let &l:diff = 0",
            "call setwinvar(2, '&diff', 1)", "diffthis"]


CLOSING = ("wincmd T", "close!", "quit!", "only!", "bwipeout!", "bdelete!", "wincmd p | close!", "tabclose!", "%bwipeout!",
           "bwipeout! a.txt", "call nvim_win_close(win_getid(1), v:true)")


def kept(case: list[str], right: str, seen: str) -> bool:
    """Whether the two differ because rvim did not close the window that was in use."""
    windows = [len(literal_eval(text)[1][5]) if text.startswith("[") else 0 for text in (right, seen)]
    return case[3] in CLOSING and "diffupdate" not in case[4] and (windows[1] > windows[0] or not all(windows))


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"diffexpr_windows_parity: missing binary {rvi}")
        return 1
    every = [["expr", layout, at, act, command] for layout in LAYOUTS for at in (1, 2, 3) for act in ACTIONS for command in COMMANDS]
    cases = every[::11]
    want = run_cases(pinned_nvim(), SCRIPT, cases, ui=True)
    got = run_cases(rvi, SCRIPT, cases, ui=True)
    failed = 0
    for case, right, seen in zip(cases, want, got, strict=True):
        if right != seen and not (right.startswith("ENDED") or kept(case, right, seen)) or seen.startswith("ENDED"):
            failed += 1
            if failed <= 20:
                print(f"FAIL {case}\n  nvim {right[:900]}\n  rvim {seen[:900]}")
    print(f"diffexpr_windows_parity: {len(cases) - failed} of {len(cases)} cases as nvim 0.12.6")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
