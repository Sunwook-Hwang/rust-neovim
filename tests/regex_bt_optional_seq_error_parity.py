#!/usr/bin/env python3
"""A pattern error inside \\%[...] on the backtracking engine must not poison later patterns.

rvim: regatom() errors inside \\%[] (E369 on \\( or \\%( etc.) returned through `?` before
one_exactly was reset, so every later backtracking-engine pattern using \\(, \\%(, \\|, \\%[ ...
failed with "E369: Invalid item in \\%[]" for the rest of the session. nvim resets the flag
before checking the result. Found by Vim oldtest test_search (Test_invalid_regexp ->
Test_search_regexp / Test_search_smartcase).

Usage: regex_bt_optional_seq_error_parity.py [rvi-binary]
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
func Case(tag, pat) abort
  try
    let g:out += [a:tag .. ' ' .. a:pat .. ' = ' .. string(matchstrpos(['zabcd', 'b|x'], a:pat))]
  catch
    let g:out += [a:tag .. ' ' .. a:pat .. ' !! ' .. v:exception]
  endtry
endfunc
let s:victims = ['\(b\)c', '\%(b\)c', 'x\|c', 'ab\%[cd]', 'a\%[[bc]]', '\v(a)(b)', 'abcd', '\zsbc']
let s:triggers = ['ab\%[\(cd\)]', 'ab\%[\%(cd\)]', 'ab\%[x\|y]', 'a\%[b\%[c]]']
for s:re in [1, 0, 2]
  let &regexpengine = s:re
  for s:t in s:triggers
    call Case('re' .. s:re .. ' trigger', s:t)
    for s:v in s:victims
      call Case('re' .. s:re .. ' after', s:v)
    endfor
  endfor
endfor
set regexpengine=0
for s:t in s:triggers
  call Case('inline trigger', '\%#=1' .. s:t)
  for s:v in s:victims
    call Case('inline after', '\%#=1' .. s:v)
  endfor
endfor
new
call setline(1, ['zabcd', 'b|x'])
set regexpengine=1
silent! call search('ab\%[\(cd\)]')
try
  s/\(b\)c/X/
catch
  let g:out += ['sub !! ' .. v:exception]
endtry
let g:out += ['sub ' .. getline(1)]
" The places of groups, in a string and over the lines of a buffer.
let s:groups = ['\(b\)\?c', '\(x\)\|\(c\)', '\(a\)\(b\)\1\2', '\(ab\)\1', 'b\zec\(d\)', 'a\zs\(b\)', '\(\w\@<!\)\@=a',
      \ '\(ab\)\@<=\(a\)', '\(a.\)\@2<=c', '\(ab\)\@<!c', '\(ab\)\@>c\(\)', '\(\%(a\|b\)*\)\(c\|$\)', '\v(a(b(a(b))))',
      \ '\(b\)\_.\(b\)', '\(b\n\)c', '\(ab\)\n\_.*\1', '\(c\)\_s*\(\w\+\)\_.\{-}\1', '\(b\n\)\@<=c', '\(a\_.\)\@3<=d', '\v^(.*)\n\1$']
for s:re in [1, 2]
  let &regexpengine = s:re
  for s:p in s:groups
    for s:text in ['ababcd', "ab\ncdab", 'éababc', '']
      let g:out += [s:re .. ' ' .. s:p .. ' ' .. string([matchlist(s:text, s:p), matchstrpos(s:text, s:p),
            \ substitute(s:text, s:p, '\=string(submatch(0, 1)) .. submatch(1) .. "|" .. submatch(2)', 'g')])]
    endfor
    %delete _
    call setline(1, ['zababcd', 'cdab', 'cdab', 'éababc', 'aab', ''])
    call cursor(1, 1)
    let g:out += [string([search(s:p, 'W'), getpos('.')[1:2], search(s:p, 'We'), getpos('.')[1:2]])]
    silent! %s//\=string(submatch(0, 1)) .. string(submatch(1, 1)) .. submatch(2)/g
    let g:out += [string(getline(1, '$'))]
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
        cwd=tmp, timeout=60, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="btoneexact-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"regex_bt_optional_seq_error_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
