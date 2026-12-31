"""T{char} / dT{char} / ; , after T stop just after the char, like nvim 0.12.6.

rvim (since 54df92db) backed up by the length of an EMPTY cluster slice for a single-byte
target, so T landed ON the char (like F) and dT/cT/yT took one char too many. Found by Vim
oldtest test_cpoptions Test_cpo_semicolon.

Usage: charsearch_till_backward_parity.py [rvi-binary]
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
new
func Do(line, keys) abort
  call setline(1, a:line)
  call setreg('"', '')
  exe "norm! " .. a:keys
  let g:out += [a:line .. ' | ' .. a:keys .. ' -> ' .. col('.') .. ' ' .. string(getline(1)) .. ' reg=' .. string(@")]
endfunc
for s:l in ['bbb yee yoo four', 'a b c d', 'xyy', 'aé bé cé', 'ab日本cd日e']
  for s:k in ['$Ty', '$2Ty', '$dTy', '$cTyZ', '$yTy', '$Tb', '$dTa', '$T ', '$Té', '$T日', '$dT日', '$Ty;', '$Ty,', '$Ty;;', '0ty;', '0ty,', '$Fy;', '$vTyd', '$Tyx', '$TyiQ']
    call Do(s:l, s:k)
  endfor
endfor
set cpo+=;
call Do('ddd yee yoo four', '$Ty;;D')
call Do('aaa two three four', '0tt;;D')
set cpo-=;
call Do('ddd yee yoo four', '$Ty;;D')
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
    print(f"charsearch_till_backward_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
