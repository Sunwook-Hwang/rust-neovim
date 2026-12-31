#!/usr/bin/env python3
"""The window layout tree behaves like nvim 0.12.6, also when an autocommand closes windows.

Three parts, each run in a fresh editor and compared line by line with the oracle:

layout     every split, close, move and resize command from every window of a nested layout,
           with 'equalalways', 'winminheight', 'winminwidth', 'winfixheight', 'winfixwidth',
           'laststatus', 'winbar' and 'cmdheight' variations
reentrant  a window, tabpage or frame goes away (or a new one appears) inside WinLeave,
           BufLeave, WinClosed, ... while :split, :close, :only, :tabnext, :help, ... still
           works on the layout
other      floats turned into splits and back, win_splitmove(), layout snapshots of :help and
           the command-line window, winrestcmd() and :mksession round trips

The full matrix has 9602 cases and takes minutes. By default a tenth of it runs, picked with a fixed
seed, so every run and both editors see the same cases. The :tabonly cases whose autocommand opens a
tabpage, where rvim once differed, always run. FRAME_TREE_FULL=1 runs everything: do that after
changing frame or window code.

Usage: [FRAME_TREE_FULL=1] frame_tree_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _nvim_oracle import pinned_nvim, wrong_rows
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

COMMON = r"""
set nomore hidden noswapfile lines=40 columns=120
func Log(what) abort
  call writefile([a:what], $PARITY_OUT, 'a')
endfunc
func State() abort
  let tabs = []
  for tab in range(1, tabpagenr('$'))
    let wins = map(copy(gettabinfo(tab)[0].windows), {_, id -> getwininfo(id)[0]})
    call add(tabs, [winlayout(tab), map(wins, {_, w ->
          \ [w.winid, w.winrow, w.wincol, w.height, w.width, w.status_height, w.winbar]})])
  endfor
  return string([tabpagenr(), win_getid(), winnr('#'), &cmdheight, winrestcmd(), tabs])
endfunc
let s:seed = srand(5)
" Says whether the next case is left out of this run.
func Skip() abort
  return rand(s:seed) % $PARITY_EVERY != 0
endfunc
func Try(cmd) abort
  try
    exe a:cmd
  catch
    return v:exception
  endtry
  return ''
endfunc
func Reset() abort
  autocmd! Frame
  silent! cclose
  silent! tabonly!
  silent! only!
  set equalalways& winminheight& winminwidth& laststatus& winbar& cmdheight=1 lines=40 columns=120
  setlocal nowinfixheight nowinfixwidth
  enew!
  silent! %bwipeout!
endfunc
augroup Frame
augroup END
" col(row(leaf, col(leaf, row(leaf, leaf))), leaf)
func Build() abort
  split
  wincmd k
  vsplit
  wincmd l
  split
  wincmd j
  vsplit
endfunc
"""

LAYOUT = r"""
let s:ops = ['split', 'vsplit', '3split', '10vsplit', '60split', '200vsplit', 'topleft split',
      \ 'botright split', 'topleft vsplit', 'botright vsplit', 'botright 4split',
      \ 'aboveleft vsplit', 'belowright split', 'new', 'vnew', 'close', 'only', 'hide',
      \ 'wincmd H', 'wincmd J', 'wincmd K', 'wincmd L', 'wincmd T', 'wincmd r', 'wincmd R',
      \ 'wincmd x', '2wincmd x', 'wincmd =', 'wincmd +', '5wincmd +', '5wincmd -', 'wincmd _',
      \ 'wincmd |', '7wincmd _', '11wincmd |', '6wincmd >', '6wincmd <', 'resize 1',
      \ 'vertical resize 1', 'resize 0', 'resize +100', 'vertical resize -100', 'wincmd h',
      \ 'wincmd j', 'wincmd k', 'wincmd l', '3wincmd j', '3wincmd l', 'wincmd t', 'wincmd b',
      \ 'wincmd p', 'horizontal wincmd =', 'vertical wincmd =', 'set laststatus=0',
      \ 'set laststatus=1', 'set laststatus=3', 'set laststatus=3 laststatus=2',
      \ 'set winbar=x', 'set cmdheight=5', 'set cmdheight=0', 'set cmdheight=30', 'set lines=12',
      \ 'set columns=30', 'set lines=12 lines=40', 'set winheight=20', 'set winwidth=70',
      \ 'tab split', 'call win_move_statusline(1, 3)', 'call win_move_statusline(2, -4)',
      \ 'call win_move_separator(1, 6)', 'call win_move_separator(1, -6)']
