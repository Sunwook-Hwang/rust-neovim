#!/usr/bin/env python3
"""A compiled pattern never outlives the editor state it contains (pinned nvim 0.12.6).

`\\%.l`, `\\%.c` and `\\%.v` hold the cursor of the compile, `~` the last substitute string,
and `[[:keyword:]]` and its siblings are spelled out from the options by 'regexpengine' 1.
Each pattern is used again after that state changed, through search(), the string
functions, :s, hlsearch and every place that keeps programs of its own.
"""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
let g:out = []
func T(name, ...)
  call add(g:out, a:name . ' ' . string(a:000))
endfunc
for re in [0, 1, 2]
  let &re = re
  enew!
  call setline(1, ['abc def', 'ABC DEF', '-x- yy', 'abc def', '++ zz'])
  for [opt, vals, cls] in [['iskeyword', ['a-z','A-Z','-','@'], '[[:keyword:]]\+'], ['isident', ['a-z','A-Z','-','@'], '[[:ident:]]\+'],
        \ ['isfname', ['a-z','A-Z','-','@'], '[[:fname:]]\+'], ['isprint', ['@', '@,161-255', '161-200','@'], '[[:print:]]\+'],
        \ ['iskeyword', ['a-z','A-Z','-','@'], '\k\+'], ['iskeyword', ['a-z','A-Z','-','@'], '\<.'], ['isident', ['a-z','A-Z','-','@'], '\i\+'],
        \ ['isfname', ['a-z','A-Z','-','@'], '\f\+'], ['isprint', ['@', '161-200','@'], '\p\+'], ['iskeyword', ['a-z','A-Z','-','@'], '[^[:keyword:]]\+'],
        \ ['casemap', ['internal,keepascii','','internal','keepascii'], '[[:lower:]]\+'], ['casemap', ['internal,keepascii','','internal'], '[[:upper:]]\+'],
        \ ['cpoptions', ['aABceFs','aABceFsl','aABceFs'], '[\t\x41]\+'], ['arabicshape', [1,0,1], "\u0644\u0627*"], ['arabicshape', [1,0,1], "[\u0644\u0627]\\+"], ['arabicshape', [1,0,1], "\u0644."] ]
    exe 'let save = &' . opt
    let r = []
    for v in vals
      try
        exe 'let &' . opt . ' = v'
        call cursor(1, 1)
        call add(r, [v, search(cls, 'nw'), matchstr("x-ab AB\u00e9\u00c9\x01\u0644\u0627\u0627\\t", cls), split("a-B c\u0644\u0627d", cls), substitute("a-B\u0644\u0627c\t\\", cls, '#', 'g')])
      catch
        call add(r, v:exception)
      endtry
    endfor
    exe 'let &' . opt . ' = save'
    call T(re . opt . cls, r)
  endfor
  for p in ['\%.l\a', '\%.c.', '\%<.l\a', '\%>.l.', '\%.v.', '\%<.c.', '\%>.v.']
    let r = []
    for pos in [[1,1],[2,3],[4,5],[3,2]]
      call cursor(pos)
      call add(r, [search(p, 'nw'), searchpos(p, 'nwc'), searchpos(p, 'nbw')])
      let cnt = execute('silent! %s/' . p . '//gne')
      call add(r, cnt)
    endfor
    call T(re . p, r)
  endfor
  for p in ['~', 'a~', '\V\~']
    let r = []
    for s in ['b', 'DEF', 'yy']
      silent exe '1s/$/' . s . '/e'
      silent undo
      try
        call add(r, [search(p, 'nw'), matchstr('abDEFyy ab', p)])
      catch
        call add(r, v:exception)
      endtry
    endfor
    call T(re . p, r)
  endfor
endfor
" The code that keeps programs of its own.
func Match(text)
  return a:text =~ '[[:keyword:]]'
endfunc
func MatchCursor()
  return 'abc' =~ '\%.c.'
endfunc
func MatchTilde(text)
  return a:text =~ '^~$'
