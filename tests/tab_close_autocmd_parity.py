#!/usr/bin/env python3
"""Commands that walk the tab pages or windows go on as in nvim 0.12.6 while autocommands change the list.

A table of event x what its autocommand does x command. Each case starts with five tab pages, runs the
command, and records its messages, the tab pages and windows that are left, and how often the
autocommand ran. nvim keeps the address of a tab page while autocommands run: a tab page that they open
can take the place of the closed one, and the command goes on with it. The one that the editor starts
with is never replaced, so the START cases run first in an editor of their own.

In the ENTER cases the autocommand enters the tab page that is being closed, or changes its windows.
FREED is such a case that ends nvim: it goes on with a window that is freed. Here it has to end well.

By default START, WALK, OUTSIDE and a sample of the other tables run. TAB_CLOSE_FULL=1 runs all.

Usage: [TAB_CLOSE_FULL=1] tab_close_autocmd_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim, wrong_rows

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

EVENTS = ["TabClosed", "TabClosedPre", "TabLeave", "TabEnter", "TabNew", "TabNewEntered", "WinNew", "WinClosed",
          "WinLeave", "WinEnter", "BufWinLeave", "BufWinEnter", "BufLeave", "BufEnter", "BufHidden", "BufUnload",
          "BufDelete", "BufWipeout"]
# The number is how often the autocommand does its work in one case.
BODIES = [("tabnew", 1), ("tabnew", 3), ("$tabnew", 1), ("0tabnew", 1), ("tabclose", 1), ("tabclose 1", 1),
          ("tabclose $", 1), ("tabonly", 1), ("tabmove 0", 99), ("tabmove $", 1), ("tabnext", 1), ("tablast", 99),
          ("split", 1), ("close", 1), ("only", 1), ("wincmd T", 1), ("bwipeout! b3", 1), ("bwipeout! b2", 1),
          ("tabclose 1 | silent! tabnew", 1), ("tabclose $ | silent! $tabnew", 1), ("2tabclose | silent! 1tabnew", 2),
          ("tabclose | silent! 0tabnew", 1), ("tabnew | silent! tabclose #", 3), ("tabnext 1 | silent! tabclose", 1),
          ("windo close", 1), ("wincmd w", 99), ("call setbufvar('b4', '&mod', 1)", 1), ("edit! b1", 1),
          ("call nvim_open_win(0, 1, #{relative: 'editor', row: 1, col: 1, width: 5, height: 2})", 1)]
SEEN = "let g:seen += [bufname()]"
COMMANDS = ["tabonly", "1tabonly", "$tabonly", "tabonly!", "2tabonly!", "tabclose", "tabclose!", "1tabclose", "$tabclose",
            "+tabclose", "tabclose #", "only", "only!", "1only", "close", "1close", "quit", "quit!", "bwipeout! b2",
            "bwipeout! b2 b4", f"tabdo {SEEN}", f"2,4tabdo {SEEN}", "tabdo tabclose", "2,3tabdo tabclose", "tabdo tabnew",
            "tabdo close", "tabdo close!", "tabdo windo close!", f"tabdo windo {SEEN}", f"windo {SEEN}", "windo close",
            "windo wincmd T", "windo bwipeout!", f"bufdo {SEEN}", "bufdo bwipeout!", "bufdo tabnew", "argdo tabclose",
            "tabnew", "tabnew b9", "tab split", "tabnext", "tabfirst", "tabmove 0", "drop b5", "wincmd T", "all", "tab sball",
            "call nvim_win_close(win_getid(1, 1), v:true)", "call win_execute(win_getid(1, 1), 'close')",
            "call win_execute(win_getid(2, 5), 'tabonly')"]
START = [("TabClosed", body, n, cmd) for body, n in [("tabnew", 1), ("tabnew", 3), ("tabclose 1 | silent! tabnew", 1)]
         for cmd in ["tabonly", "1tabonly", "$tabonly", "1tabclose"]]
WALK = [(event, body, n, cmd) for event in ["TabLeave", "TabEnter", "WinLeave", "BufEnter"]
        for body, n in [("tabclose 1 | silent! tabnew", 1), ("2tabclose | silent! 1tabnew", 2), ("tabclose | silent! 0tabnew", 1)]
        for cmd in ["tabdo tabnew", "2,3tabdo tabclose", "tabdo windo close!", "bufdo tabnew"]]
ENTER = [(event, body, n, cmd)
         for event in ["TabClosedPre", "TabClosed", "TabLeave", "WinClosed", "WinLeave", "BufWinLeave", "BufLeave", "BufHidden"]
         for body, n in [("1tabnext", 1), ("2tabnext", 99), ("$tabnext", 1), ("1tabnext | botright split c1", 1),
                         ("2tabnext | split c1 | wincmd p | close", 1), ("$tabnext | only", 1), ("tabprevious | tabmove 0", 2)]
         for cmd in ["1tabclose", "2tabclose", "$tabclose!", "tabonly", "2tabonly!", "tabdo tabclose", "tabdo tabmove 0",
                     "tabdo windo close!", "only!", "close", "bwipeout! b1", "call nvim_win_close(win_getid(1, 1), v:true)",
                     "call nvim_win_hide(win_getid(1, 2))", "call nvim_win_close(win_getid(1, 5), v:false)",
                     "call nvim_buf_delete(bufnr('b1'), #{force: 1})",
                     "call nvim_tabpage_set_win(nvim_list_tabpages()[4], win_getid(2, 5))"]]
# The window that is current when the tab page is entered again after a window of it was closed from outside.
OUTSIDE = [(event, body, 1, f"call win_execute(win_getid({nr}, {tab}), '{close}')")
           for event in ["WinLeave", "BufLeave", "WinClosed", "WinEnter"]
           for body in ["split", "tabnext", "call nvim_open_win(0, 1, #{relative: 'editor', row: 1, col: 1, width: 5, height: 2})"]
           for nr, tab in [(1, 1), (2, 1), (1, 5)] for close in ["close", "only", "quit"]]

FREED = r"""
let [g:log, g:ran] = [[], 0]
func Swap()
  let g:log += [expand('<amatch>') - g:base]
  if !g:ran
    let g:ran = 1
    2tabnext
    wincmd b
    close
    rightbelow split c
    wincmd k
    close
  endif
