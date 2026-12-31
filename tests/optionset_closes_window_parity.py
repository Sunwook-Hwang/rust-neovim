#!/usr/bin/env python3
"""A window that an OptionSet autocommand closes while a command still sets options in it.

`:diffthis`, `:diffoff`, `:diffsplit` and `:diffpatch` set 'diff' and 'scrollopt', which runs the
OptionSet autocommands, and went on with the closed window: the editor crashed (nvim does too). The
error for a buffer that is not in diff mode is here as well: it was cut after the buffer.

`:tabclose` in a floating window that stays open, with a changed buffer or as the window of the
autocommands, tried to close it for ever, in nvim too.

An autocommand that runs in the window made for a hidden buffer, goes to another window and fails
there took that window away, in nvim too: what is left is compared with what a silent failure leaves.

nvim goes on with freed windows in some cases, so rvim only has to live where nvim ends or hangs.

Usage: optionset_closes_window_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim, wrong_rows

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
func! State() abort
  redraw
  return [winnr(), tabpagenr(), tabpagenr('$'), bufname('%'), bufname(winbufnr(0)), &diff, &scrollbind, &foldmethod, &scrollopt,
        \ map(getwininfo(), {_, w -> [w.tabnr, w.winnr, bufname(w.bufnr), getwinvar(w.winid, '&diff')]}),
        \ map(getbufinfo(), {_, b -> [fnamemodify(b.name, ':t'), b.loaded, b.listed, len(b.windows)]})]
endfunc
func! Case(case) abort
  let [hidden, layout, before, nested, body, command] = a:case
  set all&
  set nomore noswapfile nofsync hidden shortmess-=F
  call writefile(['1', '2', '3'], 'a.txt')
  call writefile(['1', 'x', '3'], 'b.txt')
  call writefile(['1', '2', '4'], 'c.txt')
  silent edit a.txt
  let &l:bufhidden = hidden
  exe 'silent' layout
  exe 'silent!' before
  let g:count = 0
  exe 'autocmd T OptionSet *' nested 'let g:count += 1 | if g:count == 1 |' body '| endif'
  let v:errmsg = ''
  try
    let said = execute(command)
  catch
    let said = v:exception
  endtry
  autocmd! T
  let first = State()
  let error = v:errmsg
  let v:errmsg = ''
  silent! edit c.txt
  silent! wincmd w
  let after = [v:errmsg, State()]
  silent! diffoff!
  return [g:count, said, error, first, after]
endfunc
"""
LAYOUTS = ["split b.txt | wincmd p", "split b.txt", "edit a.txt", "tabnew b.txt | tabprevious"]
BODIES = ["quit!", "close!", "wincmd p | close!", "only!", "bwipeout!", "bdelete!", "bunload!", "tabclose!", "%bwipeout!",
          "call nvim_win_close(0, v:true)", "call nvim_buf_delete(0, {'force': v:true})", "let g:x = 1"]
COMMANDS = ["diffthis", "windo diffthis", "tabdo diffthis", "diffsplit c.txt", "vertical diffsplit b.txt", "diffoff", "diffoff!",
            "windo diffoff", "set diff", "setlocal nodiff", "set scrollopt+=hor", "set wrap! scrollbind", "windo set number",
            "call setwinvar(0, '&number', 1)", "call setwinvar(winnr('#'), '&number', 1)", "call settabwinvar(1, 1, '&number', 1)",
            "call setbufvar('b.txt', '&textwidth', 5)", "call nvim_set_option_value('number', v:true, {'win': win_getid()})",
            "call nvim_set_option_value('textwidth', 5, {'buf': bufnr('b.txt')})", "bufdo set number", "argdo set number",
            "setlocal number foldmethod=indent", "set all&", "copen", "pedit c.txt", "view c.txt",
            "call setqflist([{'text': 'x'}]) | cwindow", "call setloclist(0, [{'text': 'x'}]) | lopen", "call feedkeys('q:', 'xt')",
            "setfiletype vim", "set filetype=vim syntax=c", "set spell spelllang=en", "set background=light",
            "set fileformat=dos fileencoding=latin1", "set readonly nomodifiable", "set buftype=nofile", "set bufhidden=wipe",
            "call nvim_open_win(bufnr('b.txt'), v:true, {'split': 'left'})",
            "call nvim_open_win(0, v:false, {'relative': 'editor', 'width': 5, 'height': 2, 'row': 1, 'col': 1, 'style': 'minimal'})"]
