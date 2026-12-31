#!/usr/bin/env python3
"""Operators on an empty region behave like nvim 0.12.6, with and without 'cpo' E.

do_pending_operator's empty_region_error is true only when 'cpoptions' contains
E. The inverted test made c/d on an empty region (ci( on "()", ci" on "", c0 at
column 0) beep instead of operating, so the following typed text ran as Normal
mode commands, and made 'cpo' E stop raising the error.

Usage: keywordprg_k_parity.py [rvi-binary]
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
for [s:cpo, s:lbl, s:text, s:keys] in [
 \ ['', 'c0 col0', ['abc'], "0c0X\<Esc>"],
 \ ['', 'ci( empty', ['f()'], "f(ci(arg\<Esc>"],
 \ ['', 'ci" empty', ['x = ""'], "f\"ci\"hi\<Esc>"],
 \ ['', 'cit empty', ['<a></a>'], "citT\<Esc>"],
 \ ['', 'ci[ multibyte', ['한[]글'], "f[ci[漢\<Esc>"],
 \ ['', 'di( dot', ['f() g(x)'], "f(di(fx."],
 \ ['', 'X col0', ['abc', 'def'], "0X"],
 \ ['', 'dh col0', ['abc'], "0dh"],
 \ ['', 'yi( empty', ['f()'], "f(yi("],
 \ ['', 'visual c', ['ab'], "vcZ\<Esc>"],
 \ ['E', 'c0 col0', ['abc'], "0c0X\<Esc>"],
 \ ['E', 'ci( empty', ['f()'], "f(ci(arg\<Esc>"],
 \ ['E', 'di( dot', ['f() g(x)'], "f(di(fx."],
 \ ['E', 'X col0', ['abc', 'def'], "0X"],
 \ ['E', 'yi( empty', ['f()'], "f(yi("],
 \ ]
  enew!
  set cpo&
  exe 'set cpo+=' .. s:cpo
  call setline(1, s:text)
  call setreg('0', 'old')
  call feedkeys('ggAq' .. "\<Esc>0", 'tx')
  try
    call feedkeys(s:keys, 'tx')
  catch
    let g:out += [s:cpo .. s:lbl .. ' !! ' .. v:exception]
  endtry
  let g:out += [s:cpo .. ' ' .. s:lbl .. ' => ' .. string([getline(1, '$'), mode(), getreg('0'), undotree().seq_last, getcurpos()[1:2]])]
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
    with tempfile.TemporaryDirectory(prefix="empty-region-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"empty_region_operator_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
