#!/usr/bin/env python3
"""K / visual K run 'keywordprg' like nvim 0.12.6 (buffer-local, global and :Man).

nv_ident must read the buffer's b_p_kp (falling back to the global 'keywordprg'),
never 'iskeyword': the wrong field made K start ":tab term @,48-57,_,192-255 word".
Covers local and global ':' commands, empty kp (:help), :Man, count and visual K.

Usage: keywordprg_k_parity.py [rvi-binary]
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
" own help tags so the :help cases do not depend on the binary's runtime
call mkdir($HOME .. '/rt/doc', 'p')
call writefile(["*options*\toptions body"], $HOME .. '/rt/doc/kpopts.txt')
call writefile(["options\tkpopts.txt\t/*options*"], $HOME .. '/rt/doc/tags')
let &rtp = $HOME .. '/rt,' .. &rtp
command! -nargs=* -count KP let g:kw = [<q-args>, <count>]
func Rec(label) abort
  let g:out += [a:label .. ' => ' .. string([get(g:, 'kw', ''), &bt, &ft, bufname() =~# '^term:', tabpagenr('$')])]
  unlet! g:kw
endfunc
for [s:lbl, s:set, s:keys] in [
 \ ['local :KP', 'setl kp=:KP', 'K'],
 \ ['global :KP', 'setg kp=:KP | setl kp=', 'K'],
 \ ['local wins', 'setg kp=:help | setl kp=:KP', 'K'],
 \ ['count', 'setl kp=:KP', '3K'],
 \ ['visual', 'setl kp=:KP', 'vjK'],
 \ ['second word', 'setl kp=:KP', 'wK'],
 \ ['kp empty help', 'setg kp= | setl kp=', 'K'],
 \ ['kp :help', 'setl kp=:help', 'K'],
 \ ['kp :Man', 'setg kp& | setl kp=:Man', 'wK'],
 \ ['kp default', 'setg kp& | setl kp<', 'wK'],
 \ ]
  silent! tabonly! | silent! only! | enew!
  call setline(1, ['options ls', 'second'])
  exe s:set
  try
    exe 'normal! ' .. s:keys
  catch
    let g:out += [s:lbl .. ' !! ' .. v:exception]
  endtry
  call Rec(s:lbl)
  silent! helpclose
  setg kp& | setl kp<
endfor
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
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="keywordprg-") as d:
        tmp = Path(d)
        runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
        got, want = run(rvi, tmp, "rvi", runtime), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"keywordprg_k_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