HIDDEN = ["call setbufvar('b.txt', '&textwidth', 5)", "call nvim_set_option_value('textwidth', 5, {'buf': bufnr('b.txt')})",
          "call setbufvar('b.txt', '&number', 1)"]
FLOAT = ("tabnew | set nohidden | call nvim_open_win(nvim_create_buf(v:true, v:false), v:true, "
         "{'relative': 'editor', 'row': 1, 'col': 1, 'width': 5, 'height': 2}) | call setline(1, 'x')")


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"optionset_closes_window_parity: missing binary {rvi}")
        return 1
    cases = [[hidden, layout, before, nested, body, command]
             for hidden in ("", "unload", "wipe", "delete") for layout in LAYOUTS for before in ("", "windo diffthis")
             for nested in ("", "++nested") for body in BODIES for command in COMMANDS][::29]
    cases += [["", LAYOUTS[0], before, "", "", f"diff{what} {name}"] for before in ("", "diffthis", "windo diffthis | wincmd p")
              for what in ("put", "get") for name in ("a.txt", "b.txt", "zz9", "1", "2", "99", "é", "")]
    # nvim hangs here, so it is not asked.
    floats = [["", layout, FLOAT, "", "", command] for layout in LAYOUTS for command in ("tabclose", "tabclose | tabclose", "windo tabclose")]
    floats += [["wipe", LAYOUTS[3], "", "++nested", "tabclose!", "call nvim_set_option_value('textwidth', 5, {'buf': bufnr('b.txt')})"]]
    for case, seen in zip(floats, run_cases(rvi, SCRIPT, floats, ui=True), strict=True):
        if seen.startswith("ENDED"):
            print(f"FAIL {case}\n  rvim {seen}")
            return 1
    fails = [[[hidden, layout, before, "++nested", f"{go} | {fail}", command] for fail in ("throw 'x'", "let g:x = 1")]
             for hidden in ("", "wipe") for layout in LAYOUTS for before in ("", "windo diffthis")
             for go in ("wincmd p", "wincmd w", "tabnext", "split c.txt", "tabnew", "quit!") for command in HIDDEN]
    seen = [eval(text) if text.startswith("[") else text  # noqa: S307
            for text in run_cases(rvi, SCRIPT, [case for pair in fails for case in pair], ui=True)]
    for pair, thrown, silent in zip(fails, seen[::2], seen[1::2], strict=True):
        if thrown[3:] != silent[3:]:
            print(f"FAIL {pair[0]}\n  after the exception {thrown[3:]}\n  without it {silent[3:]}")
            return 1
    want = run_cases(pinned_nvim(), SCRIPT, cases, ui=True)
    got = run_cases(rvi, SCRIPT, cases, ui=True)
    why = "nvim reads freed memory there, in which glibc leaves something else each time"
    wrong = wrong_rows("optionset_closes_window_parity", want, got, why, None)
    failed = 0
    # Only `:quit` in the only window may end rvim.
    may_end = [case[4] == "quit!" and case[1] == LAYOUTS[2] for case in cases]
    got = ["FAIL " + seen if seen.startswith("ENDED") and not end else seen for seen, end in zip(got, may_end, strict=True)]
    for row, (case, right, seen) in enumerate(zip(cases, want, got, strict=True)):
        if row not in wrong and not seen.startswith("FAIL"):
            continue
        if case[5] == "diffoff!" and case[4] != BODIES[-1] and not seen.startswith("FAIL"):
            # nvim takes the next window from the freed one.
            continue
        if right == seen or (right.startswith("ENDED") and not seen.startswith("FAIL")):
            continue
        failed += 1
        if failed <= 20:
            print(f"FAIL {case}\n  nvim {right[:900]}\n  rvim {seen[:900]}")
    ended = sum(text.startswith("ENDED") for text in want)
    print(f"optionset_closes_window_parity: {len(cases) - failed} of {len(cases)} cases as nvim 0.12.6 ({ended} end nvim)")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
