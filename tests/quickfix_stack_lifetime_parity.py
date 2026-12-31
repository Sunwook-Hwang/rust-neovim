#!/usr/bin/env python3
"""Quickfix and location list stacks live and change as in nvim 0.12.6 while a command works on them.

First part: what a step of the command does (its own command for :cdo and :cfdo, else an autocommand) to
the stack that the command works on: it frees, replaces, adds to or grows the list, or makes a new one.
The test compares what the command says and every list afterwards.

Second part: which windows share a location stack, and how long it lives: the quickfix window stays when
the window with the file goes, :split copies, :lhelpgrep makes a stack for the help window.

When 'chistory' grows, nvim moves the lists and a command that runs goes on with the old address: it reads
freed memory and says E925 or not by chance. Those cases (`grows`) only have to end well.

Usage: quickfix_stack_lifetime_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim
from quickfix_autocmd_parity import location

ROOT = Path(__file__).resolve().parents[1]

SETUP = r"""
func! Lists() abort
  let lists = map(range(1, getqflist({'nr': '$'}).nr), {_, n -> getqflist({'nr': n, 'all': 1})})
  for list in lists
    call filter(list, {k, _ -> index(['id', 'qfbufnr', 'winid', 'filewinid'], k) < 0})
    call map(list.items, {_, i -> [bufname(i.bufnr), i.lnum, i.col, i.text, i.valid, get(i, 'user_data', '')]})
  endfor
  return [getqflist({'nr': 0}).nr, lists]
endfunc
func! Files() abort
  for name in ['a', 'b', 'c']
    call writefile(map(range(1, 9), {_, n -> name .. n .. ' word'}), name .. '.txt')
  endfor
  silent edit a.txt
endfunc
func! Said(command) abort
  let said = execute(a:command, 'silent!')
  return substitute(said, '\n[abc]\.txt\ze\%(\n\|$\)', '', 'g')
endfunc
"""
CHANGED = SETUP + r"""
func! Step(...) abort
  let g:ran += 1
  if g:ran == g:when
    exe g:body
  endif
endfunc
func! Case(case) abort
  let [window, event, g:when, g:body, command] = a:case
  set errorformat=%f:%l:%m chistory=5
  let v:errmsg = ''
  call setqflist([], 'f')
  call Files()
  cgetexpr ['a.txt:1:one', 'b.txt:5:two', 'b.txt:7:three']
  call setqflist([{'filename': 'a.txt', 'lnum': 2, 'text': 'four', 'user_data': {'k': [1]}}, {'filename': 'b.txt', 'lnum': 3, 'text': 'five'}, {'filename': 'c.txt', 'lnum': 4, 'text': 'six'}], ' ')
  call setqflist([], 'a', {'context': {'c': [2]}, 'title': 'second'})
  if window
    silent copen
    wincmd p
  endif
  let g:ran = 0
  if event != ''
    exe 'autocmd T' event '* call Step()'
  endif
  let said = Said(command)
  autocmd! T
  return [g:ran, said, v:errmsg, bufname('%'), line('.'), winnr('$'), Lists()]
endfunc
"""
CHANGES = [
    "call setqflist([], 'f')",
    "call setqflist([], 'r')",
    "call setqflist([{'filename': 'c.txt', 'lnum': 8, 'text': 'only'}], 'r')",
    "call setqflist([{'filename': 'c.txt', 'lnum': 8, 'text': 'only'}], 'u')",
    "call setqflist([{'filename': 'c.txt', 'lnum': 8, 'text': 'more', 'user_data': 7}], 'a')",
    "call setqflist([{'filename': 'c.txt', 'lnum': 8, 'text': 'new'}], ' ')",
    "call setqflist([], 'a', {'title': 'other', 'context': [3], 'idx': 1})",
    "call setqflist([], 'r', {'nr': 1, 'items': []})",
    "caddexpr 'c.txt:9:added'",
    "set chistory=1",
    "set chistory=9",
    "colder",
    "silent copen",
    "cclose",
]
# The command and the events that come while it works on the list.
COMMANDS = [
    ("cdo call Step()", [""]),
    ("cfdo call Step()", [""]),
    ("cdo let g:x = 1", ["BufEnter"]),
    ("cexpr ['b.txt:1:x', 'c.txt:2:y', 'c.txt:3:z']", ["QuickFixCmdPre", "QuickFixCmdPost", "BufEnter", "BufAdd"]),
    ("caddexpr ['b.txt:1:x', 'c.txt:2:y']", ["QuickFixCmdPre", "QuickFixCmdPost"]),
    ("vimgrep /word/g b.txt c.txt", ["QuickFixCmdPre", "QuickFixCmdPost", "BufReadPost", "FileType", "BufEnter"]),
    ("vimgrepadd /b[1-3]/j b.txt c.txt", ["QuickFixCmdPost", "BufReadPost"]),
    ("copen", ["WinNew", "WinEnter", "BufEnter", "BufWinEnter", "FileType"]),
    ("cwindow", ["BufWinEnter"]),
    ("cclose", ["WinClosed", "WinEnter"]),
]
SHARED = SETUP + r"""
func! Case(case) abort
  set errorformat=%f:%l:%m lhistory&
  let v:errmsg = ''
  call setloclist(0, [], 'f')
  call Files()
  lgetexpr ['a.txt:1:one', 'b.txt:5:two', 'b.txt:7:three']
  lgetexpr ['a.txt:2:four', 'b.txt:3:five']
  let seen = []
  for command in a:case
    let said = Said(command)
    let windows = map(getwininfo(), {_, w -> [substitute(bufname(w.bufnr), '.*/doc/', '', ''), w.loclist, w.quickfix, getwinvar(w.winid, '&lhistory')] + map(range(1, getloclist(w.winid, {'nr': '$'}).nr), {_, n -> map(getloclist(w.winid, {'nr': n, 'items': 0}).items, 'v:val.text')})})
    let file = getloclist(0, {'filewinid': 0}).filewinid
    call add(seen, [command, said, v:errmsg, win_id2win(file), windows])
    let v:errmsg = ''
  endfor
  return seen
