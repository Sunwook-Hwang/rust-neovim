#!/usr/bin/env python3
"""A status line with unclosed, nested or senseless items looks as in nvim (#255).

Text behind a `%{` without its `}` stays in the line; rvim dropped it. A direct `:set` refuses most
of these formats, but `%!Func()` and nvim_eval_statusline() take them. This puts every pair of pieces
of a format, and a fixed random set of longer ones, through nvim_eval_statusline() in each of its modes,
through `:set` of each status option, and through a redraw of `%!Func()`, and compares text, highlights,
errors and the screen with nvim.
"""

from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

PIECES = [
    "%{", "%{%", "}", "%}", "%(", "%5(", "%-6.3(", "%)", "%<", "%#Error#", "%#", "%#Err or#", "%$Error$", "%$", "%@", "%@F@",
    "%@F", "%X", "%T", "%2T", "%3X", "%*", "%1*", "%=", "%", "%0", "%-", "%5.", "%.", "%5.2", "%l", "%-5l", "%05l", "%.1L", "%f",
    "%m", "%S", "%Z", "%{g:ok}", "%{%g:ok%}", "%{g:none}", "%{%g:open%}", "%C", "%s", "%%", "g:ok", "g:open", " ", "a b", "한", "\t", "\x01",
]  # fmt: skip
# A maximum width of 0 cuts one character more than there is (#685).
NO_ROOM = ["%.0{g:ok}", "%5.0f", "%-4.0l", "%.0m", "%.0(", "%3.0(", "%-5.0("]

SCRIPT = r"""
set nomore noswapfile lines=8 columns=40 showcmd
let g:ok = 'k%l'
let g:open = 'o%{g:ok'
let g:format = ''
func F(...)
endfunc
func Format()
  return g:format
endfunc
call setline(1, ['one', 'two', 'three'])
call cursor(2, 2)
let s:out = []
let s:modes = [{}, {'highlights': v:true, 'fillchar': '-'}, {'maxwidth': 6, 'highlights': v:true}, {'use_winbar': v:true},
      \ {'use_tabline': v:true, 'highlights': v:true}, {'use_statuscol_lnum': 2, 'highlights': v:true}]
let s:options = ['statusline', 'winbar', 'tabline', 'statuscolumn', 'rulerformat']
let s:formats = json_decode(readfile('formats.json')[0])
for s:index in range(len(s:formats))
  let g:format = s:formats[s:index]
  let s:row = [g:format]
  for s:mode in s:modes
    try
      call add(s:row, nvim_eval_statusline(g:format, s:mode))
    catch
      call add(s:row, v:exception)
    endtry
  endfor
  for s:option in s:options
    try
      exe 'let &' .. s:option '= g:format'
      call add(s:row, eval('&' .. s:option))
    catch
      call add(s:row, v:exception)
    endtry
    exe 'set' s:option .. '='
  endfor
  " The screen is drawn for one option in turn.
  let s:option = s:options[s:index % 5]
  set laststatus=2 showtabline=1
  if s:option ==# 'rulerformat'
    set laststatus=0 ruler
  elseif s:option ==# 'tabline'
    set showtabline=2
  endif
  let v:errmsg = ''
  exe 'silent! set' s:option .. '=%!Format()'
  silent! redraw!
  let s:screen = map(range(1, &lines), {_, l -> join(map(range(1, &columns), {_, c -> screenstring(l, c)}), '')})
  let s:colors = map(range(1, &lines), {_, l -> screenattr(l, 1) == screenattr(l, 30)})
  call add(s:row, [s:option, s:screen, s:colors, v:errmsg, eval('&' .. s:option)])
  exe 'silent! set' s:option .. '='
  " Not JSON: a cut character is not valid UTF-8.
  call add(s:out, tr(join(map(s:row, {_, v -> string(v)}), "\x1f"), "\n", "\x1e"))
endfor
call writefile(s:out, 'out')
qa!
"""


def formats() -> list[str]:
    choose = random.Random(255)
    pairs = [first + second for first in PIECES for second in PIECES]
    longer = ["".join(choose.choices(PIECES, k=choose.randint(3, 7))) for _ in range(2500)]
    # Room for the text runs out inside the item.
    large = [head + "x" * 5000 + tail for head in ("%{", "%{%", "%(", "%@", "%#", "a%{'") for tail in ("", "}", "'}", "%}", "%)")]
    no_room = [text for item in NO_ROOM for piece in PIECES for text in (item + piece, piece + item, f"{item}{piece}%)", f"x{item}abc{piece}%)y")]
    # A `%<` in a group that collapses is behind the end of a line that has to be cut.
    behind = [head + group + tail for head in ("aaaaaaa", "ab", "ab%<cd", "%=abcdefg") for group in ("%(xyz%<%)", "%(x%<%<%)", "%5(xyz%<%)") for tail in ("", "b", "bcdefghi", "%=bcdefgh")]
    return ["left %{ft right %l", *PIECES, *pairs, *longer, *large, *no_room, *behind]


def run(binary: str, texts: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.vim").write_text(SCRIPT)
        (home / "formats.json").write_text(json.dumps(texts))
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]!r}"
        return out.read_bytes().decode("utf-8", "backslashreplace").removesuffix("\n").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    texts = formats()
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(lambda binary: run(binary, texts), (rvim, str(oracle_path())))
    assert len(got) == len(want) == len(texts), (len(got), len(want), len(texts))
    failures = 0
    for mine, theirs in zip(got, want):
        if mine == theirs:
            continue
        failures += 1
        if failures <= 40:
            ours, wanted = mine.split("\x1f"), theirs.split("\x1f")
            print(f"FAIL {wanted[0][:60]}")
            for index, (x, y) in enumerate(zip(ours, wanted)):
                if x != y:
                    print(f"  {index}: rvim {x[:300]!r}\n     nvim {y[:300]!r}")
    print(f"malformed statusline parity: {len(texts)} formats, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
