#!/usr/bin/env python3
"""g CTRL-G (normal, v, V, CTRL-V incl. '$' block, ff/bin/eol/bomb, multibyte) matches nvim 0.12.6.

rvim aborted ("panic in a function that cannot unwind", operators.rs global_rw_at
bounds assert) on blockwise-visual g CTRL-G and on wordcount() in CTRL-V mode
(e.g. from a statusline), killing the editor.

Usage: g_ctrl_g_parity.py [rvi-binary]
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
func Case(k) abort
  let g:out += [strtrans(a:k) .. ' => ' .. execute('norm! ' .. a:k)]
  call writefile(g:out, $PARITY_OUT)
endfunc
new
call Case("g\<c-g>")
call setline(1, ['first line', 'second line'])
for s:ff in ['dos', 'mac', 'unix']
  exe 'set ff=' .. s:ff
  call Case("gojllg\<c-g>")
endfor
call Case("gojllvlg\<c-g>")
call Case("\<Esc>gojllVg\<c-g>")
call Case("\<Esc>gojll\<C-V>kllg\<c-g>")
call Case("\<Esc>goll\<C-V>jhhg\<c-g>")
call Case("\<Esc>gojll\<C-V>k$g\<c-g>")
set bin noeol
call Case("\<Esc>gog\<c-g>")
call Case("\<Esc>go\<C-V>jlg\<c-g>")
set bin& eol&
call setline(1, ['Français', '日本語'])
call Case("\<Esc>gojlg\<c-g>")
call Case("\<Esc>gojvlg\<c-g>")
call Case("\<Esc>goll\<c-v>jlg\<c-g>")
set fenc=utf8 bomb
call Case("\<Esc>goll\<c-v>jlg\<c-g>")
set fenc& nobomb
call Case("\<Esc>gg\<c-v>G$g\<c-g>")
" wordcount() while CTRL-V is active (what a statusline calls on every redraw)
call setline(1, ['first line', 'second line'])
exe "norm! \<Esc>gojll\<C-V>kll\<Cmd>let g:wc = wordcount()\r\<Esc>"
let g:out += ['wordcount in CTRL-V => ' .. string(g:wc)]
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
    with tempfile.TemporaryDirectory(prefix="gctrlg-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"g_ctrl_g_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
