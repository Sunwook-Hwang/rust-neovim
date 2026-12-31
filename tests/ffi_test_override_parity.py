#!/usr/bin/env python3
"""The old tests' `Ntest_override()` (test/old/testdir/runtest.vim) works as in nvim 0.12.6 (#242).

It sets two C variables through LuaJIT's FFI: `starting` (the startup phase) and
`test_disable_char_avail` (typed-ahead input counts as absent). Both must exist in the editor and
act: 'incsearch', TextChangedI, insert-mode completion and the insertion of a run of typed
characters look at them. usage: ffi_test_override_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
let s:out = []
func Put(name, value)
  call add(s:out, a:name .. ': ' .. string(a:value))
endfunc
lua << EOF
  local ffi = require('ffi')
  ffi.cdef[[ int starting; bool test_disable_char_avail; ]]
EOF
func Override(name, val)
  if a:name ==# 'starting' || a:name ==# 'ALL'
    if a:val
      if !exists('s:save_starting')
        let s:save_starting = luaeval('require("ffi").C.starting')
      endif
      lua require("ffi").C.starting = 0
    elseif exists('s:save_starting')
      exe 'lua require("ffi").C.starting =' s:save_starting
      unlet s:save_starting
    endif
  endif
  if a:name ==# 'char_avail' || a:name ==# 'ALL'
    exe 'lua require("ffi").C.test_disable_char_avail =' a:val
  endif
endfunc
func State()
  return [luaeval('require("ffi").C.starting'), luaeval('require("ffi").C.test_disable_char_avail'), has('vim_starting')]
endfunc

func Typed(tag)
  %bwipe!
  set incsearch noautoindent textwidth=0
  call setline(1, ['foo', 'x foo1', 'y foo2', 'z foo3'])
  call cursor(1, 1)
  call feedkeys("/foo\<C-G>\<C-G>\<CR>", 'tx')
  call Put(a:tag .. ' incsearch CTRL-G', getcurpos()[1:2])
  call cursor(4, 1)
  call feedkeys("?foo\<C-T>\<CR>", 'tx')
  call Put(a:tag .. ' incsearch CTRL-T', getcurpos()[1:2])

  let g:changed = []
  augroup Typed
    au!
    au TextChangedI * call add(g:changed, getline('.'))
    au TextChangedP * call add(g:changed, 'P' .. getline('.'))
    au CursorMovedI * call add(g:changed, 'M' .. col('.'))
  augroup END
  call feedkeys("Goabc def\<Esc>", 'tx')
  call Put(a:tag .. ' TextChangedI', g:changed)
  let g:changed = []
  call feedkeys("ofo\<C-N>\<C-N>\<C-P>\<C-Y>\<Esc>", 'tx')
  call Put(a:tag .. ' completion events', g:changed)
  call Put(a:tag .. ' completion', getline(1, '$'))
  au! Typed
  set completeopt=menuone,noinsert
  call feedkeys("of\<C-N>\<C-N>\<CR>\<Esc>", 'tx')
  call Put(a:tag .. ' noinsert', getline(1, '$'))
  set completeopt&
  set textwidth=10
  call feedkeys("oaa bb cc dd ee ff gg hh\<Esc>", 'tx')
  call Put(a:tag .. ' textwidth', getline(5, '$'))
  set textwidth=0
endfunc

func Main()
  call Put('at start', State())
  call Typed('plain')
  call Override('starting', 1)
  call Put('starting', State())
  call Typed('starting')
  call Override('starting', 0)
  call Put('starting off', State())
  call Override('char_avail', 1)
  call Put('char_avail', State())
  call Typed('char_avail')
  call Override('char_avail', 0)
  call Override('ALL', 1)
  call Put('ALL', State())
  call Typed('ALL')
  call Override('ALL', 0)
  call Put('ALL off', State())
  call Typed('off')
endfunc
try
  call Main()
catch
  call Put('error', v:exception)
endtry
call writefile(s:out, $OUT)
qa!
"""


def answers(binary: Path, work: Path, name: str) -> list[str]:
    home = work / name
    home.mkdir()
    script, out = home / "t.vim", home / "out"
    script.write_text(SCRIPT, encoding="utf-8")
    subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", str(script)],
        env=editor_env(binary, home, OUT=str(out)),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=120,
        check=False,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["no answer"]


def main() -> int:
    default = ROOT / "build/reovim/bin/nvim"
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else default).resolve()
    with tempfile.TemporaryDirectory(prefix="ffi-test-override-") as temporary:
        work = Path(temporary).resolve()
        expected, actual = answers(ORACLE, work, "oracle"), answers(binary, work, "rvim")
    wrong = [pair for pair in zip(expected, actual) if pair[0] != pair[1]]
    for want, got in wrong:
        print(f"nvim: {want}\nrvim: {got}")
    if wrong or len(expected) != len(actual) or any(line.startswith(("error", "no answer")) for line in expected):
        print(f"FAIL: {len(wrong)} of {len(expected)} answers differ")
        return 1
    print(f"ok: {len(expected)} answers equal nvim's")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
