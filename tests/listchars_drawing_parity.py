#!/usr/bin/env python3
"""What 'list' draws: every cell and its highlight equal nvim 0.12.6.

Blanks alone and in runs, in the indent, inside and after the text, tabs, no-break spaces and long
lines, for values of 'listchars' with and without each field, under the window options that take
another way through the line: 'wrap', 'linebreak', 'showbreak', 'breakindent', 'conceallevel', a
window scrolled sideways into a run of spaces, and 'smoothscroll'.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

PROBE = r"""
set lines=30 columns=44 laststatus=0 noruler noshowcmd nomore
call setline(1, [
      \ 'plain text', '', ' ', '   ', "\t", ' one  two   three    four ', '    indent  and tail    ',
      \ "\tx\ty  \t z\t", "  \t  mixed \t ", 'nb' .. nr2char(160) .. ' ' .. nr2char(160) .. nr2char(160) .. 'sp',
      \ nr2char(0x202f) .. ' narrow' .. nr2char(0x202f), nr2char(160) .. '  ', '한글  한 글  ', " \u0301 a  \u0301",
      \ '  ' .. repeat('word  and   more ', 7) .. '   ', repeat(' ', 95) .. 'far', repeat("a \tb  ", 14)])
syntax match Hidden /and/ conceal cchar=& | syntax match Gone /tail/ conceal
let s:chars = ['eol:$', 'tab:> ,trail:-,nbsp:+', 'space:.', 'trail:~', 'lead:l', 'space:.,lead:l,trail:~',
      \ 'multispace:abc', 'leadmultispace:xyz', 'leadmultispace:xyz,multispace:ab,space:.,trail:~,nbsp:_',
      \ 'multispace:ab,trail:~', 'lead:l,multispace:----+', 'tab:<->,leadtab:[=],lead:l', 'tab:ab,leadtab:cd,space:.',
      \ 'nbsp:_,space:.', 'space:·,tab:▸ ,eol:¬,extends:»,precedes:«,nbsp:␣,conceal:c', 'leadmultispace:│  ,tab:│ ']
let s:views = ['', 'linebreak', 'showbreak=+>\ ', 'breakindent showbreak=>', 'linebreak breakindent number', 'nowrap',
      \ 'nowrap SCROLL', 'conceallevel=2 concealcursor=n', 'conceallevel=1 concealcursor=n linebreak', 'smoothscroll SMOOTH',
      \ 'nolist', 'nolist linebreak showbreak=>', 'cursorcolumn cursorline rightleft']
let s:out = []
func s:dump(name)
  redraw!
  let ids = {}
  for row in range(1, &lines - 1)
    let line = ''
    for col in range(1, &columns)
      let attr = screenattr(row, col)
      let ids[attr] = get(ids, attr, len(ids))
      let line ..= screenstring(row, col) .. nr2char(0x2460 + ids[attr])
    endfor
    call add(s:out, a:name .. '|' .. row .. '|' .. line)
  endfor
endfunc
for s:view in s:views
  setlocal list wrap nolinebreak nobreakindent nonumber showbreak= conceallevel=0 nosmoothscroll nocursorcolumn nocursorline norightleft
  for s:option in split(s:view, '\\\@<! ')
    if s:option =~# '^\l' | exe 'setlocal ' .. s:option | endif
  endfor
  for s:value in s:chars
    let &l:listchars = s:value
    for s:top in [1, 14]
      call winrestview(#{topline: s:top, lnum: s:top, col: 0, leftcol: 0, skipcol: 0})
      if s:view =~# 'SCROLL'
        for s:left in [1, 3, 9]
          call winrestview(#{topline: s:top, lnum: 15, col: s:left + 2, leftcol: s:left})
          call s:dump(s:view .. '|' .. s:value .. '|' .. s:top .. '|' .. s:left)
        endfor
      elseif s:view =~# 'SMOOTH'
        call winrestview(#{topline: 15, lnum: 16, skipcol: 44})
        call s:dump(s:view .. '|' .. s:value .. '|' .. s:top)
      else
        call s:dump(s:view .. '|' .. s:value .. '|' .. s:top)
      endif
    endfor
  endfor
endfor
call writefile(s:out, $PROBE_OUT)
qall!
"""


def screens(binary: str, scratch: Path) -> list[str]:
    scratch.mkdir()
    probe, out = scratch / "probe.vim", scratch / "out"
    probe.write_text(PROBE)
    run = subprocess.run(
        [binary, "--clean", "--headless", "-n", "-S", str(probe)],
        env=editor_env(binary, scratch / "home", PROBE_OUT=str(out)),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=300,
    )
    if run.returncode or not out.exists():
        sys.exit(f"{binary}: rc {run.returncode}\n{run.stderr[-2000:]}")
    if run.stderr.strip():
        sys.exit(f"{binary}: messages\n{run.stderr[-2000:]}")
    return out.read_text().splitlines()


def main() -> int:
    oracle = oracle_path()
    with tempfile.TemporaryDirectory(prefix="listchars-") as directory:
        want = screens(oracle, Path(directory) / "nvim")
        have = screens(sys.argv[1], Path(directory) / "rvim")
    differ = [pair for pair in zip(want, have) if pair[0] != pair[1]]
    for nvim, rvim in differ[:10]:
        print(f"nvim {nvim}\nrvim {rvim}")
    print(f"listchars drawing: {len(want)} rows, {len(differ)} differ")
    return int(bool(differ) or len(want) != len(have) or len(want) < 5000)


if __name__ == "__main__":
    sys.exit(main())
