#!/usr/bin/env python3
"""Funcref equality through tv_equal (index/count/list ==/dict ==/assert_equal/uniq) matches nvim 0.12.6.

rvim's func_equal read a FUNC value's name with TypvalRef::as_str_ptr(), which only accepts
STRING, so every FUNC name came back None: any two funcrefs compared EQUAL (index() found the
wrong callback, count() counted everything, assert_equal() passed on different functions), and
a FUNC never equalled a PARTIAL with the same name (lambda == get(lambda, 'func') false).
Found by Vim oldtest test_getvar Test_get_lambda / test_partial Test_compare_partials.

Usage: funcref_tv_equal_parity.py [rvi-binary]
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
func s:Loc(...)
endfunc
func g:Dm(...) dict
endfunc
let g:F = {
 \ 'strlen': function('strlen'), 'strlen2': function('strlen'), 'getline': function('getline'),
 \ 'ref': funcref('strlen'), 'loc': function('s:Loc'), 'loc2': function('<SID>Loc'),
 \ 'lam': {-> 7}, 'lamf': v:null, 'lamname': v:null,
 \ 'p1': function('s:Loc', [1]), 'p1b': function('s:Loc', [1]), 'p2': function('s:Loc', [2]),
 \ 'pd': function('Dm', {'a': 1}), 'pd2': function('Dm', {'a': 1}), 'pd3': function('Dm', {'a': 2}),
 \ 'pe': function('Dm', {}),
 \ }
let g:F.lamf = get(g:F.lam, 'func')
let g:F.lamname = function(get(g:F.lam, 'name'))
let g:F.p1f = get(g:F.p1, 'func')
let s:keys = sort(keys(g:F))
for a in s:keys
  for b in s:keys
    let A = g:F[a]
    let B = g:F[b]
    let g:out += [printf('%s %s idx=%d cnt=%d list=%d dict=%d assert=%d op=%d is=%d isnot=%d ic=%d', a, b,
          \ index([A], B), count([A, A], B), [A] == [B], {'k': A} == {'k': B},
          \ assert_equal(A, B) == 0, A == B, A is B, A isnot B, A ==? B)]
  endfor
endfor
let v:errors = []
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
    with tempfile.TemporaryDirectory(prefix="funceq-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad[:20]:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"funcref_tv_equal_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
