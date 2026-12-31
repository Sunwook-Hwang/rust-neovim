#!/usr/bin/env python3
"""The lines of `:for` and `:while` loops, the range, the modifiers and the name of a command agree with nvim 0.12.6.

A loop keeps its lines and puts each one where the line before it was. A command may change that
line, make it longer (`%` and `<cword>` are expanded in place) or run a loop of its own meanwhile.
A command that starts with a letter has no range, no address and mostly no modifier, so the parser
does not look for them: every short name and modifier is tried with and without a range.
Usage: ex_loop_lines_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
let g:o = []
func Run(name, lines)
  %d _
  call setline(1, range(1, 9))
  call cursor(4, 1)
  let g:x = []
  let v:errmsg = ''
  let l:thrown = ''
  try
    let l:text = execute(a:lines, 'silent!')
  catch
    let l:thrown = v:exception
    let l:text = ''
  endtry
  call add(g:o, printf('%s => x=%s text=%s err=%s thrown=%s buf=%s cur=%s', string(a:name), string(g:x),
        \ string(l:text), v:errmsg, l:thrown, string(getline(1, '$')), string(getpos('.')[1:2])))
  silent! only
endfunc
func Inner(n)
  for l:i in range(a:n)
    for l:j in range(2) | call add(g:x, [l:i, l:j]) | endfor
  endfor
endfunc
let g:loops = [
  \ ['for i in range(3) | call add(g:x, i) | endfor'],
  \ ['for i in range(3)', 'call add(g:x, i) | if i == 1 | continue | endif | call add(g:x, "e" . i)', 'endfor'],
  \ ['for i in range(9) | if i == 4 | break | endif | call add(g:x, i) | endfor | call add(g:x, "after")'],
  \ ['let i = 0 | while i < 3 | let i += 1 | call add(g:x, i) | endwhile | call add(g:x, "z")'],
  \ ['for i in range(2)', 'for j in range(2)', 'call add(g:x, i * 10 + j)', 'endfor | endfor'],
  \ ['for i in range(3) | call Inner(i) | endfor'],
  \ ['for i in range(2) | exe "for k in [1,2] | call add(g:x, k + i) | endfor" | endfor'],
  \ ['for i in range(3) | s/$/xyz/ | normal! j', 'endfor'],
  \ ['for i in range(3) | silent! edit %<_a_much_longer_name_than_the_line | call add(g:x, expand("%:t")) | endfor'],
  \ ['for i in range(3)', 'echo "a" | echo i | echomsg "%"', 'endfor'],
  \ ['for i in range(3) | .,.+1s/\d/<&>/ | +1 | endfor'],
  \ ['for i in range(2) | g/[13]/s/$/|/ | endfor'],
  \ ['for i in range(2) | g/2/for q in [1,2] | call add(g:x, q) | endfor', 'endfor'],
  \ ['for i in range(3) | nosuchcommand | call add(g:x, i) | endfor'],
  \ ['for i in range(3) | throw "t" . i | endfor'],
  \ ['for i in range(3) | try | throw "t" . i | catch | call add(g:x, v:exception) | endtry | endfor'],
  \ ['for i in range(3) | try | if i == 1 | break | endif | finally | call add(g:x, i) | endtry | endfor'],
  \ ['for i in range(2)', 'let s =<< trim END', 'one | two', 'END', 'call add(g:x, s)', 'endfor'],
  \ ['for i in range(2) | call add(g:x, "a\|b") | " comment', 'endfor'],
  \ ['for i in range(3) | call add(g:x, i)'], ['while 1 | break'], ['endfor'], ['endwhile'], ['for i in range(3) | endwhile'],
  \ ['for i in []', 'call add(g:x, 1)', 'endfor | call add(g:x, 2)'],
  \ ['while 0 | call add(g:x, 1) | endwhile | call add(g:x, 2)'],
  \ ['for i in range(3) | silent noautocmd keepjumps 2,3d _ | endfor'],
  \ ['silent! while len(g:x) < 2', 'call add(g:x, 1) | if len(g:x) > 5 | break | endif', 'endwhile', 'call add(g:x, "z")'],
  \ ['silent! for i in range(2)', 'call add(g:x, i) | if len(g:x) > 5 | break | endif', 'endfor', 'call add(g:x, "z")'],
  \ ['silent! for i in range(2) | call add(g:x, i) | if len(g:x) > 5 | break | endif | endfor', 'call add(g:x, "z")'],
  \ ['sil! keepalt for i in range(2)', 'for j in range(2)', 'call add(g:x, j) | if len(g:x) > 9 | break | endif', 'endfor',
  \  'if len(g:x) > 9 | break | endif', 'endfor', 'for i in range(2) | call add(g:x, "y") | endfor', 'endfor'],
  \ ['for i in range(2)', 'silent! for j in range(2)', 'call add(g:x, j) | if len(g:x) > 9 | break | endif', 'endfor', 'endfor'],
  \ ['func! Q()', 'for i in range(3)', 'if i == 1 | return i | endif', 'endfor', 'endfunc', 'call add(g:x, Q())'],
  \ ['func! Q()', 'endfunc', 'for i in range(3) | call add(g:x, Q()) | call Q() | endfor'],
  \ ['func! Q() abort', 'endfunc', 'call add(g:x, Q())', 'call Q(1)'],
  \ ]
for g:l in g:loops
  call Run(g:l, g:l)
endfor
let g:mods = ['aboveleft', 'belowright', 'browse', 'botright', 'confirm', 'keepmarks', 'keepalt', 'keeppatterns', 'keepjumps',
  \ 'hide', 'horizontal', 'lockmarks', 'leftabove', 'noautocmd', 'noswapfile', 'rightbelow', 'sandbox', 'silent', 'unsilent',
  \ 'verbose', 'vertical', 'topleft', 'tab', 'filter /a/', 'zzz']
for g:m in g:mods
  for g:n in range(g:m[0] == 'h' ? 2 : 1, len(g:m))
    call Run(g:m[: g:n - 1] . ' let', g:m[: g:n - 1] . ' call add(g:x, winlayout())')
    call Run(g:m[: g:n - 1] . ' split', g:m[: g:n - 1] . ' split | call add(g:x, winlayout()[0]) | call add(g:x, winnr())')
  endfor
endfor
for g:r in ['', '2', '2,3', '%', '$', '.', '+', '-', "'a", '/5/', '?2?', '2;+1', ',', ':', ' : ', '2,3 ', '*', '0', '99', '5,2', '\/', "'<,'>"]
  for g:c in ['d _', 'p', 'nu', 'k a', 's/\d/X/', 'j', 'call add(g:x, line("."))', 'let g:y = 1', 'norm! x', '>', 'y', '', '|p', 'wincmd p', 'tabn', '1wincmd w',
        \ 'b', 'arga q', 'silent d', 'sil! 3p', 'dl', 'dp', 'del', 'Foo']
    call Run(g:r . g:c, g:r . g:c)
  endfor
endfor
let g:names = getcompletion('', 'command')
for g:c in g:names
  for g:n in range(1, len(g:c) + 1)
    let g:t = strpart(g:c, 0, g:n)
    call add(g:o, join([g:t, exists(':' . g:t), fullcommand(g:t), fullcommand('2,3' . g:t . '!'), fullcommand(g:t . 'x')], ' '))
  endfor
endfor
call writefile(g:o, $OUT)
qall!
"""


