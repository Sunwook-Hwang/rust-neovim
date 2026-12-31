#!/usr/bin/env python3
"""Blockwise Visual with $ (curswant MAXCOL) matches nvim 0.12.6 for every block operator.

block_prep() must not clear BlockDef.is_max: op_insert ($A, count, dot repeat)
and op_replace ($r with virtualedit) read it after block_prep runs. Covers
$A/$I/$c/$r/$d/$>/$y with ve='', all, block, short first line, count and '.'.

Usage: block_dollar_append_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
let s:L = ['one two three', 'four', 'seven eight nine', 'ten', "a\tb", 'í한글']
for [s:lbl, s:keys, s:ve] in [
 \ ['$A', "gg0l\<C-v>5j$AXY\<Esc>", ''],
 \ ['$A short first', "j0l\<C-v>jj$AXY\<Esc>", ''],
 \ ['$A ve=all', "gg0l\<C-v>5j$AXY\<Esc>", 'all'],
 \ ['$A ve=block', "gg0l\<C-v>5j$AXY\<Esc>", 'block'],
 \ ['$A count', "gg0l\<C-v>3j$2AXY\<Esc>", ''],
 \ ['$A dot', "gg0l\<C-v>1j$AXY\<Esc>jj.", ''],
 \ ['$A undo', "gg0l\<C-v>3j$AXY\<Esc>u", ''],
 \ ['$I', "gg0l\<C-v>5j$IXY\<Esc>", ''],
 \ ['$c', "gg0l\<C-v>5j$cXY\<Esc>", ''],
 \ ['$r', "gg0l\<C-v>5j$rx", ''],
 \ ['$r ve=all', "gg0l\<C-v>5j$rx", 'all'],
 \ ['$r ve=block', "gg0l\<C-v>5j$rx", 'block'],
 \ ['$d ve=all', "gg0l\<C-v>5j$d", 'all'],
 \ ['$>', "gg0l\<C-v>5j$>", ''],
 \ ['$y p', "gg0l\<C-v>3j$yGo\<Esc>p", ''],
 \ ['no $ A', "gg0l\<C-v>3jlAXY\<Esc>", ''],
 \ ]
  enew!
  let &ve = s:ve
  call setline(1, s:L)
  let &ul = &ul
  try
    exe "normal! " .. s:keys
    let g:out += [s:lbl .. ' => ' .. string(getline(1, '$')) .. ' ' .. string(getcurpos()[1:2])]
  catch
    let g:out += [s:lbl .. ' !! ' .. v:exception]
  endtry
  set ve=
endfor
call writefile(g:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=60, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="block-dollar-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"block_dollar_append_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
