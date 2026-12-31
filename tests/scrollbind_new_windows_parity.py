#!/usr/bin/env python3
"""Scroll-bound windows keep their offsets through every command that makes, closes or moves windows.

nvim remembers the window it looked at last by its address. When that window is closed and a new one
gets the same memory, nvim takes the new window for the old one and scrolls the bound windows by the
difference between the two (#598: `:split | :ball` next to a diff buffer). rvim remembers the window's
number, so it does what nvim does whenever the memory is not used again. Here every command runs inside
an autocommand, where nvim frees closed windows only afterwards, and all windows are compared with nvim.

The window that 'cursorbind' looked at last is remembered by its address in the same way, so every case
begins with a cursor-bound move in a window that stays: no window of the case before can be taken for a new one.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _nvim_oracle import wrong_rows

SETUPS = [
    ["edit short", "diffthis", "edit long", "setlocal scrollbind", "normal! 44G"],
    ["edit long", "setlocal scrollbind", "normal! 44G"],
    ["edit long", "setlocal scrollbind", "vsplit short", "setlocal scrollbind", "wincmd p", "normal! 30G"],
    ["edit long", "diffthis", "vsplit short", "diffthis", "wincmd p", "normal! 20G"],
]
COMMANDS = [
    "split", "vsplit", "new", "vnew", "split short", "split long", "sbuffer short", "ball", "vertical ball", "sball", "sview short",
    "tabnew|tabprevious", "tab split|tabprevious", "tabedit short", "wincmd n", "wincmd x", "wincmd r", "wincmd K", "wincmd T",
    "wincmd w", "wincmd p", "wincmd =", "only", "close", "if winnr('$') > 1 | quit | endif", "hide", "edit short", "edit long", "buffer short", "enew",
    "diffsplit short", "diffoff", "diffthis", "syncbind", "setlocal scrollbind", "setlocal noscrollbind", "copen", "pedit short",
    "resize 5", "exe \"normal! 5\\<C-E>\"", "normal! G", "windo normal! 2j",
    "call nvim_open_win(0, v:true, {'relative': 'editor', 'row': 1, 'col': 1, 'width': 9, 'height': 5})",
    "call nvim_open_win(0, v:false, {'split': 'left'})", "call win_splitmove(win_getid(), win_getid(winnr('#')))",
]  # fmt: skip
KEYS = ["l", "5\\<C-E>", "G", "ix\\<Esc>"]

SCRIPT = r"""
set nomore noswapfile hidden lines=24 columns=80 shortmess+=F
call writefile(range(1, 8), 'short')
call writefile(range(1, 50), 'long')
func Run(commands)
  for l:command in a:commands
    try
      exe 'silent' l:command
    catch
      call add(g:said, v:exception)
    endtry
  endfor
endfunc
func State()
  return map(getwininfo(), {_, w -> [w.winid - g:base, bufname(w.bufnr), w.topline, w.leftcol, w.height, line('.', w.winid),
        \ getwinvar(w.winid, '&scrollbind'), getwinvar(w.winid, '&diff')]})
endfunc
augroup probe
  au User Run call Run(g:commands)
augroup END
let s:out = []
for [s:options, s:setup, s:commands, s:keys] in json_decode(readfile('cases.json')[0])
  exe 'set scrollopt=' .. s:options
  silent! fclose!
  silent! tabonly!
  silent! only!
  enew!
  silent! %bwipe!
  setlocal noscrollbind nodiff noreadonly
  let g:said = []
  setlocal cursorbind
  call feedkeys('l', 'xt')
  setlocal nocursorbind
  split
  let g:base = win_getid()
  wincmd p
  close
  call Run(s:setup)
  let g:commands = s:commands
  doautocmd User Run
  let s:before = State()
  exe 'silent! call feedkeys("' .. s:keys .. '", "xt")'
  let s:after = State()
  wincmd w
  silent! call feedkeys('l', 'xt')
  call add(s:out, json_encode([s:before, s:after, State(), g:said]))
endfor
call writefile(s:out, 'out')
qa!
"""


def cases() -> list[tuple[str, list[str], list[str], str]]:
    single = [[command] for command in COMMANDS]
    double = [["split", command] for command in COMMANDS] + [[command, "ball"] for command in COMMANDS]
    double += [["close", command] for command in COMMANDS] + [["split", "close", command] for command in COMMANDS]
    return [
        (options, setup, commands, keys)
        for options in ("ver,jump", "ver,hor", "ver,hor,jump")
        for setup in SETUPS
        for commands in single + double
        for keys in (KEYS if options == "ver,jump" else KEYS[1:2])
    ]


def run(binary: str, rows: list) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.vim").write_text(SCRIPT)
        (home / "cases.json").write_text(json.dumps(rows))
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    rows = cases()
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(lambda binary: run(binary, rows), (rvim, str(oracle_path())))
    assert len(got) == len(want) == len(rows), (len(got), len(want), len(rows))
    why = "nvim reads freed memory there, in which glibc leaves something else each time"
    wrong = wrong_rows("scrollbind_new_windows_parity", want, got, why, None)
    for row in wrong[:20]:
        print(f"FAIL {rows[row]}\n  rvim {got[row]}\n  nvim {want[row]}")
    print(f"scrollbind with new windows: {len(rows)} cases, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
