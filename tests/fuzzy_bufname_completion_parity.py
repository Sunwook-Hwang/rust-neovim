#!/usr/bin/env python3
"""Buffer-name completion with 'wildoptions' fuzzy (getcompletion(..., 'buffer') and :b <Tab>)
matches nvim 0.12.6, including zero matches.

rvim aborted: with no fuzzy match ExpandBufnames passed an empty slice's dangling pointer
to fuzzymatches_to_strmatches, which frees the array it is given. Found by Vim oldtest
test_cmdline Test_fuzzy_completion_bufname.

Usage: fuzzy_bufname_completion_parity.py [rvi-binary]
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
func Case(e) abort
  try
    let g:out += [a:e .. ' = ' .. string(eval(a:e))]
  catch
    let g:out += [a:e .. ' !! ' .. v:exception]
  endtry
  call writefile(g:out, $PARITY_OUT)
endfunc
for s:wop in ['', 'fuzzy']
  exe 'set wildoptions=' .. s:wop
  call Case('getcompletion("zzz", "buffer")')
  call Case('getcompletion("*", "buffer")')
endfor
edit SomeRandomFileWithLetters.txt
edit other.txt
enew
for s:wop in ['', 'fuzzy']
  exe 'set wildoptions=' .. s:wop
  for s:p in ['zzz', '*', 'SRFWL', 'S*FileWithLetters.txt', 'oth', 'txt', '']
    call Case('getcompletion("' .. s:p .. '", "buffer")')
  endfor
  for s:k in [":b SRFWL\t\<C-B>\"\r", ":b S*FileWithLetters.txt\t\<C-B>\"\r", ":b zzz\t\<C-B>\"\r"]
    call feedkeys(s:k, 'tx')
    let g:out += [&wop .. ' ' .. @:]
    call writefile(g:out, $PARITY_OUT)
  endfor
endfor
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
    with tempfile.TemporaryDirectory(prefix="fuzzybuf-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"fuzzy_bufname_completion_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
