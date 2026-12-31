#!/usr/bin/env python3
"""The search pattern and the substitute pattern stay apart in every search, as in nvim 0.12.6.

`\\/`, `\\?`, `:s//x/r`, `:~` and `:&r` name one of the two remembered patterns, `n` and an empty
pattern take the last one. searchcount() and `n` leave an index of the matches of the last pattern
behind; a search for the other pattern must not be answered from it.
Usage: search_pattern_slots_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
set nomore
let g:o = []
let g:before = ['', '| call searchcount()', '| call searchcount(#{pattern: "bar"})', '| call searchcount(#{recompute: 0})', '| silent! normal! n', '| silent! normal! nN', '| call search("fo")', '| silent! /bar/', '| let @/ = "bar"', '| set hlsearch', '| set ignorecase', '| set nomagic']
let g:after = ['\/s/$/!/', '\?s/$/!/', '\&s/$/!/', '1;\/;\/s/$/!/', '1&&r', '1~r', '1,$s//<&>/', '1,$s//<&>/r', '1,$~', '1,$&r', '1,$g//s/$/!/', '1,$v//s/$/!/', '//s/$/!/', '??s/$/!/', 'normal! nix', 'normal! Nix', 'normal! dgn', 'normal! d/\r', 'normal! d//e\r', 'call setline(".", search(@/, "n"))', 'call setline(".", string(searchcount()))']
for g:lines in [['x', 'bar', 'foo', 'foo'], ['foo x', 'x foo', 'bar', 'Foo.X', 'x.'], ['x x', 'fo.', 'foo'] + repeat(['pad'], 300) + ['foo', 'x']]
  for g:first in ['silent /foo/ | silent %s/x/x/', 'silent %s/x/x/ | 1 | silent /foo/', 'silent /foo/ | silent %s/x/x/ | silent 1,$s//x/', 'silent! /fo./ | silent! %s/x./x./']
    for g:b in g:before
      for g:c in g:after
        silent! %d _
        call setline(1, g:lines)
        1
        exe g:first g:b '| 1 | try | silent exe g:c | let g:e = "" | catch | let g:e = v:exception | endtry'
        call add(g:o, join([g:first, g:b, g:c, g:e, @/, line('.'), col('.'), string(filter(getline(1, '$'), 'v:val != "pad"'))], ' '))
        set nohlsearch noignorecase magic
      endfor
    endfor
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
    for a, b in different[:: max(1, len(different) // 12)]:
        at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        start = max(0, at - 30)
        print(f"{a[:60]} ..\n  nvim: {a[start : at + 60]}\n  rvim: {b[start : at + 60]}")
    if different or len(want) != len(got) or len(want) < 3000:
        print(f"FAIL: {len(different)} of {len(want)} differ ({len(got)} from rvim)")
        return 1
    print(f"PASS: {len(want)} searches agree")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
