#!/usr/bin/env python3
"""j/k after a linewise yank/op from a short line keep 'curswant', like nvim 0.12.6 (#502).

do_pending_operator cleared VALID_CHEIGHT where C clears VALID_VIRTCOL, so the stale
virtual column of the operator's start was reused: 8|j3yyj landed on col 5 (nvim col 2).

Usage: jk_column_after_operator_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
LINES = ["abcdefghijkl", "ab", "abcdefghijkl", "abcdefghijkl", "a", "abcdefghijkl", "abcdefghijkl"]
KEYS = ["8|j3yyj", "8|j3yyk", "8|jyyj", "8|jyjj", "8|jdjk", "8|j>>j", "8|jyykj", "8|j2yyjj",
        "6|4jyyk", "6|4jyyj", "8|jgUUj", "8|jy2jk", "8|j=jj", "$jyyj", "8|jyipj"]
PROBE = r"""
let g:out = []
for k in %s
  %%delete _
  call setline(1, %s)
  call cursor(1, 1)
  exe 'normal! ' .. k
  let g:out += [k .. ' -> ' .. string(getcurpos()[1:2]) .. ' want=' .. getcurpos()[4]]
endfor
call writefile(g:out, $PARITY_OUT)
qa!
""" % (repr(KEYS).replace("'", '"'), repr(LINES).replace("'", '"'))


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        probe = Path(tmp) / "p.vim"
        out = Path(tmp) / "out"
        probe.write_text(PROBE)
        env = editor_env(binary, PARITY_OUT=str(out), HOME=tmp, XDG_CONFIG_HOME=tmp,
                   XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp)
        subprocess.run([binary, "--clean", "--headless", "-S", str(probe)], env=env,
                       timeout=60, check=False, capture_output=True)
        return out.read_text().splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvim = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    got, want = run(rvim), run(str(pinned_nvim()))
    ok = sum(a == b for a, b in zip(got, want)) if len(got) == len(want) else 0
    for a, b in zip(got, want):
        if a != b:
            print(f"  rvi:  {a}\n  nvim: {b}")
    print(f"jk_column_after_operator_parity: {ok}/{len(want)} match")
    return 0 if ok == len(want) and want != ["<no output>"] else 1


if __name__ == "__main__":
    sys.exit(main())
