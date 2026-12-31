#!/usr/bin/env python3
"""Quickfix commands go on as in nvim 0.12.6 when an autocommand changes the stack, the list or the buffer.

A table of event x what its autocommand does x command. Each case starts with two lists (a stack of
four, or a full one of two), with or without the quickfix window, runs the command, and records the
messages, all lists, the cursor and the buffers.

nvim keeps the address of a list while autocommands run, so 'chistory' set there, or entries that are
freed there, make it read freed memory: a case of that kind (FREED) only has to end well.

Usage: quickfix_autocmd_parity.py [rvi-binary] [every Nth case]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
func! Run(...) abort
  if g:body != ''
    let body = g:body
    let g:body = ''
    let g:ran += 1
    exe body
  endif
endfunc
func! Text(info) abort
  call Run()
  return map(range(a:info.start_idx, a:info.end_idx), {_, n -> 'T' .. n})
endfunc
func! Case(case) abort
  let [window, history, event, nested, body, command] = a:case
  set quickfixtextfunc= errorformat=%f:%l:%m grepprg=internal
  let &chistory = history
  if exists('w:quickfix_title')
    unlet w:quickfix_title
  endif
  call setqflist([], 'f')
  for name in ['a', 'b', 'c']
    call writefile(map(range(1, 9), {_, n -> name .. n .. ' word'}), name .. '.txt')
  endfor
  silent edit a.txt
  cgetexpr ['a.txt:1:one', 'b.txt:5:two', 'b.txt:7:three']
  cgetexpr ['a.txt:2:four', 'b.txt:3:five', 'c.txt:4:six', 'c.txt:6:seven']
  if window
    silent copen
    wincmd p
  endif
  let g:ran = 0
  let g:body = ''
  if event == 'TextFunc'
    let g:body = body
    set quickfixtextfunc=Text
  elseif event == 'Title'
    let g:body = body
    for win in getwininfo()
      call dictwatcheradd(getwinvar(win.winid, ''), 'quickfix_title', 'Run')
    endfor
  else
    exe 'autocmd T' event '* ++once' nested 'let g:ran += 1 |' body
  endif
  let said = execute(command, 'silent!')
  " :vimgrep names a file at most once a second.
  let said = substitute(said, '\n[abc]\.txt\ze\%(\n\|$\)', '', 'g')
  autocmd! T
  let errmsg = v:errmsg
  set quickfixtextfunc=
  let g:body = ''
  for win in event == 'Title' ? getwininfo() : []
    silent! call dictwatcherdel(getwinvar(win.winid, ''), 'quickfix_title', 'Run')
  endfor
  let v:errmsg = errmsg
  let lists = map(range(1, getqflist({'nr': '$'}).nr), {_, n -> getqflist({'nr': n, 'all': 1})})
  for list in lists
    call filter(list, {k, _ -> index(['id', 'qfbufnr', 'winid', 'filewinid'], k) < 0})
    call map(list.items, {_, i -> [bufname(i.bufnr), i.lnum, i.col, i.text, i.valid]})
  endfor
  let now = [getqflist({'nr': 0}).nr, bufname('%'), line('.'), getline('.'), &buftype, winnr('$'), get(w:, 'quickfix_title', '')]
  let buffers = map(getbufinfo(), {_, b -> [bufname(b.bufnr), b.loaded, b.listed, getbufline(b.bufnr, 1, '$')]})
  return [g:ran, said, now, lists, buffers, substitute(v:errmsg, 'Buffer \zs\d\+', 'N', '')]
endfunc
"""
EVENTS = ["BufNew", "BufAdd", "BufReadPost", "BufEnter", "BufLeave", "BufWinEnter", "FileType", "WinEnter", "WinNew",
          "BufUnload", "QuickFixCmdPre", "QuickFixCmdPost", "SwapExists", "TextFunc", "Title"]
# What frees the list or the entries that the command holds.
FREED = ["set chistory=1", "set chistory=2", "set chistory=9", "call setqflist([], 'f')", "call setqflist([], 'r')",
         "call setqflist([{'filename': 'b.txt', 'lnum': 8, 'text': 'r'}], 'r')", "cgetexpr 'c.txt:9:new'",
         "silent! exe 'bwipeout!' getqflist({'qfbufnr': 0}).qfbufnr"]
KEPT = ["silent! 1,2delete", "silent! 0file", "silent! file moved.txt", "silent! bwipeout!", "silent! bwipeout! b.txt",
        "silent! enew!", "silent! colder", "silent! cclose", "silent! only", "call append(0, ['x', 'y'])",
        "call setqflist([{'filename': 'b.txt', 'lnum': 8, 'text': 'more'}], 'a')", "call setqflist([], 'a', {'idx': 3})"]
