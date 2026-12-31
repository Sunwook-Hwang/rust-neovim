"""'findfunc' :find/:sfind/:tabfind past the last match report E347 with nvim 0.12.6's text.

rvim's findfunc path built its own message, "No more file "X" in path", while nvim (and
rvim's own 'path' search) say "No more file "X" found in path". Found by Vim oldtest
test_findfile Test_findfunc.

Usage: findfunc_e347_text_parity.py [rvi-binary]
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
func FindFunc(pat, cmdexpand)
  return ['Xa', 'Xb']
endfunc
set findfunc=FindFunc
for c in ['find Xa', '2find Xa', '3find Xa', 'find Xnone', 'sfind Xa', '3sfind Xa', '3tabfind Xa']
  try
    exe c
    call add(g:out, c . ' ok')
  catch
    call add(g:out, c . ' ' . v:exception)
  endtry
endfor
func NoneFunc(pat, cmdexpand)
  return []
endfunc
set findfunc=NoneFunc
try | find Xq | catch | call add(g:out, v:exception) | endtry
set findfunc=
try | 3find Xnothere | catch | call add(g:out, v:exception) | endtry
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
    print(f"findfunc_e347_text_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
