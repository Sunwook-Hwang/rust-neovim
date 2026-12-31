#!/usr/bin/env python3
"""A quickfix/location jump whose BufEnter autocmd changes the list aborts with E925/E926, like nvim 0.12.6.

rvim: after `au BufEnter X colder` (or setqflist / lolder ...) the jump carried on with the stale
entry and printed a corrupt status like "(4 of 2): msg" instead of E925. Found by Vim oldtest
test_quickfix Test_qflist_statusmsg.

Usage: quickfix_jump_list_changed_parity.py [rvi-binary]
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
call writefile(['a', 'b', 'c'], 'Xqj.txt')
func Case(tag, au, setup, jump) abort
  %bwipe!
  call setqflist([], 'f')
  call setloclist(0, [], 'f')
  exe 'augroup QJ | au! | au BufEnter Xqj.txt ' .. a:au .. ' | augroup END'
  exe a:setup
  let v:statusmsg = ''
  try
    exe a:jump
    let g:out += [a:tag .. ' ok buf=' .. bufname() .. ' lnum=' .. line('.') .. ' msg=' .. v:statusmsg
          \ .. ' qf=' .. getqflist({'nr': 0}).nr .. '/' .. getqflist({'nr': '$'}).nr]
  catch
    let g:out += [a:tag .. ' !! ' .. v:exception .. ' msg=' .. v:statusmsg]
  endtry
  au! QJ
endfunc
call Case('cexpr-colder', 'colder', 'cexpr "1\n2"', 'cexpr "1\n2\n3\nXqj.txt:2:msg"')
call Case('cfirst-colder', 'colder', 'cexpr "1\n2" | cgetexpr "x\nXqj.txt:3:m"', 'cfirst')
call Case('cc-setqflist', 'call setqflist([], "r")', 'cgetexpr "Xqj.txt:2:m"', 'cc 1')
call Case('cnext-setqflist-a', 'call setqflist([{"text": "z"}], "a")', 'cgetexpr "Xqj.txt:1:m\nXqj.txt:2:n"', 'cnext')
call Case('lfirst-lolder', 'lolder', 'lexpr "1\n2" | lgetexpr "Xqj.txt:2:m"', 'lfirst')
call Case('lfirst-setloclist', 'call setloclist(0, [], "r")', 'lgetexpr "Xqj.txt:2:m"', 'lfirst')
call Case('plain', 'let x = 1', 'cgetexpr "Xqj.txt:2:m"', 'cfirst')
call delete('Xqj.txt')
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
    with tempfile.TemporaryDirectory(prefix="qfjump-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"quickfix_jump_list_changed_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
