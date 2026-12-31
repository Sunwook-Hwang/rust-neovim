#!/usr/bin/env python3
"""`sort()` and `uniq()` in the mode "n" give nvim 0.12.6's order and errors, for less than its work.

A Float was turned into a text and read back at every comparison: 1.4 times nvim. It is ranked once
now, by the six digits that its text has, so 1.0000001 and 1.0 stay in the order they had.

Usage: sort_numeric_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
COUNT = 20000
SETUP = f"let f = map(range({COUNT}), 'v:val * 7919 % {COUNT} * 1.5') | let i = map(range({COUNT}), 'v:val * 7919 % {COUNT}')"
# The command, and how much of nvim's work it may take.
COST = [("call sort(copy(f), 'n')", 0.5), ("call sort(copy(i), 'n')", 0.5), ("call uniq(copy(f), 'n')", 1.1)]
PROBE = r"""
let g:out = []
let s:loop = [1] | call add(s:loop, s:loop)
let s:dict = {'a': 1} | let s:dict.a = s:dict
let s:leaves = [0, 1, -1, 3, 1000000, 1000001, 9223372036854775807, -9223372036854775807, 0.0, -0.0,
      \ 1.0, 1.0000001, 1.00001, 1000000.4, 1000001.4, 1.5e300, -2.5e-300, 0.1, 1.0/0.0, -1.0/0.0,
      \ 0.0/0.0, '5', 'abc', '', '-3', v:true, v:false, v:null, 0z12, 0z]
let s:nodes = s:leaves + [[], [7], {}, {'a': 2}, function('len'), function('len', [1]), s:loop, s:dict,
      \ v:_null_list, v:_null_dict, v:_null_string, v:_null_blob]
let s:seed = 11
func s:Pick(from) abort
  let s:seed = (s:seed * 1103515245 + 12345) % 2147483648
  return a:from[(s:seed / 65536) % len(a:from)]
endfunc
func s:Row(name, items, how) abort
  messages clear
  let error = ''
  let list = copy(a:items)
  try
    let same = call(a:name, [list, a:how])
  catch
    let error = v:exception
  endtry
  let shown = ''
  silent! let shown = string(list)
  call add(g:out, a:name .. ' ' .. a:how .. ' ' .. shown .. ' ' .. error)
endfunc
func s:Shown(name, items) abort
  messages clear
  exe 'silent! call ' .. a:name .. "(copy(a:items), 'n')"
  let v:errmsg = ''
  redir => text
  exe 'silent call ' .. a:name .. "(copy(a:items), 'n')"
  redir END
  call add(g:out, 'shown ' .. a:name .. ' ' .. string(text) .. ' ' .. v:errmsg)
endfunc
for s:n in range(600)
  let s:from = s:n % 3 ? s:leaves : s:nodes
  let s:items = map(range(s:n % 41), 's:Pick(s:from)')
  for s:name in ['sort', 'uniq']
    for s:how in ['n', 'N', 'f', '']
      call s:Row(s:name, s:items, s:how)
    endfor
  endfor
endfor
for s:items in [[s:loop, 1], [1, s:loop, 2], [s:dict, s:loop, 1.5]]
  call s:Shown('sort', s:items)
  call s:Shown('uniq', s:items)
endfor
" The items move, not their values: a loop over the list goes on from the item it is at.
let s:list = [3.5, 1.5, 2.5]
for s:item in s:list
  call add(g:out, 'loop ' .. string(s:item))
  if s:item == 3.5
    call sort(s:list, 'n')
  endif
  if len(g:out) > 9000 | break | endif
endfor
call add(g:out, string([s:list, s:list[0], s:list[-1], index(s:list, 2.5)]))
call writefile(g:out, $PROBE_OUT)
qa!
"""


def rows(binary: Path, home: Path) -> list[str]:
    script = home / "probe.vim"
    script.write_text(PROBE, encoding="utf-8")
    out = home / f"{binary.name}-{abs(hash(binary))}.out"
    env = editor_env(binary, home, PROBE_OUT=str(out))
    subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env, timeout=120, check=False, capture_output=True)
    return out.read_text(encoding="utf-8", errors="surrogateescape").splitlines()


def work(binary: Path, home: Path, body: str) -> int:
    step = f"vim.api.nvim_exec2([==[{SETUP}\nfor n in range(3)\n{body}\nendfor]==], {{}}) return true"
    return min(_work_meter.lua_work(binary, editor_env(binary, home), "", step)[0] for _ in range(3))


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    failed = 0
    with tempfile.TemporaryDirectory(prefix="sort-numeric-") as directory:
        home = Path(directory)
        want, have = rows(Path(ORACLE), home), rows(binary, home)
        assert len(want) > 4800, f"the probe ended early: {len(want)} rows"
        failed += len(want) != len(have)
        for a, b in zip(want, have):
            if a != b:
                failed += 1
                if failed < 6:
                    print(f"nvim {a[:300]}\nrvim {b[:300]}")
        if _work_meter.available() and "debug" not in str(binary):
            for body, limit in COST:
                base, used = ((work(b, home, body) - work(b, home, "")) / COUNT / 3 for b in (Path(ORACLE), binary))
                over = used > limit * base
                failed += over
                print(f"{body}: {used:.0f} per item, nvim {base:.0f}, {used / base:.3f}x" + (f" (limit {limit}x)" if over else ""))
    print(f"FAIL ({failed})" if failed else f"PASS ({len(want)} rows)")
    return int(failed > 0)


if __name__ == "__main__":
    raise SystemExit(main())
