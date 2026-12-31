#!/usr/bin/env python3
"""The search pattern after `:let @/ = ''` and `:s` is what nvim leaves.

With no search pattern, `//` looks for the last `:s` pattern but nvim remembers only the empty
text before the delimiter, so `n` then matches everywhere; a bare `/` remembers the pattern.
rvim remembered the pattern in both cases. Traces cursor, @/, history, messages and counts.
Usage: search_cleared_pattern_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

SCRIPT = r"""
let g:o = []
func Keys(k)
  return 'call feedkeys("' . a:k . '", "xt")'
endfunc
let s:nl = '\<CR>'
func T(name, cmds)
  for lines in [['a', 'b', 'a', 'c', 'a'], ['foo a bar', 'xx', 'b a a', '', 'A last']]
    %d _
    call setline(1, lines)
    call cursor(1, 1)
    call add(g:o, '## ' . a:name)
    for c in ["let @/ = ''"] + a:cmds
      let v:errmsg = ''
      let out = ''
      try
        let out = execute(c, '')
      catch
        let v:errmsg = v:exception
      endtry
      call add(g:o, printf('%s | %s -> %d,%d @/=%s hist=%s fwd=%d out=%s err=%s line=%s', a:name, c, line('.'),
            \ col('.'), string(@/), string(histget('/')), v:searchforward, string(substitute(out, ' \+\ze\(\n\|$\)', '', 'g')), v:errmsg, string(getline('.'))))
    endfor
  endfor
endfunc
let S = Keys('//' . s:nl)
let B = Keys('/' . s:nl)
let N = Keys('n')
let P = Keys('N')
let C = "let @/ = ''"
let Cnt = 'let v:errmsg = string(searchcount({"recompute": 1}))'
call T('no pattern', [S, B, N, 's//x/', '%s//x/e'])
call T('//', ['s/a/b/', S, N, N, P, Cnt])
call T('bare /', ['s/a/b/', B, N, N, P, Cnt])
call T('??', ['s/a/b/', Keys('??' . s:nl), N, P])
call T('bare ?', ['s/a/b/', Keys('?' . s:nl), N, P])
call T('//e', ['s/a/b/', Keys('//e' . s:nl), N, P])
call T('//+1', ['s/a/b/', Keys('//+1' . s:nl), N, P])
" nvim drops the match count and the padding of a search that follows ';', so leave them out
call T('//;/c', ['set shm+=S', 's/a/b/', Keys('//;/c' . s:nl), N, 'set shm-=S'])
call T('//;//', ['s/a/b/', Keys('//;//' . s:nl), N])
call T('n first', ['s/a/b/', N, S, N])
call T('s after clear', ['s/a/b/', C, S, N, 's//z/e', '&&', '~'])
call T('no match', ['s/zz/b/e', S, B, N])
call T('bad pattern', ['silent! s/\\(/b/e', S, B, N])
call T('keeppatterns', ['keeppatterns s/a/b/', S, N])
call T('keeppatterns //', ['s/a/b/', 'keeppatterns 1;//p', N])
call T('ranges', ['s/a/b/', '1;//p', '1;\/p', '1;\&p', '$;??p'])
call T('search()', ['s/a/b/', S, 'call search("")', 'call search("", "b")', 'call searchpos("")'])
call T('search() first', ['s/a/b/', 'call search("")', N])
call T(':g', ['s/a/b/', 'g//s//Q/', '%s//R/e', C, 'g/a/p', C, 'g//p'])
call T('operators', ['s/a/b/', Keys('d//' . s:nl), Keys('gn'), Keys('cgnZ\<Esc>'), N])
call T('hlsearch', ['set hls', 's/a/b/', S, 'redraw', N, 'nohlsearch', N, 'set nohls'])
call T('star', ['s/a/b/', S, Keys('*'), C, N, S])
call T('ignorecase', ['set ic scs', 's/A/b/e', S, N, P, C, B, N, 'set noic noscs'])
call T('count', ['s/a/b/', Keys('2//' . s:nl), Keys('2n'), Cnt])
call T('nowrapscan', ['set nows', 's/a/b/', S, N, N, N, N, N, 'set ws'])
call T('setreg', ['s/a/b/', 'call setreg("/", "")', S, 'call setreg("/", "a")', S, N])
call T('sort', ['s/a/b/', 'sort //', S, 'sort //'])
call writefile(g:o, '{out}')
qa!
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env,
                           cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    got, want = run(rvi), run(ORACLE)
    fails = 0
    for i in range(max(len(got), len(want))):
        g = got[i] if i < len(got) else "<missing>"
        w = want[i] if i < len(want) else "<missing>"
        if g != w:
            fails += 1
            print(f"FAIL rvi={g!r} nvim={w!r}")
    print(f"search_cleared_pattern_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