endfunc
"""
END = "autocmd! T"
SHARES = [
    ["lopen", "wincmd p", "quit", "lolder", "ll 2", "lnewer", "lclose"],
    ["lopen", "wincmd p", "only", "call setloclist(0, [], 'f')", "lopen"],
    ["split", "call setloclist(0, [{'filename': 'c.txt', 'lnum': 1, 'text': 'own'}], 'r')", "wincmd p", "lopen", "ll"],
    ["lopen", "split", "lclose", "only", "ll"],
    ["lopen", "call setloclist(0, [], 'f')", "wincmd p", "lgetexpr 'c.txt:3:after'", "lopen"],
    ["lopen", "wincmd p", "call setloclist(0, [], 'f')", "wincmd p", "lgetexpr 'c.txt:3:after'"],
    ["lopen", "bwipeout", "lopen", "wincmd p", "bwipeout! a.txt"],
    ["lopen", "wincmd p", "enew", "tab split", "lopen", "tabclose", "ll 1"],
    ["tab split", "lopen", "tabclose", "lopen", "wincmd p", "tabonly"],
    ["lopen", "tab split", "wincmd p", "ll 2", "tabonly"],
    ["set lhistory=1", "lopen", "set lhistory=7", "wincmd p", "lgetexpr 'c.txt:3:x'", "lgetexpr 'c.txt:4:y'", "set lhistory=2"],
    ["lopen", "set lhistory=1", "wincmd p", "split", "lgetexpr 'c.txt:3:x'"],
    ["new", "lopen", "lgetexpr 'c.txt:3:x'", "lopen", "wincmd p", "bwipeout!"],
    ["new", "lvimgrep /b[12]/ b.txt", "lopen", "wincmd p", "close", "lnext"],
    ["lhelpgrep quickfix-directory-stack", "lopen", "wincmd p", "lclose", "helpclose"],
    ["lhelpgrep nothing_has_this_text", "lopen", "lhelpgrep quickfix-directory-stack", "helpclose", "lopen"],
    ["lhelpgrep quickfix-directory-stack", "wincmd p", "lhelpgrep quickfix-directory-stack", "helpclose"],
    ["autocmd T BufEnter b.txt ++once lclose", "lopen", "ll 2", END],
    ["autocmd T BufEnter b.txt ++once call setloclist(0, [], 'f')", "ll 2", END, "lopen"],
    ["autocmd T QuickFixCmdPost * ++once close", "new", "lgetexpr 'c.txt:3:x'", END, "ll"],
    ["autocmd T QuickFixCmdPost * ++once close", "new", "lexpr 'c.txt:3:x'", END, "ll"],
    ["autocmd T QuickFixCmdPre * ++once close", "new", "lgetexpr 'c.txt:3:x'", END, "ll"],
    ["autocmd T BufReadPost b.txt ++once call win_execute(win_getid(1), 'lgetexpr \"c.txt:9:in\"')", "lvimgrep /b[12]/ b.txt", END],
    ["autocmd T FileType qf ++once wincmd p | only", "lopen", END, "lopen"],
    ["autocmd T BufWinEnter * ++once call setloclist(0, [], 'f')", "lopen", END, "lopen"],
    ["autocmd T WinClosed * ++once call setloclist(0, [], 'f')", "lopen", "lclose", END, "lopen"],
    ["autocmd T WinClosed * ++once lgetexpr 'c.txt:3:x'", "lopen", "wincmd p", "quit", END, "ll"],
    ["lopen", "wincmd p", "ldo wincmd p | only", "lopen"],
    ["ldo close", "new", "lgetexpr ['b.txt:1:x', 'c.txt:2:y']", "ldo close", "ll"],
    ["lfdo call setloclist(0, [], 'f')", "lopen"],
    ["split", "wincmd p", "let w:x = getloclist(0, {'all': 1})", "quit", "call garbagecollect(1)", "lopen", "ll 2"],
]


def grows(case: list) -> bool:
    """nvim reads freed memory in this case."""
    return len(case) == 5 and case[3] in ("set chistory=9", "set lhistory=9") and case[1] in ("BufEnter", "BufAdd")


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"quickfix_stack_lifetime_parity: missing binary {rvi}")
        return 1
    changed = [[window, event, when, change, command]
               for window in (0, 1) for command, events in COMMANDS for event in events
               for when in (1, 2) for change in CHANGES]
    bad, count, live = [], 0, 0
    for name, turn, script, cases in (("quickfix", str, CHANGED, changed), ("location", location, CHANGED, changed),
                                      ("windows", str, SHARED, SHARES)):
        cases = [[turn(part) if isinstance(part, str) else part for part in case] for case in cases]
        want, got = (run_cases(binary, turn(script), cases) for binary in (pinned_nvim(), rvi))
        for case, a, b in zip(cases, want, got, strict=True):
            count += 1
            if grows(case):
                live += 1
                a = b if not b.startswith("ENDED") else a
            if a != b:
                bad.append((name, case, a, b))
    for name, case, a, b in bad[: int(sys.argv[2]) if len(sys.argv) > 2 else 12]:
        print(f"{name} {case}\n  nvim {a}\n  rvim {b}")
    print(f"quickfix_stack_lifetime_parity: {count - len(bad)}/{count} match ({live} only have to live)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
