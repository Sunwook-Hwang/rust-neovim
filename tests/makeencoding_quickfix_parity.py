#!/usr/bin/env python3
"""Quickfix input is decoded with 'makeencoding' (buffer-local, then global) like nvim 0.12.6.

:make / :grep / :cfile / :lfile read the current buffer's b_p_menc and
fall back to the global 'makeencoding'. A bulk offset migration mapped the local
BUFFER_ENCODING (b_p_menc) to the same-named base constant for b_p_fenc, so rvi decoded
the errors with 'fileencoding': a latin1 :make output showed "caf\\xe9" whenever the
buffer had fenc=utf-8, and a buffer-local 'makeencoding' was ignored.

Usage: makeencoding_quickfix_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
call writefile(0z663A313A636166E9206572720A, 'err.latin1')
call writefile(['héllo'], 'u8.txt')
func Rec(label) abort
  let g:out += [a:label .. ' => ' .. string(map(getqflist() + getloclist(0), 'v:val.text'))]
  call setqflist([], 'f') | call setloclist(0, [], 'f')
endfunc
edit u8.txt
setlocal fileencoding=utf-8
set makeencoding=latin1
cgetfile err.latin1 | call Rec('cgetfile global latin1')
lgetfile err.latin1 | call Rec('lgetfile global latin1')
set makeprg=cat\ err.latin1
silent make!
call Rec('make global latin1')
set grepprg=cat
silent grep! err.latin1
call Rec('grep global latin1')
setlocal makeencoding=utf-8
cgetfile err.latin1 | call Rec('cgetfile local utf-8 wins')
silent make!
call Rec('make local utf-8 wins')
setlocal makeencoding< fileencoding=latin1
set makeencoding=
cgetfile err.latin1 | call Rec('cgetfile fenc latin1 ignored')
call writefile(g:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str, runtime: Path | None = None) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env={"PATH": "/usr/bin:/bin", "HOME": str(tmp), "PARITY_OUT": str(out),
             **({"VIMRUNTIME": str(runtime)} if runtime else {})},
        cwd=tmp, timeout=60, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    return (out.read_text(encoding="utf-8", errors="backslashreplace").splitlines()
            if out.exists() else ["<no output>"])


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="makeencoding-") as d:
        tmp = Path(d)
        runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
        got, want = run(rvi, tmp, "rvi", runtime), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"makeencoding_quickfix_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
