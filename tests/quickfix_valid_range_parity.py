#!/usr/bin/env python3
"""'$' and '%' ranges of :cdo/:ldo/:cfdo/:lfdo (ADDR_QUICKFIX_VALID) match nvim 0.12.6.

rvim resolved '$' with the size of the whole list (qf_get_size) instead of the
valid size (valid entries, or files for :cfdo/:lfdo), so ':%cfdo', ':$cfdo' and
':$cdo' with a non-error line in the list failed with E16. Found by Vim oldtest
test_cdo Test_cdo/Test_ldo.

Usage: quickfix_valid_range_parity.py [rvi-binary]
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
call writefile(['a', 'b', 'c'], 'Xqf1')
call writefile(['x', 'y'], 'Xqf2')
let s:lines = ['Xqf1:1:a', 'junk line', 'Xqf1:3:c', 'Xqf2:1:x', 'more junk', 'Xqf2:2:y']
for s:cmd in ['cdo', 'ldo', 'cfdo', 'lfdo']
  for s:range in ['', '%', '$', '1,$', '2,$', '$-1,$', '1', '2', '1,2', '.', '.,$', '3', '4', '5', '6', '0']
    if s:cmd[0] == 'c'
      cgetexpr s:lines
    else
      lgetexpr s:lines
    endif
    let g:got = []
    try
      exe s:range .. s:cmd .. ' call add(g:got, fnamemodify(bufname(), ":t") .. ":" .. line("."))'
    catch
      call add(g:got, substitute(v:exception, '^Vim([a-z]*):', '', ''))
    endtry
    let g:out += [s:range .. s:cmd .. ' => ' .. string(g:got)]
    call writefile(g:out, $PARITY_OUT)
    silent! %bwipe!
  endfor
endfor
let g:out += ['done']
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
    with tempfile.TemporaryDirectory(prefix="qfvalid-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"quickfix_valid_range_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
