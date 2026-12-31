"""reg_executing() stays set across getchar()/input() inside a function run by a macro, like nvim 0.12.6.

@q running :call F() (through a mapping or directly): in nvim reg_executing() is 'q' before
and after a getchar()/input() inside F, because every Ex command restores it when it ends.
Compiled function bodies (19b32d50, RS-044) ran their statements without that restore, so
rvim cleared it. Found by Vim oldtest test_functions Test_reg_executing_and_recording.

Usage: reg_executing_getchar_parity.py [rvi-binary]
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
func! R_getchar0() abort
  let g:regs += [reg_executing()]
  let g:t = getchar(0)
  let g:regs += [reg_executing()]
endfunc
func! R_getchar() abort
  let g:regs += [reg_executing()]
  let g:t = getchar()
  let g:regs += [reg_executing()]
endfunc
func! R_getcharstr() abort
  let g:regs += [reg_executing()]
  let g:t = getcharstr(0)
  let g:regs += [reg_executing()]
endfunc
func! R_input() abort
  let g:regs += [reg_executing()]
  let g:t = input('?')
  let g:regs += [reg_executing()]
endfunc
func! R_call() abort
  let g:regs += [reg_executing()]
  call getchar(0)
  let g:regs += [reg_executing()]
  call R_getchar0()
  let g:regs += [reg_executing()]
endfunc
func! R_loop() abort
  for i in range(2)
    let g:regs += [reg_executing()]
    let g:t = getchar(0)
  endfor
  try
    let g:t = getchar(0)
  finally
    let g:regs += [reg_executing()]
  endtry
  let g:regs += [reg_executing()]
endfunc
" through a mapping and through a direct register
for s:name in ['getchar0', 'getchar', 'getcharstr', 'input', 'call', 'loop']
  let s:call = ':call R_' .. s:name .. '()'
  exe 'map W ' .. s:call .. '<CR>'
  for [s:how, s:reg] in [['map', 'W'], ['reg', s:call .. "\r"]]
    let g:regs = []
    call setreg('q', s:reg)
    call feedkeys("@qyyyy\<CR>", 'xt')
    let g:out += [s:name .. ' ' .. s:how .. ' ' .. string(g:regs)]
  endfor
endfor
" once the register is done it is no longer executing
let g:out += ['after ' .. reg_executing()]
unmap W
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
        cwd=tmp, timeout=60, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"reg_executing_getchar_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