endfunc
for re in [0, 1, 2]
  let &re = re
  enew!
  call setline(1, ['foo bar', 'foo bar', 'foo bar', '- item that wraps over the window width', 'x item that wraps over the window width'])
  let r = []
  for v in ['a-z', 'A-Z', '-', 'a-z']
    let &l:iskeyword = v
    let &isfname = v . ',/,.'
    let row = [v, Match('b'), Match('B'), Match('-')]
    set wildignore=[[:keyword:]].x
    call add(row, [expand('b.x'), glob('b.x'), empty(globpath('.', '*.x')), sort(glob('*.x', 0, 1))])
    au! User
    let g:hit = []
    exe 'au User [[:keyword:]]z call add(g:hit, expand("<amatch>"))'
    for name in ['bz', 'Bz', '-z']
      exe 'silent! doautocmd <nomodeline> User ' . name
    endfor
    call add(row, g:hit)
    setlocal breakindent breakindentopt=list:-1 linebreak
    let &l:formatlistpat = '^[[:keyword:]]\s'
    vert resize 20
    redraw!
    call add(row, [screenpos(0, 4, 25), screenpos(0, 5, 25)])
    call add(r, row)
  endfor
  call T(re . 'holders', r)
  set wildignore=
  let r = []
  for c in [1, 2, 3, 1]
    call cursor(1, c)
    call add(r, MatchCursor())
  endfor
  for s in ['b', 'DEF', 'b']
    silent exe '1s/$/' . s . '/e'
    silent undo
    call add(r, [MatchTilde('b'), MatchTilde('DEF')])
  endfor
  call T(re . 'function', r)
  let r = []
  set hlsearch
  let @/ = '\%.l\<foo'
  for l in [1, 3, 2]
    call cursor(l, 1)
    redraw!
    call add(r, map([1, 2, 3], 'screenattr(v:val, 1) == screenattr(v:val, 5)'))
    call add(r, [searchcount({'recompute': 1}).total, search(@/, 'nwc')])
  endfor
  set nohlsearch
  call T(re . 'hlsearch', r)
endfor
call writefile(g:out, $OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str) -> list[bytes]:
    home = tmp / tag
    work = home / "work"
    work.mkdir(parents=True)
    for name in ("b.x", "C.x", "-.x"):
        (work / name).touch()
    script = home / "probe.vim"
    script.write_text(SCRIPT, encoding="utf-8")
    out = home / "out"
    env = {k: v for k, v in os.environ.items() if k not in ("VIMRUNTIME", "VIM", "NVIM")}
    env.update({"OUT": str(out), "LC_ALL": "en_US.UTF-8", "TERM": "xterm-256color"})
    for var in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        env[var] = str(home / var)
    if binary != ORACLE.resolve():
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", str(script)],
        cwd=work,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=120,
    )
    if done.returncode != 0 or not out.is_file():
        raise SystemExit(f"FAIL {tag} rc={done.returncode}\n{done.stderr.decode(errors='replace')[-3000:]}")
    if b"Error" in done.stderr:
        raise SystemExit(f"FAIL {tag} script error\n{done.stderr.decode(errors='replace')[-3000:]}")
    return out.read_bytes().splitlines()


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} BINARY")
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="regex-live-state-") as directory:
        tmp = Path(directory).resolve()
        want = run(ORACLE.resolve(), tmp, "nvim")
        got = run(binary, tmp, "rvim")
    if len(want) < 80 or len(want) != len(got):
        raise SystemExit(f"FAIL {len(got)} rows, nvim has {len(want)}")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:10]:
        print(f"nvim {a[:600]!r}\nrvim {b[:600]!r}\n")
    if bad:
        raise SystemExit(f"FAIL {len(bad)} of {len(want)} rows differ from nvim 0.12.6")
    print(f"PASS regex_program_live_state_parity ({len(want)} rows match nvim 0.12.6)")


if __name__ == "__main__":
    main()