def run(binary: str, scratch: Path) -> list[str]:
    scratch.mkdir()
    (scratch / "home").mkdir()
    (scratch / "s.vim").write_text(SCRIPT)
    env = editor_env(binary, scratch / "home", OUT=str(scratch / "out"))
    command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.vim"]
    done = subprocess.run(command, env=env, cwd=scratch, capture_output=True, text=True, timeout=120)
    if not (scratch / "out").exists():
        raise SystemExit(f"{binary}: no result, exit {done.returncode}\n{done.stderr[-2000:]}")
    return (scratch / "out").read_text(errors="replace").replace(str(scratch.resolve()), "$DIR").split("\n")


def main() -> int:
    rvim = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim/bin/nvim")
    with tempfile.TemporaryDirectory() as directory:
        want = run(str(oracle_path()), Path(directory) / "nvim")
        got = run(str(Path(rvim).resolve()), Path(directory) / "rvim")
    different = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in different[::12]:
        at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        start = max(0, at - 30)
        print(f"{a[:60]} ..\n  nvim: {a[start : at + 60]}\n  rvim: {b[start : at + 60]}")
    if different or len(want) != len(got) or len(want) < 1500:
        print(f"FAIL: {len(different)} of {len(want)} differ ({len(got)} from rvim)")
        return 1
    print(f"PASS: {len(want)} loops, ranges, modifiers and command names agree")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
