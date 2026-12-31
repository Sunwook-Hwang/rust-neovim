#!/usr/bin/env python3
"""Syntax sync settings, 'synmaxcol' and keyword/containedin lookups match nvim 0.12.6.

Covers the window SynBlock fields read while highlighting: `:syntax sync`
minlines/maxlines, linecont, ccomment, match/region sync patterns and
fromstart (synID() far down a long buffer forces a sync from far away, also
after edits), 'synmaxcol' cut-off (synID() at/after the limit), and keyword
lookups with and without containedin=, `:syntax case ignore`, plus `:syntax
sync` listing and invalid sync arguments (errors).

Usage: syntax_sync_block_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Names(tag, lines) abort
  for l in a:lines
    let names = []
    let prev = '-'
    for c in range(1, max([col([l, '$']) - 1, 1]))
      let n = synIDattr(synID(l, c, 1), 'name')
      if n !=# prev
        let names += [c .. ':' .. n]
        let prev = n
      endif
    endfor
    let g:out += [a:tag .. ' ' .. l .. ' ' .. join(names, ' ')]
  endfor
endfunc
func Try(cmd) abort
  try
    let g:out += [a:cmd .. ' => ' .. join(split(execute(a:cmd), "\n"), ' | ')]
  catch
    let g:out += [a:cmd .. ' !! ' .. v:exception]
  endtry
endfunc
func Body() abort
  let lines = []
  for i in range(1, 300)
    if i % 50 == 10
      let lines += ['/* comment opens ' .. i]
    elseif i % 50 == 40
      let lines += ['comment closes */ code' .. i]
    elseif i % 37 == 0
      let lines += ['"str starts \', 'cont \', 'ends" foo bar']
    else
      let lines += ['foo bar baz ' .. i .. ' "q" FOO Bar']
    endif
  endfor
  return lines
endfunc
func Setup(sync) abort
  syntax clear
  syntax region Cmt start=+/\*+ end=+\*/+ contains=Kw2
  syntax region Str start=+"+ skip=+\\$+ end=+"+
  syntax keyword Kw foo
  syntax keyword Kw2 bar containedin=Str contained
  syntax match Num +\<\d\+\>+
  call Try(a:sync)
endfunc
enew!
call setline(1, Body())
let probe = [1, 9, 12, 40, 41, 75, 112, 113, 114, 160, 205, 261, 290, line('$')]
for re in [1, 2]
  let &regexpengine = re
  for sync in ['syntax sync fromstart',
        \ 'syntax sync minlines=5',
        \ 'syntax sync minlines=3 maxlines=8',
        \ 'syntax sync ccomment Cmt minlines=2 maxlines=40',
        \ 'syntax sync ccomment Cmt',
        \ 'syntax sync linecont +\\$+ minlines=2',
        \ 'syntax sync match CSync grouphere Cmt +/\*+',
        \ 'syntax sync region RSync start=+/\*+ end=+\*/+',
        \ 'syntax sync linebreaks=2 minlines=1']
    call Setup(sync)
    " Ask far down first so highlighting has to sync, then walk back up.
    call Names('re' .. re .. ' [' .. sync .. ']', reverse(copy(probe)))
    call setline(40, 'no close here')
    call Names('re' .. re .. ' edit [' .. sync .. ']', [41, 60, 61, 112])
    call setline(40, 'comment closes */ code40')
  endfor
  call Try('syntax sync')
endfor
for smc in [0, 1, 5, 12, 3000]
  let &synmaxcol = smc
  call Setup('syntax sync fromstart')
  call Names('smc' .. smc, [1, 2, 113, 114])
endfor
set synmaxcol&
syntax case ignore
call Setup('syntax sync fromstart')
syntax keyword Kw foo
call Names('ic', [1, 2])
syntax case match
call Try('syntax sync minlines=x')
call Try('syntax sync linecont')
call Try('syntax sync linecont +a+ linecont +b+')
call Try('syntax sync ccomment Nope')
call Try('syntax sync bogus')
call Try('syntax sync clear')
call Try('syntax sync')
" Highlight a buffer, wipe it, and highlight a fresh one in the same window.
call Setup('syntax sync minlines=5')
call Names('pre-wipe', [113])
let old = bufnr()
enew!
execute 'bwipe! ' .. old
call setline(1, ['foo "a" 7', '/* x', 'bar */ foo'])
call Setup('syntax sync minlines=5')
call Names('post-wipe', [1, 2, 3])
call writefile(g:out, $PROBE_OUT)
qa!
"""


def run(binary: Path, runtime: Path | None) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        probe = tmp_path / "probe.vim"
        probe.write_text(PROBE, encoding="utf-8")
        out = tmp_path / "out"
        env = editor_env(binary, PROBE_OUT=str(out))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        proc = subprocess.run([str(binary), "--clean", "--headless", "-S", str(probe)],
                              env=env, capture_output=True, text=True, timeout=120)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("syntax_sync_block_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 370:
        print("syntax_sync_block_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("syntax_sync_block_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"syntax_sync_block_parity: FAIL ({len(want)} vs {len(got)} lines)\n"
              + "\n".join(diff[:10]))
        return 1
    print(f"syntax_sync_block_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
