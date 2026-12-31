#!/usr/bin/env python3
"""CTRL-A / CTRL-X on a hex number keeps the case of that number's last letter, like nvim 0.12.6.

rvim formatted the new number before the delete loop that records the old number's letter
case (HEXUPPER), so the result took its case from the PREVIOUS hex number touched in the
session (fresh session: always lowercase; 0xFE<C-A> -> 0xff). Found by Vim oldtest
test_increment Test_normal_increment_03.

Usage: increment_hex_case_parity.py [rvi-binary]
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
set nrformats=hex
new
func Do(line, keys) abort
  call setline(1, a:line)
  exe "norm! 0" .. a:keys
  let g:out += [a:line .. ' | ' .. strtrans(a:keys) .. ' -> ' .. string(getline(1, '$'))]
endfunc
for s:v in ['0xFE', '0xfe', '0xfF', '0xFf', '0xAb9', '0xaB9', '0x1', '0X1F', '0x0', '-0xFE', '0xFFFFFFFFFFFFFFFF']
  call Do(s:v, "\<C-A>")
  call Do(s:v, "\<C-X>")
  call Do(s:v, "5\<C-A>")
endfor
" sequences: case must not leak from the previous number
call Do('0xAA 0xbb', "\<C-A>w\<C-A>")
call Do('0xbb 0xAA', "\<C-A>w\<C-A>")
call setline(1, ['0xAa', '0xaA', '0xFE', '0xfe'])
exe "norm! ggVG\<C-A>"
let g:out += ['visual ' .. string(getline(1, '$'))]
call setline(1, ['0xAa', '0xaA', '0xFE', '0xfe'])
exe "norm! ggVGg\<C-A>"
let g:out += ['visual g ' .. string(getline(1, '$'))]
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
    with tempfile.TemporaryDirectory(prefix="hexcase-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"increment_hex_case_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
