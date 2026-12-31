#!/usr/bin/env python3
"""The addresses of 'diffanchors' and of commands agree with nvim 0.12.6.

An address of 'diffanchors' belongs to no command: `.`, `$` and `+1` must not ask for one (rvim
crashed on `:set diffanchors=$`). The same addresses are tried in front of commands that count
lines, windows, arguments, buffers, tabs and quickfix entries.
Usage: diffanchors_address_parity.py [rvi-binary]
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
set nomore
let g:o = []
func Try(cmd)
  let v:errmsg = ''
  try
    exe a:cmd
  catch
    return substitute(v:exception, '^Vim[^:]*:', '', '')
  endtry
  return v:errmsg
endfunc
let g:addresses = ['.', '$', '1', '0', '9', '+', '-', '+1', '-1', '.+1', '$-1', '1+1', "'a", "'x", '/five/', '?two?', '/nosuch/', '/two/+1', '\\/', '%', '*', '$HOME/x', '$x', '.,$', '1,$', '1,.,$', '$,', ',', '']
call setline(1, ['one', 'two', 'three', 'four', 'five', 'six'])
new
call setline(1, ['zero', 'one', 'two', 'four', 'five', 'six', 'seven'])
windo call setpos("'a", [0, 3, 1, 0]) | 4
for g:on in [0, 1]
  if g:on
    windo diffthis
    set diffopt+=anchor
  endif
  for g:a in g:addresses
    for g:set in ['set', 'setlocal', 'setglobal']
      let g:r = Try(g:set . ' diffanchors=' . g:a)
      call add(g:o, join([g:on, g:set, g:a, g:r, string([&diffanchors, &g:diffanchors, &l:diffanchors])], ' '))
      call add(g:o, 'hl ' . string(map(range(1, 7), 'diff_hlID(v:val, 1) . "/" . diff_filler(v:val)')))
    endfor
  endfor
  set diffanchors=
endfor
windo diffoff
only
args a b c d
2argument
split | vsplit | tabnew | tabnew | tabprevious
call setqflist([], ' ', #{lines: ['a:1:x', 'text', 'b:2:y', 'c:3:z'], efm: '%f:%l:%m'})
command! -range -addr=lines L let g:r = [<line1>, <line2>, <range>]
command! -range -addr=arguments A let g:r = [<line1>, <line2>, <range>]
command! -range -addr=buffers B let g:r = [<line1>, <line2>, <range>]
command! -range -addr=loaded_buffers BL let g:r = [<line1>, <line2>, <range>]
command! -range -addr=windows W let g:r = [<line1>, <line2>, <range>]
command! -range -addr=tabs T let g:r = [<line1>, <line2>, <range>]
command! -range -addr=quickfix Q let g:r = [<line1>, <line2>, <range>]
command! -range -addr=other O let g:r = [<line1>, <line2>, <range>]
for g:q in range(1, 4)
  exe 'silent! cc ' . g:q
  for g:c in ['L', 'A', 'B', 'BL', 'W', 'T', 'Q', 'O']
    for g:a in g:addresses
      let g:r = []
      let g:e = Try(g:a . g:c)
      call add(g:o, join([g:q, g:a . g:c, g:e, string(g:r)], ' '))
    endfor
  endfor
endfor
for g:a in ['.', '$', '+', '$-1', '1,$', '9']
  for g:c in ['cdo', 'cfdo', 'cc', 'argdo', 'bufdo', 'tabdo', 'windo']
    let g:r = []
    let g:e = Try(g:a . g:c . (g:c == 'cc' ? '' : ' let g:r += [line(".")]'))
    call add(g:o, join([g:a . g:c, g:e, string(g:r)], ' '))
  endfor
endfor
call writefile(g:o, $OUT)
qall!
"""


def run(binary: str, scratch: Path) -> list[str]:
    scratch.mkdir()
    (scratch / "home").mkdir()
    (scratch / "s.vim").write_text(SCRIPT)
    env = editor_env(binary, scratch / "home", OUT=str(scratch / "out"))
    command = [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", "s.vim"]
    done = subprocess.run(command, env=env, cwd=scratch, capture_output=True, text=True, timeout=120)
    if not (scratch / "out").exists():
        raise SystemExit(f"{binary}: no result, exit {done.returncode}\n{done.stderr[-2000:]}")
    return (scratch / "out").read_text(errors="replace").replace(str(scratch.resolve()), "$DIR").split("\n")


def main() -> int:
    rvim = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim/bin/nvim")
    with tempfile.TemporaryDirectory() as directory:
        want = run(str(oracle_path()), Path(directory) / "nvim")
        got = run(str(Path(rvim).resolve()), Path(directory) / "rvim")
    different = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in different[:: max(1, len(different) // 12)]:
        at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        start = max(0, at - 30)
        print(f"{a[:60]} ..\n  nvim: {a[start : at + 60]}\n  rvim: {b[start : at + 60]}")
    if different or len(want) != len(got) or len(want) < 1100:
        print(f"FAIL: {len(different)} of {len(want)} differ ({len(got)} from rvim)")
        return 1
    print(f"PASS: {len(want)} addresses agree")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
