#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of do_string_sub(): substitute() and the :s modifiers of a file name.

Every text, pattern, replacement and flag of the lists below in all combinations, with both regexp engines and
'ignorecase' on and off; then callbacks that fail, set 'cpoptions' or substitute() again, and arguments of a wrong type.

usage: do_string_sub_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

SCRIPT = r"""
let s:out = []
func s:Run(expr) abort
  let g:got = 'none'
  let messages = execute('silent! let g:got = ' .. a:expr)
  call add(s:out, a:expr .. ' => ' .. string(g:got) .. ' | ' .. substitute(messages, '\n', '~', 'g') .. ' | ' .. &cpo)
endfunc
func Upper(m)
  return toupper(join(a:m, '-'))
endfunc
func Fail(m)
  return [][3]
endfunc
func SetCpo(m)
  set cpo=aAB
  return 'x'
endfunc
func EmptyCpo(m)
  set cpo=
  return 'x'
endfunc
func Again(m)
  return substitute(a:m[0], '.', '<&>', 'g')
endfunc
let s:texts = ['', 'a', 'aaa', 'abcabc', 'a b  c', "a\r\nb", "x\ny\n", 'é가a', "e\u0301e\u0301", "ab\xe9", 'Kk', "\u212ak", 'a.b.c']
let s:pats = ['', 'a', 'x*', '^', '$', '^a', 'b\zs', 'a\zeb', '\(a\)\(b\)\?', '.', '\w\+', '\n', '[[:space:]]*', '\(', 'k', '\<', '\zeb\zs',
      \ '\(\w\@<!\)\@=', '\%(a\)\@<=b', 'b*\ze']
let s:subs = ['', 'X', '[&]', '\1\2\0', '\u&\l\1', '\U&\Ez', '\\', "a\nb", '\n\r\t', '~', '\=submatch(0) .. 1', '\=nothing', '\=[1, 2]']
for s:engine in [1, 2]
  let &regexpengine = s:engine
  for &ignorecase in [0, 1]
    for s:t in s:texts
      for s:p in s:pats
        for s:s in s:subs
          for s:f in ['', 'g']
            call s:Run(printf('substitute(%s, %s, %s, %s)', string(s:t), string(s:p), string(s:s), string(s:f)))
          endfor
        endfor
      endfor
    endfor
  endfor
endfor
set regexpengine& ignorecase&
for s:t in s:texts
  for s:p in ['.', 'b', 'x*', '\(a\)\(b\)\?']
    for s:f in ['', 'g', 'gx', 'xg']
      for s:c in ["function('Upper')", "function('Fail')", "function('SetCpo')", "function('EmptyCpo')", "function('Again')",
            \ "function('nothere')", "{m -> 'v'}", "{m -> [1]}", "{m -> m[0] .. m[1]}"]
        set cpo&vim
        call s:Run(printf('substitute(%s, %s, %s, %s)', string(s:t), string(s:p), s:c, string(s:f)))
      endfor
    endfor
  endfor
endfor
for s:a in ['[], [], [], []', '"a", [], {}, []', '"a", "a", [], ""', '"a", "a", 1.5, "g"', '1, 1, 2, "g"', '"a", "a", v:null, "g"', 'v:_null_string, "x*", "y", "g"']
  call s:Run('substitute(' .. s:a .. ')')
endfor
for s:m in [':s?a?b?', ':gs?a?b?', ':gs?x*?-?', ':s?\(a\)?\1\1?', ':gs?a?b?:s?b?cc?:e', ':t:s?.c?.d?', ':s?a', ':gs?a??', ':s?(?&?', ':gs?.?&&?:r']
  for s:n in ['', 'a', '/a/ba.c', 'aaa', 'é가a.c']
    call s:Run(printf('fnamemodify(%s, %s)', string(s:n), string(s:m)))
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
    with tempfile.TemporaryDirectory(prefix="string-sub-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    failed = [(nvim, rvim) for nvim, rvim in zip(want, got) if nvim != rvim]
    for nvim, rvim in failed[:15]:
        print(f"nvim {nvim[:300]!r}\nrvim {rvim[:300]!r}")
    if failed or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} substitutions differ (rvim made {len(got)})")
    print(f"PASS: {len(want)} substitutions are the same")


if __name__ == "__main__":
    main()