endfunc
edit a1
let g:base = win_getid()
tabnew a
rightbelow vsplit b
tabfirst
autocmd WinClosed * ++nested call Swap()
2tabclose
autocmd! WinClosed
let windows = map(gettabinfo(), 'map(v:val.windows, "bufname(winbufnr(v:val))")')
call writefile([string([g:log, windows, tabpagenr(), v:errmsg])], $PARITY_OUT)
qall!
"""
# The windows: a1 is the first, a and b are 1 and 2 after it, c is 3 after it and stays open.
FREED_WANT = "[[2, 3], [['a1'], ['c']], 2, '']"

PROBE = r"""
set nomore nohidden shortmess+=F
let g:clipboard = {'name': 'fake', 'copy': {'+': {l, t -> 0}, '*': {l, t -> 0}}, 'paste': {'+': {-> []}, '*': {-> []}}, 'cache_enabled': 0}
augroup Case
augroup END
func Do(body, limit)
  if g:runs < a:limit
    let g:runs += 1
    exe 'silent!' a:body
  endif
endfunc
func Layout()
  let tabs = []
  for tab in range(1, tabpagenr('$'))
    let names = map(tabpagebuflist(tab), 'bufname(v:val)')
    call add(tabs, (nvim_list_tabpages()[tab - 1] - g:base) .. ':' .. join(names, ',') .. '@' .. tabpagewinnr(tab) .. '#' .. tabpagewinnr(tab, '#'))
  endfor
  return join(tabs, ' ') .. ' | tab ' .. tabpagenr() .. '#' .. tabpagenr('#') .. ' | buffers ' .. join(map(getbufinfo({'buflisted': 1}), 'fnamemodify(v:val.name, ":t")'), ',')