ITEMS = "[{'filename': 'n1', 'lnum': 1, 'text': 'x'}, {'filename': 'n2', 'lnum': 2, 'text': 'y'}, {'filename': 'n3', 'lnum': 3}]"
LINES = "call append(9, ['n1:1:x', 'n2:2:y', 'n3:3:z'])"
COMMANDS = [f"call setqflist({ITEMS})", f"call setqflist({ITEMS}, 'a')", f"call setqflist({ITEMS}, 'r')",
            f"call setqflist({ITEMS}, 'u')",
            f"call setqflist([], ' ', {{'items': {ITEMS}, 'context': {{'a': 1}}, 'title': 't', 'idx': 2}})",
            f"call setqflist([], 'a', {{'items': {ITEMS}, 'context': {{'a': 1}}, 'title': 't', 'idx': 2}})",
            f"call setqflist([], 'r', {{'nr': 1, 'items': {ITEMS}, 'context': {{'a': 1}}, 'title': 't', 'idx': 2}})",
            "call setqflist([], ' ', {'lines': ['n1:1:x', 'n2:2:y', 'n3:3:z'], 'title': 't', 'context': 5})",
            "cexpr ['b.txt:5:x', 'n2:2:y', 'n3:3:z']", "cgetexpr ['n1:1:x', 'n2:2:y']", "caddexpr ['n1:1:x', 'n2:2:y']",
            f"{LINES} | 10,12cbuffer", f"{LINES} | 10,12cgetbuffer", f"{LINES} | 10,12caddbuffer",
            "call setqflist([], 'f')", "cc 2", "cc 3", "cnext", "clast", "cnfile", "2cc!", "colder", "chistory", "clist", "vimgrep /word/ b.txt c.txt",
            "vimgrep /word/j b.txt c.txt", "vimgrepadd /word/g c.txt", "grep word b.txt c.txt", "cdo let g:x = 1",
            "cdo silent! s/w/W/", "cfdo let g:x = 1", "copen", "cclose", "cwindow", "cbelow", "cbottom"]


# Every STEP-th case of the table: all of it takes some minutes. The step shares no factor with a list above.
STEP = 17


def table() -> tuple[list, list]:
    """The cases that must be as in nvim, and those that only have to end well."""
    same, live = [], []
    for window, history in ((0, 4), (1, 4), (1, 2)):
        for event in EVENTS:
            for nested in ("", "++nested") if event not in ("TextFunc", "Title") else ("",):
                for body in FREED + KEPT:
                    for command in COMMANDS:
                        # In there nvim compares the name of a new entry with the freed name of the last one,
                        # and reads the lines of a freed buffer. After "Title" it goes back to a closed window.
                        freed = body in FREED or (event in ("BufNew", "BufAdd") and (
                            "filename" in body or (body.endswith("bwipeout!") and command.endswith("buffer")))) or (
                            event == "Title" and body.endswith(("bwipeout!", "only", "cclose")))
                        (live if freed else same).append([window, history, event, nested, body, command])
    return same, live


def location(text: str) -> str:
    """The same for the location list of the current window."""
    text = text.replace("setqflist(", "setloclist(0, ").replace("getqflist(", "getloclist(0, ")
    text = re.sub(r"(?<![A-Za-z_:$/&])c(?=(getexpr|addexpr|expr|buffer|getbuffer|addbuffer|next|last|nfile|older|history|list|do|fdo|open|close|window|below|bottom) ?\b)", "l", text)
    text = re.sub(r"\bcc\b", "ll", text).replace("2cc!", "2ll!")
    return re.sub(r"\b(grep|vimgrep|vimgrepadd) (?=/|word)", r"l\1 ", text).replace("&chistory", "&lhistory")


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"quickfix_autocmd_parity: missing binary {rvi}")
        return 1
    step = int(sys.argv[2]) if len(sys.argv) > 2 else STEP
    bad = []
    for turn in (str, location):
        script = turn(SCRIPT)
        same, live = ([case[:4] + [turn(part) for part in case[4:]] for case in cases[::step]] for cases in table())
        want = run_cases(pinned_nvim(), script, same)
        got = run_cases(rvi, script, same)
        bad += [(case, a, b) for case, a, b in zip(same, want, got, strict=True)
                if (b.startswith("ENDED") if a.startswith("ENDED") else a != b)]
        got = run_cases(rvi, script, live)
        bad += [(case, "", b) for case, b in zip(live, got, strict=True) if b.startswith("ENDED")]
    for case, a, b in bad[:20]:
        print(f"{case}\n  nvim {a}\n  rvim {b}")
    count = 2 * (len(same) + len(live))
    print(f"quickfix_autocmd_parity: {count - len(bad)}/{count} match ({2 * len(live)} only have to live)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