for s:setup in ['', 'set noequalalways', 'set winminheight=0 winminwidth=0',
      \ 'set winminheight=0 noequalalways', 'setlocal winfixheight winfixwidth',
      \ 'set laststatus=3', 'set laststatus=0 winbar=x']
  for s:win in range(1, 5)
    for s:op in s:ops
      if Skip() | continue | endif
      call Reset()
      call Build()
      exe s:win .. 'wincmd w'
      exe s:setup
      let s:err = Try(s:op)
      let s:first = State()
      let s:again = Try('split | wincmd = | close')
      call Log(join([s:setup, s:win, s:op, s:err, s:first, s:again, State()], ' | '))
      set winheight& winwidth&
    endfor
  endfor
endfor
"""

REENTRANT = r"""
let s:events = ['WinClosed', 'WinLeave', 'BufLeave', 'WinEnter', 'BufEnter', 'WinNew',
      \ 'WinNewPre', 'BufWinLeave', 'BufHidden', 'TabLeave', 'TabEnter',
      \ 'TabClosed']
let s:actions = ['close!', '1close!', '$close!', 'only!', 'tabclose!', 'tabonly!', 'split',
      \ 'botright vsplit', 'wincmd =', 'tabnew', 'bwipeout!', 'wincmd H',
      \ 'call win_execute(win_getid(1), "close!")']
let s:ops = ['split', 'vsplit', 'botright new', 'close', '1close', 'only', 'wincmd p', 'wincmd x',
      \ 'wincmd r', 'wincmd K', 'wincmd T', 'resize 3', 'wincmd =', 'tabnext', 'tabclose',
      \ 'tabnew', 'tabonly', 'help | close', 'bwipeout', 'copen | cclose', 'enew',
      \ 'exe winrestcmd()', 'sbuffer 1', 'ball', 'exe "normal! \<C-w>s\<C-w>c"',
      \ 'call feedkeys("q::close\<CR>", "tx")', 'call nvim_win_close(win_getid(2), v:true)']
