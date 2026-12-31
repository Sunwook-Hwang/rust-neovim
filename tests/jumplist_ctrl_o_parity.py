#!/usr/bin/env python3
"""CTRL-O / CTRL-I / g; / g, walk the jump and change lists like nvim 0.12.6.

The first CTRL-O after a jump appends the cursor position (setpcmark) and must
then step from the NEW list length; a stale pre-setpcmark index made CTRL-O
skip one entry. Covers every 'jumpoptions' value, counts, CTRL-I back, '' and
`` jumps, :jumps, getjumplist(), the change list and two buffers.

Usage: jumplist_ctrl_o_parity.py [rvi-binary]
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
func Rec(label) abort
  let g:out += [a:label .. ' => ' .. line('.') .. ' ' .. string(getjumplist()[1]) .. ' ' .. string(map(copy(getjumplist()[0]), {_, j -> j.lnum}))]
endfunc
enew!
call setline(1, map(range(1, 30), {_, v -> 'line' .. v}))
for s:jo in ['', 'stack', 'view', 'clean', 'stack,clean']
  let &jumpoptions = s:jo
  clearjumps
  normal! gg
  normal! 5G
  normal! 10G
  normal! 15G
  exe "normal! \<C-o>" | call Rec(s:jo .. ' C-o')
  exe "normal! \<C-o>" | call Rec(s:jo .. ' C-o2')
  exe "normal! 1\<Tab>" | call Rec(s:jo .. ' C-i')
  exe "normal! 1\<Tab>" | call Rec(s:jo .. ' C-i2')
  normal! 20G
  exe "normal! 2\<C-o>" | call Rec(s:jo .. ' 2C-o')
  exe "normal! 9\<C-o>" | call Rec(s:jo .. ' 9C-o')
  normal! 3GG''
  exe "normal! \<C-o>" | call Rec(s:jo .. " '' C-o")
  normal! 7G
  exe "normal! \<C-o>" | call Rec(s:jo .. '  C-o')
  let g:out += [s:jo .. ' :jumps ' .. string(split(execute('jumps'), "\n"))]
endfor
set jumpoptions&
" change list
enew!
call setline(1, map(range(1, 20), {_, v -> 'c' .. v}))
for s:l in [3, 8, 13, 18]
  exe s:l .. 'normal! Ax'
  let &ul = &ul
endfor
normal! gg
for s:k in ['g;', 'g;', 'g,', '2g;', 'g,', '9g;']
  try
    exe 'normal! ' .. s:k
    let g:out += ['chg ' .. s:k .. ' => ' .. line('.') .. ' ' .. string(getchangelist()[1])]
  catch
    let g:out += ['chg ' .. s:k .. ' !! ' .. v:exception]
  endtry
endfor
" two buffers
enew!
call setline(1, ['b2 a', 'b2 b', 'b2 c'])
normal! 3G
buffer 1
normal! 10G
exe "normal! \<C-o>" | call Rec('buf C-o')
exe "normal! \<C-o>" | call Rec('buf C-o2')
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
    with tempfile.TemporaryDirectory(prefix="jumplist-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"jumplist_ctrl_o_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
