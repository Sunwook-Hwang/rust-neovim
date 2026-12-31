"""J/gJ/:join put the cursor where nvim 0.12.6 does, for 'cpoptions' with and without q.

rvim checked cpo flag 'j' instead of 'q' (CPO_JOINCOL) for the cursor column after a
multi-line join, so cpo+=q was ignored. Found by Vim oldtest
test_cpoptions Test_cpo_q.

Usage: join_cpo_q_cursor_parity.py [rvi-binary]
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
for s:cpo in ['', 'q']
  let &cpo = 'aABceFs_' .. s:cpo
  for s:k in ['gg4J', 'gg2J', 'gg3gJ', 'ggJ', 'gg5J', 'ggVjjJ', ':1,3join', ':1,4join!']
    call setline(1, ['one', '  two', 'three', 'four', 'five'])
    silent! 6,$d
    if s:k[0] ==# ':'
      1
      exe s:k[1:]
    else
      exe 'norm! ' .. s:k
    endif
    let g:out += ['cpo+=' .. s:cpo .. ' ' .. s:k .. ' -> ' .. string(getpos('.')) .. ' ' .. string(getline(1, '$'))]
  endfor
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
    print(f"join_cpo_q_cursor_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