for s:event in s:events
  for s:action in s:actions
    for s:op in s:ops
      if Skip() && !(s:op ==# 'tabonly' && s:action ==# 'tabnew') | continue | endif
      call Reset()
      tabnew
      call Build()
      tabnext 1
      call Build()
      exe 'autocmd Frame' s:event '* ++once ++nested' s:action
      let s:err = Try(s:op)
      autocmd! Frame
      let s:first = State()
      let s:again = Try('split | wincmd = | close')
      call Log(join([s:event, s:action, s:op, s:err, s:first, s:again, State()], ' | '))
    endfor
  endfor
endfor
"""

OTHER = r"""
let s:float = {'relative': 'editor', 'row': 3, 'col': 3, 'width': 20, 'height': 4}
for s:laststatus in [0, 2, 3]
  for s:win in range(1, 5)
    for s:split in ['left', 'right', 'above', 'below']
      for s:target in range(0, 6)
        if Skip() | continue | endif
        call Reset()
        call Build()
        let &laststatus = s:laststatus
        let s:floatwin = nvim_open_win(0, v:false, s:float)
        let s:state = State()
        " a window of another place in the layout, a float, and the window itself
        let s:to = s:target == 6 ? -1 : win_getid(s:target == 0 ? s:win : s:target)
        let s:cfg = string({'split': s:split, 'win': s:to})
        let s:err = Try('call nvim_win_set_config(win_getid(s:win), ' .. s:cfg .. ')')
        call Log(join(['set_config', s:laststatus, s:win, s:cfg, s:err, s:state, State()], ' | '))
        let s:err = Try('call nvim_win_set_config(s:floatwin, ' .. s:cfg .. ')')
        call Log(join(['float to split', s:cfg, s:err, State()], ' | '))
        let s:err = Try('call nvim_win_set_config(win_getid(s:win), s:float)')
        call Log(join(['split to float', s:win, s:err, State()], ' | '))
        let s:err = Try('wincmd = | only')
        call Log(join(['only', s:err, State()], ' | '))
      endfor
    endfor
    for s:target in range(1, 5)
      for s:opts in [{}, {'vertical': 1}, {'rightbelow': 1}, {'vertical': 1, 'size': 9}, {'size': 90}]
        if Skip() | continue | endif
        call Reset()
        call Build()
        let &laststatus = s:laststatus
        let s:err = Try('let s:ret = win_splitmove(s:win, s:target, s:opts)')
        call Log(join(['splitmove', s:win, s:target, string(s:opts), s:err, State()], ' | '))
      endfor
    endfor
  endfor
endfor
" a config move to another tabpage, and a move that fails and is rolled back
for s:win in range(1, 5)
  for s:setup in ['', 'set winheight=30 winminheight=6', 'autocmd Frame WinEnter * ++once ++nested close!']
    call Reset()
    call Build()
    let s:id = win_getid(s:win)
    tabnew
    call Build()
    exe s:setup
    let s:err = Try('call nvim_win_set_config(s:id, {"split": "left", "win": win_getid(2)})')
    call Log(join(['other tab', s:win, s:setup, s:err, State()], ' | '))
    set winheight=1 winminheight& winheight&
  endfor
endfor
" snapshots: opening and leaving :help, the quickfix window and the command-line window
for s:win in range(1, 5)
  for s:cmd in ['help | close', 'help | wincmd p | helpclose', 'copen | cclose', 'help | only',
        \ 'call feedkeys("q::close\<CR>", "tx")', 'call feedkeys("q:\<C-w>c", "tx")',
        \ 'call feedkeys("q:iecho 1\<CR>", "tx")', 'help | 1close | helpclose',
        \ 'help | set lines=30 | helpclose']
    call Reset()
    call Build()
    exe s:win .. 'wincmd w'
    resize 3
    vertical resize 50
    let s:state = State()
    let s:err = Try(s:cmd)
    call Log(join(['snapshot', s:win, s:cmd, s:err, s:state, State()], ' | '))
  endfor
endfor
" winrestcmd() and sessions rebuild the same layout
for s:win in range(1, 5)
  call Reset()
  call Build()
  exe s:win .. 'wincmd w'
  resize 5
  vertical resize 33
  let s:state = State()
  let s:cmd = winrestcmd()
  wincmd =
  exe s:cmd
  call Log(join(['winrestcmd', s:win, s:state, State()], ' | '))
  tabnew
  call Build()
  set sessionoptions=winsize,tabpages,blank,help,resize
  mksession! session.vim
  for s:line in readfile('session.vim')
    call Log('session: ' .. s:line)
  endfor
  source session.vim
  call Log(join(['mksession', s:win, State()], ' | '))
endfor
"""

PARTS = {"layout": LAYOUT, "reentrant": REENTRANT, "other": OTHER}


def run(binary: Path, tmp: Path, tag: str, part: str) -> list[str]:
    work = tmp / f"{tag}-{part}"
    work.mkdir()
    probe = work / "probe.vim"
    # doc/tags is build output that a source tree lacks, so :help gets the test's own help file.
    help_doc = tmp / "help/doc"
    help_doc.mkdir(parents=True, exist_ok=True)
    (help_doc / "help.txt").write_text("*help.txt*\n" + "a line of help\n" * 50, encoding="utf-8")
    (help_doc / "tags").write_text("help.txt\thelp.txt\t/*help.txt*\n", encoding="utf-8")
    own_help = f"set runtimepath^={tmp}/help helpfile={help_doc}/help.txt\n"
    probe.write_text(own_help + COMMON + PARTS[part] + "\ncall Log('done')\nqall!\n", encoding="utf-8")
    out = tmp / f"{tag}-{part}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out), PARITY_EVERY="1" if os.environ.get("FRAME_TREE_FULL") else "10"),
        cwd=work, timeout=600, check=False, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    if not out.exists():
        return ["<no output>"]
    text = out.read_text(encoding="utf-8").replace(str(work), "DIR")
    return re.sub(r"[^ ']*/runtime/doc/", "RUNTIME/doc/", text).splitlines()


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"frame_tree_parity: missing binary {rvi}")
        return 1
    failed = 0
    with tempfile.TemporaryDirectory() as name, ThreadPoolExecutor(2) as pool:
        tmp = Path(name).resolve()
        for part in PARTS:
            oracle = pool.submit(run, ORACLE, tmp, "nvim", part)
            got = run(rvi, tmp, "rvi", part)
            want = oracle.result()
            if want[-1] != "done":
                print(f"frame_tree_parity: oracle probe did not finish: {want[-1]}")
                return 1
            why = "nvim reads freed memory there, in which glibc leaves something else each time"
            if len(want) != len(got) or os.environ.get("FRAME_TREE_FULL"):
                bad = [(w, g) for w, g in zip(want, got) if w != g]
            else:
                bad = [(want[row], got[row]) for row in wrong_rows(f"frame_tree_parity {part}", want, got, why, None)]
            for w, g in bad[:10]:
                print(f"  nvim: {w}\n  rvim: {g}")
            if len(want) != len(got):
                print(f"  {len(got)} of {len(want)} lines; last: {got[-1]}")
            print(f"frame_tree_parity {part}: {len(want) - len(bad)}/{len(want)} match")
            failed += bool(bad) or len(want) != len(got)
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
