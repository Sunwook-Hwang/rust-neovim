#!/usr/bin/env python3
"""The filler lines above a diff window and the 'scrolloff' of each window are the ones of nvim.

A diff update gives every diff window of the current tab page a new number of filler lines above its
top line; windows of other tab pages keep theirs. The local 'scrolloff' and 'sidescrolloff' win over
the global ones, and a terminal has no 'scrolloff' in Terminal mode.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _nvim_oracle import wrong_rows

LAYOUT = {
    "split": ["edit! a.txt", "diffthis", "vnew", "edit! b.txt", "diffthis"],
    "three windows": ["edit! a.txt", "diffthis", "vnew", "edit! b.txt", "diffthis", "new", "edit! plain.txt", "wincmd p"],
    "one not in the diff": ["edit! a.txt", "diffthis", "vsplit", "setl nodiff", "vnew", "edit! b.txt", "diffthis"],
    "two tabs": ["edit! a.txt", "diffthis", "vnew", "edit! b.txt", "diffthis", "tab split", "diffthis", "vnew", "edit! a.txt", "diffthis"],
}
VIEW = ["normal! gg", "normal! 41Gzt", "normal! 41Gzt5\x19", "normal! 60Gzb", "normal! 41Gzt2\x05"]
EDIT = ["", "40d", "40put ='x'", "30,45d", "39put =['1','2','3','4']", "silent %d", "windo diffoff | windo diffthis",
        "set diffopt-=filler | diffupdate | set diffopt+=filler", "setl nofoldenable | diffupdate", "wincmd p | 40,42d"]  # fmt: skip
SCROLLOFF = [(so, local, siso, siso_local) for so, siso in ((0, 0), (3, 5), (999, 999)) for local, siso_local in ((-1, -1), (0, 0), (2, 7), (999, 999))]

SCRIPT = r"""
set nomore noswapfile hidden nofsync diffopt=internal,filler
let s:out = []
let s:case = json_decode(readfile('cases.json')[0])
func s:Try(cmd)
  try
    return execute(a:cmd)
  catch
    return v:exception
  endtry
endfunc
func s:Views()
  let l:all = []
  for l:info in getwininfo()
    let l:view = json_decode(trim(win_execute(l:info.winid, 'echo json_encode(winsaveview())')))
    call add(l:all, [l:info.tabnr, l:info.winnr, bufname(l:info.bufnr), l:info.topline, l:view])
  endfor
  return l:all
endfunc
for s:name in sort(keys(s:case.layout))
  for s:view in s:case.view
    for s:edit in s:case.edit
      silent! tabonly!
      silent! only!
      silent %bw!
      setl nodiff
      for s:cmd in s:case.layout[s:name]
        silent exe s:cmd
      endfor
      let s:row = [s:name, s:view, s:edit, s:Try(s:view)]
      redraw
      call add(s:row, s:Views())
      call add(s:row, s:Try(s:edit))
      diffupdate
      call add(s:row, s:Views())
      redraw
      call add(s:row, s:Views())
      call add(s:out, json_encode(s:row))
    endfor
  endfor
endfor
silent! tabonly!
silent! only!
silent %bw!
silent edit plain.txt
setl nowrap
for [s:so, s:local, s:siso, s:sisolocal] in s:case.scrolloff
  let &g:scrolloff = s:so
  let &l:scrolloff = s:local
  let &g:sidescrolloff = s:siso
  let &l:sidescrolloff = s:sisolocal
  let s:row = [s:so, s:local, s:siso, s:sisolocal]
  for s:keys in ['gg0', '50Gzt', 'H', 'L', '50Gzb', "3\<C-e>", "9\<C-y>", 'zz60|', 'zs', '20zl', 'ze', '10zh', "\<C-d>", "\<C-b>"]
    exe 'normal! ' .. s:keys
    redraw
    call add(s:row, [s:keys, winsaveview(), winline(), wincol()])
  endfor
  call add(s:out, json_encode(s:row))
endfor
" In a terminal the cursor on the top line scrolls the window by 'scrolloff', but not in Terminal mode.
let s:local = [[0, -1], [4, -1], [4, 0], [0, 4]]
func! s:At()
  call winrestview({'topline': 50, 'lnum': 50})
  call add(s:row, [mode(1), winline(), line('w0'), &scrolloff])
endfunc
func! s:Next(...)
  if empty(s:local)
    call writefile(s:out, 'out')
    qa!
  endif
  let [l:so, l:local] = remove(s:local, 0)
  silent enew!
  call chansend(nvim_open_term(0, {}), join(range(200), "\r\n"))
  " The buffer gets the text on a timer of the terminal, later than any fixed time on a busy machine.
  for l:_ in range(1000)
    if line("$") >= 200 | break | endif
    sleep 5m
  endfor
  let &g:scrolloff = l:so
  let &l:scrolloff = l:local
  let s:row = [l:so, l:local]
  call s:At()
  startinsert
endfunc
func! s:Left(...)
  call s:At()
  call add(s:out, json_encode(s:row))
  call s:Next()
endfunc
autocmd TermEnter * call s:At() | call feedkeys("\<C-\>\<C-n>", 't')
autocmd TermLeave * call timer_start(1, function('s:Left'))
call timer_start(1, function('s:Next'))
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        text = [f"line {n} " + "some text of this line " * 6 for n in range(1, 101)]
        (home / "plain.txt").write_text("\n".join(text) + "\n")
        (home / "a.txt").write_text("\n".join(text[:40] + ["only a"] * 6 + text[40:]) + "\n")
        (home / "b.txt").write_text("\n".join(text[:20] + ["only b"] * 3 + text[20:70] + text[75:]) + "\n")
        cases = {"layout": LAYOUT, "view": VIEW, "edit": EDIT, "scrolloff": SCROLLOFF}
        (home / "cases.json").write_text(json.dumps(cases))
        (home / "s.vim").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(want) == len(LAYOUT) * len(VIEW) * len(EDIT) + len(SCROLLOFF) + 4, f"nvim ran {len(want)} rows"
    assert sum(row.count('"topfill": ') - row.count('"topfill": 0') for row in want) > 50, "no filler lines above a top line"
    assert any('"t"' in row for row in want[-4:]), want[-4:]
    assert len(got) == len(want), f"{len(got)} rows, nvim has {len(want)}"
    why = "nvim reads freed memory there, in which glibc leaves something else each time"
    wrong = wrong_rows("diff_topfill_scrolloff_parity", want, got, why, None)
    bad = [(got[row], want[row]) for row in wrong]
    for ours, theirs in bad[:5]:
        print(f"FAIL\n  rvim {ours[:1500]}\n  nvim {theirs[:1500]}")
    print(f"diff filler above the top line and scrolloff: {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
