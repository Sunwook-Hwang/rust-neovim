"""Repeating a charwise Visual operator with . after gj/gk/g$ on a wrapped line covers the same
width as the original, like nvim 0.12.6.

rvim (after v0.3.4-hotfix.1) changed/deleted the wrong number of chars when the cursor was
moved by a display-line motion before ., so d lost data. Found by Vim oldtest test_listlbr
Test_virtual_char_and_block.

Usage: visual_repeat_after_gj_parity.py [rvi-binary]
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
vnew
vertical resize 20
for s:o in ['linebreak', 'nolinebreak', 'linebreak list', 'linebreak showbreak=>']
  exe 'setl ts=8 sw=4 sts=4 sbr= wrap nolist ' .. s:o
  for s:k in ["0f-lv3lc2222\<Esc>bgj.", "0f-lv3lc2222\<Esc>j.", "0f-lv3lc2222\<Esc>gj.", "0f-lv3lc2222\<Esc>0gj.", "0f-lv3ld0gj.", "0f-lv3ly0gj", "0f-lv3l~gj.", "0f-lv3lUgk.", "0f-lv3lr#0gj.", "0f-lv3ld0g$."]
    call setline(1, "1111-1111-1111-11-1111-1111-1111")
    exe "norm! " .. s:k
    let g:out += [s:o .. ' ' .. strtrans(s:k) .. ' -> ' .. getline(1) .. ' col ' .. col('.')]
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
    print(f"visual_repeat_after_gj_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