endfunc
func Case(event, body, limit, cmd)
  autocmd! Case
  silent! tabonly!
  silent! only!
  enew!
  silent! %bwipeout!
  edit b1
  split b2
  $tabnew b3
  $tabnew b4
  vsplit b2
  wincmd w
  $tabnew b1
  $tabnew b5
  split b6
  tabnext 3
  let g:base = nvim_list_tabpages()[0]
  let [g:runs, g:seen, v:errmsg] = [0, [], '']
  exe 'autocmd Case' a:event '* ++nested call Do(' .. string(a:body) .. ',' a:limit .. ')'
  let text = execute(a:cmd, '')
  let error = v:errmsg
  autocmd! Case
  call writefile([a:event .. ' ' .. a:limit .. 'x ' .. a:body .. ' / ' .. a:cmd .. ' => ' .. substitute(string(text), "\n", '~', 'g') .. ' ' .. string(error) .. ' ' .. join(g:seen, ',') .. ' runs ' .. g:runs .. ' | ' .. Layout()], $PARITY_OUT, 'a')
endfunc
"""


def cases() -> list[tuple[str, str, int, str]]:
    table = [(e, b, n, c) for e in EVENTS for b, n in BODIES for c in COMMANDS]
    return table + ENTER + OUTSIDE if os.environ.get("TAB_CLOSE_FULL") else WALK + table[::23] + ENTER[::3] + OUTSIDE


def vim(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


def run(binary: Path, tmp: Path, tag: str, table: list[tuple[str, str, int, str]]) -> list[str]:
    """One line for each case. A case that ends the editor gets a line that says so."""
    work = tmp / tag / "work"
    home = tmp / tag / "home"
    work.mkdir(parents=True)
    home.mkdir()
    out = tmp / tag / "out"
    lines: list[str] = []
    while len(lines) < len(table):
        out.unlink(missing_ok=True)
        probe = tmp / tag / "probe.vim"
        calls = "\n".join(f"call Case({vim(e)}, {vim(b)}, {n}, {vim(c)})" for e, b, n, c in table[len(lines):])
        probe.write_text(f"{PROBE}{calls}\nqall!\n", encoding="utf-8")
        try:
            ended = subprocess.run(
                [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
                env=editor_env(binary, home, PARITY_OUT=str(out)), cwd=work, timeout=900, check=False,
                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            ).returncode
        except subprocess.TimeoutExpired:
            ended = "timeout"
        text = out.read_text(encoding="utf-8", errors="replace") if out.exists() else ""
        lines += re.sub(r"script \S*probe\.vim\[\d+\]", "script PROBE", text).splitlines()
        if len(lines) < len(table):
            e, b, n, c = table[len(lines)]
            lines.append(f"{e} {n}x {b} / {c} => the editor ended: {ended}")
    return lines


def freed_window(binary: Path, tmp: Path) -> bool:
    (tmp / "home").mkdir(parents=True)
    probe, out = tmp / "probe.vim", tmp / "out"
    probe.write_text(FREED, encoding="utf-8")
    ended = subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp / "home", PARITY_OUT=str(out)), cwd=tmp, timeout=300, check=False,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ).returncode
    got = out.read_text(encoding="utf-8").strip() if out.exists() else ""
    if (ended, got) != (0, FREED_WANT):
        print(f"  a freed window: want {FREED_WANT}, got {got or 'nothing'}, the editor ended: {ended}")
    return (ended, got) == (0, FREED_WANT)


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"tab_close_autocmd_parity: missing binary {rvi}")
        return 1
    table = cases()
    chunks = [[case] for case in START] + [table[i::4] for i in range(4)]
    with tempfile.TemporaryDirectory() as name, ThreadPoolExecutor(4) as pool:
        tmp = Path(name).resolve()
        jobs = [[pool.submit(run, binary, tmp / str(i), tag, chunk) for i, chunk in enumerate(chunks)]
                for binary, tag in ((ORACLE, "nvim"), (rvi, "rvim"))]
        freed = freed_window(rvi, tmp / "freed")
        want, got = ([line for job in side for line in job.result()] for side in jobs)

        why = "nvim reads freed memory there, in which glibc leaves something else each time"
        bad = [(want[row], got[row]) for row in wrong_rows("tab_close_autocmd_parity", want, got, why, None)]
    for w, g in bad[:15]:
        print(f"  nvim: {w}\n  rvim: {g}")
    print(f"tab_close_autocmd_parity: {len(want) - len(bad)}/{len(want)} match")
    return int(bool(bad) or not freed)


if __name__ == "__main__":
    sys.exit(main())
