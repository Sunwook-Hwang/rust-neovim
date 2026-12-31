#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of everything that reads a value by its kind.

Every pair of values of every kind (null ones and shared containers too) goes through the comparison operators, `+`, `..`
and `extend()`; every single value goes through the builtins that look into it, with their error texts.

usage: value_payload_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SCRIPT = r"""
let s:out = []
func s:Try(expr) abort
  " nvim crashes on it
  if a:expr =~# '^call(v:_null_\(list\|dict\)'
    return
  endif
  try
    let text = string(eval(a:expr))
  catch
    let text = v:exception
  endtry
  call add(s:out, substitute(a:expr .. ' => ' .. substitute(text, '\n', '~', 'g'), '<lambda>\d\+', '<lambda>', 'g'))
endfunc
func s:Statement(command) abort
  let g:o = []
  try
    let text = execute(a:command)
  catch
    let text = v:exception
  endtry
  call add(s:out, a:command .. ' => ' .. substitute(text, '\n', '~', 'g') .. string(g:o))
endfunc
func F(...)
  return a:000
endfunc
let g:l = [1, 'a', [2]]
let g:d = {'a': 1, 'n': {}}
let g:b = 0z0102
let g:P = function('F', [1], {'k': 1})
let g:values = ['0', '1', '-7', '0.0', '1.5', "''", "'a'", "'A'", "'12'", 'v:true', 'v:false', 'v:null', '[]', 'g:l', "[1, 'a', [2]]",
      \ '{}', 'g:d', "{'a': 1, 'n': {}}", '0z', 'g:b', '0z0102', "function('F')", "function('len')", 'g:P', "function('F', [1])",
      \ 'v:_null_string', 'v:_null_list', 'v:_null_dict', 'v:_null_blob']
for g:one in g:values
  for g:two in g:values
    for s:op in ['==', '!=', '==?', 'is', 'isnot', '>', '<=', '=~', '+', '..', '-']
      call s:Try(g:one .. ' ' .. s:op .. ' ' .. g:two)
    endfor
    call s:Try('extend(copy(' .. g:one .. '), ' .. g:two .. ')')
    call s:Try('index([' .. g:one .. '], ' .. g:two .. ')')
    call s:Try('get(' .. g:one .. ', ' .. g:two .. ', "none")')
    call s:Try('call(' .. g:one .. ', ' .. g:two .. ')')
    call s:Try('function(' .. g:one .. ', ' .. g:two .. ')')
  endfor
  for s:call in ['empty(%s)', 'len(%s)', 'string(%s)', 'json_encode(%s)', 'json_encode([%s])', 'msgpackdump([%s])', 'type(%s)', 'str2nr(%s)',
        \ 'float2nr(%s)', 'abs(%s)', 'copy(%s)', 'deepcopy(%s)', 'reverse(copy(%s))', 'function(%s)', 'funcref(%s)', 'call(%s, [])', 'call(%s, [3], g:d)',
        \ 'get(%s, "name")', 'get(%s, "func")', 'get(%s, "args")', 'get(%s, "dict")', 'get(%s, "arity")', 'get(%s, "nope")', 'get(%s, 0)',
        \ 'blob2list(%s)', 'list2blob(%s)', '%s[0]', '%s[0:1]', '%s[-1:]', '!%s', '-%s', '%s ? 1 : 0', 'join(%s)', 'keys(%s)', 'max(%s)',
        \ 'printf("%%d", %s)', 'printf("%%s", %s)', 'printf("%%f", %s)', 'luaeval("_A", %s)', 'items(%s)']
    call s:Try(printf(s:call, g:one))
  endfor
  for s:walk in ['for g:x in %s | call add(g:o, g:x) | endfor', 'let [g:x; g:y] = %s', 'let g:c = copy(%s) | lockvar g:c | unlockvar g:c']
    call s:Statement(printf(s:walk, g:one))
  endfor
endfor
call writefile(s:out + ['END'], $OUT, 'b')
qall!
"""


def run(binary: Path, home: Path) -> list[bytes]:
    home.mkdir()
    (home / "probe.vim").write_text(SCRIPT, encoding="utf-8")
    out = home / "out.txt"
    result = subprocess.run(
        [str(binary), "--clean", "--headless", "-n", "-S", "probe.vim"],
        env=editor_env(binary, home, OUT=str(out)), cwd=home, capture_output=True, timeout=240,
    )
    lines = out.read_bytes().replace(str(home).encode(), b"<home>").split(b"\n") if out.is_file() else []
    if lines[-1:] != [b"END"]:
        raise SystemExit(f"{binary}: ended early (exit code {result.returncode})\n{result.stderr[-2000:]!r}")
    return lines


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="value-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    failed = [(nvim, rvim) for nvim, rvim in zip(want, got) if nvim != rvim]
    for nvim, rvim in failed[:15]:
        print(f"nvim {nvim[:300]!r}\nrvim {rvim[:300]!r}")
    if len(want) < 14000:
        raise SystemExit(f"FAIL: the probe stopped early, {len(want)} rows")
    if failed or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} rows differ (rvim made {len(got)})")
    print(f"PASS: {len(want)} rows are the same")


if __name__ == "__main__":
    main()
