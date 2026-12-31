#!/usr/bin/env python3
"""What only a watcher of a scope refers to outlives a garbage collection.

A closure given to `dictwatcheradd()` keeps the variables of the function it was made in. The collector followed the
watchers of the dictionaries it found through values, but not those of g:, v: and s:, so the next change of such a scope
used freed variables, which ended the editor. nvim 0.12.6 loses them for every scope and says E121: it is not asked.

usage: dict_watcher_scope_gc_verify.py <binary>
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

SCRIPT = r"""
let v:testing = 1
let s:out = []
function! Watch(dict, name) abort
  let big = repeat('x', 700)
  let list = [big, {'a': 1}]
  call dictwatcheradd(a:dict, 'watched*', {d, k, c -> add(s:out, a:name .. ' ' .. k .. ' ' .. string(c) .. len(big) .. len(list) .. list[1].a)})
endfunction
function! Churn() abort
  let churn = map(range(300), {i -> [repeat('y', 700) .. i, {'a': i}]})
  unlet churn
  call test_garbagecollect_now()
endfunction
function! Local() abort
  call Watch(l:, 'l:')
  for round in range(3)
    call Churn()
    let l:watched = round
    let l:watched2 = [round]
  endfor
  unlet l:watched2
endfunction
let s:names = split($SCOPES)
for s:name in s:names
  if s:name ==# 'l:'
    call Local()
  elseif s:name ==# 'v:'
    " no new names there: v:statusmsg
    function! WatchVim() abort
      let big = repeat('x', 700)
      let list = [big]
      call dictwatcheradd(v:, 'statusmsg', {d, k, c -> add(s:out, k .. string(c.new) .. len(big) .. len(list))})
    endfunction
    call WatchVim()
    for s:round in range(3)
      call Churn()
      let v:statusmsg = 'c' .. s:round
    endfor
  else
    " nothing refers to the scope while the collector runs
    execute 'call Watch(' .. s:name .. ', s:name)'
    for s:round in range(3)
      call Churn()
      execute 'let ' .. s:name .. 'watched = s:round'
      execute 'let ' .. s:name .. 'watched2 = [s:round]'
    endfor
    execute 'unlet ' .. s:name .. 'watched2'
  endif
endfor
call writefile(s:out + ['done'], $OUT)
qa!
"""
def run(binary: Path, scopes: str) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        script, out = Path(directory, "t.vim"), Path(directory, "out")
        script.write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
            env=editor_env(binary, directory, OUT=str(out), SCOPES=scopes), cwd=directory, stdin=subprocess.DEVNULL,
            capture_output=True, timeout=60,
        )
        lines = out.read_text(errors="replace").splitlines() if out.exists() else []
        return lines or [f"no answer, status {done.returncode}"]


def expected(scope: str) -> list[str]:
    if scope == "v:":
        return [f"statusmsg'c{n}'7001" for n in range(3)] + ["done"]
    lines = []
    for n in range(3):
        old = (f"'old': {n - 1}, ", f"'old': [{n - 1}], ") if n else ("", "")
        lines += [f"{scope} watched {{{old[0]}'new': {n}}}70021", f"{scope} watched2 {{{old[1]}'new': [{n}]}}70021"]
    return [*lines, f"{scope} watched2 {{'old': [2]}}70021", "done"]


def main() -> int:
    binary = Path(sys.argv[1]).resolve()
    failed = False
    for scope in ("b:", "w:", "t:", "l:", "g:", "s:", "v:"):
        got = run(binary, scope)
        if got != expected(scope):
            failed = True
            print(f"FAIL {scope}\n got  {got}\n want {expected(scope)}")
    print("FAIL" if failed else "PASS: 7 scopes")
    return failed


if __name__ == "__main__":
    sys.exit(main())
