#!/usr/bin/env python3
"""Quickfix parsing keeps the list when a line is ignored (%-) or folded into the previous entry (%C/%Z).

nvim's qf_parse_line returns QF_IGNORE_LINE for '%-' matches and for continuation lines merged
into the previous entry; qf_init_ext just moves on. rvim's reovim_qf_process_line mapped every
status other than QF_OK/EOF to LineStatus::Error, so ANY such line threw the whole list away
(:cgetexpr/:make/:cfile left the old list, getqflist({'lines':..}) returned nothing).
Found by Vim oldtest test_quickfix Test_efm / Test_efm1 / Test_efm2.

Usage: quickfix_efm_ignore_continuation_parity.py [rvi-binary]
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
func Show(tag, l) abort
  let g:out += [a:tag .. ' ' .. strtrans(string(map(copy(a:l),
        \ '[v:val.text, v:val.valid, v:val.lnum, v:val.col, v:val.type, bufname(v:val.bufnr)]')))]
endfunc
func Case(efm, lines) abort
  let &efm = a:efm
  call setqflist([], 'f')
  cgetexpr ['Xold:9:old']
  try
    exe 'cgetexpr' string(a:lines)
    call Show(a:efm .. ' cget nr=' .. getqflist({'nr': '$'}).nr, getqflist())
    exe 'caddexpr' string(a:lines)
    call Show(a:efm .. ' cadd', getqflist())
    exe 'lgetexpr' string(a:lines)
    call Show(a:efm .. ' lget', getloclist(0))
    call Show(a:efm .. ' lines', getqflist({'efm': a:efm, 'lines': a:lines}).items)
    call writefile(a:lines, 'Xerrs')
    cfile Xerrs
    call Show(a:efm .. ' cfile', getqflist())
  catch
    let g:out += [a:efm .. ' !! ' .. v:exception]
  endtry
endfunc
call Case('%f:%l:%m,%-G%.%#', ['Xa:3:x', 'junk', 'Xb:4:y'])
call Case('%-G%.%#,%f:%l:%m', ['Xa:3:x', 'junk'])
call Case('%f:%l:%m,%-Ggg', ['Xa:3:x', 'gg', 'Xb:4:y'])
call Case('%f:%l:%m,%+Ggg%.%#', ['Xa:3:x', 'gg here'])
call Case('%EEEE%m,%WWWW%m,%+CCCC%.%#,%-GGGG%.%#', ['WWWW', 'GGGG', 'ZZZZ', 'EEEE', 'CCCC', 'YYYY'])
call Case('%E%f:%l:%m,%C%m,%Z', ['Xa:1:first', 'second', 'third', '', 'Xb:2:other'])
call Case('%E%f:%l:%m,%-C%.%#,%Z--', ['Xa:1:first', 'skip me', '--', 'Xb:2:other'])
call Case('%A%f:%l:%m,%C%\s%#%m,%Z', ['Xa:1:msg', '  more', ''])
call Case('%E%f(%l) : %m,%-Z%p^', ['Xa(5) : err', '   ^'])
call Case('%-P[%f],%-Q,%l:%m', ['[Xp]', '1:in p', '2:in p too', '', '9:no file'])
call Case('%+P[%f],%+Q,%l:%m', ['[Xp]', '1:in p'])
call Case('%-O%f:%m,%f:%l:%m', ['Xa:3:x'])
call Case('  File "%f"\, line %l%.%#,%C    %.%#,%Z%m', ['  File "Xp.py", line 3, in f', '    x()', 'NameError: x'])
call delete('Xerrs')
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
    with tempfile.TemporaryDirectory(prefix="qfignore-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:12]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"quickfix_efm_ignore_continuation_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
