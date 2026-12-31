#!/usr/bin/env python3
"""Syntax regions whose end refers to start `\\z(...\\)` groups match nvim 0.12.6.

Covers `\\z1`..`\\z2` in end= and skip= patterns on both regex engines
(regexpengine=1 backtracking, =2 NFA), `:syntax case ignore`, nested and
oneline regions, keepend, and re-highlighting after edits (saved syntax
states compared by their `\\z` groups), plus invalid `\\z` uses (errors).

Usage: syntax_zgroup_parity.py [rvi-binary]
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
func Names(tag) abort
  for l in range(1, line('$'))
    let names = []
    let prev = ''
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
    execute a:cmd
    let g:out += [a:cmd .. ' ok']
  catch
    let g:out += [a:cmd .. ' !! ' .. v:exception]
  endtry
endfunc
func Setup(ic) abort
  syntax clear
  execute 'syntax case ' .. (a:ic ? 'ignore' : 'match')
  syntax region Heredoc start=+<<\z(\w\+\)$+ end=+^\z1$+ contains=Inner
  syntax match Inner +\$\w\++ contained
  syntax region Pair start=+\[\z(=*\)\[+ end=+\]\z1\]+ skip=+\\\]\z1\]+
  syntax region Two start=+\z(\a\)\z(\d\)<+ end=+>\z2\z1+ oneline
  syntax region Outer start=+{\z(\a\+\)+ end=+\z1}+ keepend contains=Pair
endfunc
enew!
call setline(1, [
      \ 'cat <<EOF',
      \ 'body $var EOF',
      \ 'eof',
      \ 'EOF',
      \ 'after <<END',
      \ 'x',
      \ 'EOF',
      \ 'END',
      \ 'a [==[ in ]=] still \]==] ]==] out',
      \ 'b1< mid >1b >b1 tail',
      \ '{tag a [[ x tag} y ]] z',
      \ 'plain',
      \ ])
for re in [1, 2]
  let &regexpengine = re
  for ic in [0, 1]
    call Setup(ic)
    call Names('re' .. re .. ' ic' .. ic)
  endfor
  call Setup(0)
  call Names('re' .. re .. ' before-edit')
  call setline(4, 'EOFX')
  call Names('re' .. re .. ' edit-end')
  call setline(1, 'cat <<END')
  call Names('re' .. re .. ' edit-start')
  call setline(1, 'cat <<EOF')
  call setline(4, 'EOF')
  call Names('re' .. re .. ' restored')
endfor
call Try('syntax region Bad1 start=+a+ end=+\z(b\)+')
call Try('syntax match Bad2 +\z1+')
call Try('syntax region Bad3 start=+\z(+ end=+x+')
call Try('call matchadd("Search", "\\z(a\\)")')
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
                              env=env, capture_output=True, text=True, timeout=60)
        if not out.is_file():
            return [f"<exit {proc.returncode}> {proc.stderr[-300:]}"]
        return out.read_text(encoding="utf-8").splitlines()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("syntax_zgroup_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    if len(got) < 100:
        print("syntax_zgroup_parity: FAIL: probe did not finish\n  " + "\n  ".join(got))
        return 1
    if not ORACLE.is_file():
        print("syntax_zgroup_parity: ok (no v0.12.6 oracle; probe ran)")
        return 0
    want = run(ORACLE, None)
    if want != got:
        diff = [f"  nvim {w!r}\n  rvi  {g!r}" for w, g in zip(want, got) if w != g]
        print(f"syntax_zgroup_parity: FAIL ({len(want)} vs {len(got)} lines)\n" + "\n".join(diff[:10]))
        return 1
    print(f"syntax_zgroup_parity: ok ({len(got)} checks match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
