#!/usr/bin/env python3
"""Folds after a diff buffer went away while nothing can be drawn are the ones of nvim (#245).

Wiping a buffer of a diff postpones the diff update to the next screen update, and every fold update
waits for that. nvim does the postponed update also when the screen cannot be drawn (a script, a
headless editor, 'lazyredraw'); rvim left the screen update before it, so all later folds stayed
missing. Each case ends a diff in one way, asks for a screen update in one way, then folds.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

START = {
    "one": ["edit! b.txt", "diffthis"],
    "two": ["edit! a.txt", "diffthis", "vnew", "edit! b.txt", "diffthis"],
    "other window": ["edit! a.txt", "diffthis", "vnew", "edit! b.txt", "diffthis", "wincmd p"],
    "tab": ["edit! a.txt", "diffthis", "tabnew", "edit! b.txt", "diffthis"],
}
END = ["bw!", "bd!", "bun!", "enew!|bw! b.txt", "diffoff", "diffoff!", "bw! a.txt", "close!", "hide enew", "setl nodiff"]
UPDATE = ["", "set lines=30", "set columns=90", "redraw", "redraw!", "set lazyredraw|redraw", "mode", "redrawstatus!",
          "set cmdheight=2", "diffupdate", "vsplit"]  # fmt: skip
FOLD = ["setl foldmethod=indent sw=2", "setl foldmethod=marker", "setl foldmethod=expr foldexpr=getline(v:lnum)=~'^\\\\s'",
        "setl foldmethod=manual|2,3fold", "diffthis"]  # fmt: skip

SCRIPT = r"""
set nomore noswapfile hidden nofsync
let s:out = []
let s:case = json_decode(readfile('cases.json')[0])
func s:Try(cmd)
  try
    return execute(a:cmd)
  catch
    return v:exception
  endtry
endfunc
func s:State()
  let l:all = []
  for l:w in range(1, winnr('$'))
    let l:id = win_getid(l:w)
    call add(l:all, [bufname(winbufnr(l:w)), getwinvar(l:w, '&foldmethod'), getwinvar(l:w, '&diff'),
          \ map(range(1, 6), {_, n -> win_execute(l:id, 'echon foldlevel(' .. n .. ') foldclosed(' .. n .. ') diff_filler(' .. n .. ') diff_hlID(' .. n .. ', 1)')}),
          \ getwininfo(l:id)[0].topline])
  endfor
  return l:all
endfunc
for s:name in keys(s:case.start)
  for s:end in s:case.end
    for s:update in s:case.update
      for s:fold in s:case.fold
        silent! tabonly!
        silent! only!
        set lines=24 columns=80 cmdheight=1 nolazyredraw
        silent %bw!
        setl nodiff foldmethod=manual
        let s:row = [s:name, s:end, s:update, s:fold]
        for s:cmd in s:case.start[s:name]
          silent exe s:cmd
        endfor
        call add(s:row, [s:Try(s:end), s:Try(s:update)])
        call add(s:row, s:State())
        silent edit! b.txt
        call add(s:row, s:Try(s:fold))
        call add(s:row, s:State())
        silent 3s/c/c\rnew/e
        call add(s:row, s:State())
        silent! undo
        call add(s:out, json_encode(s:row))
      endfor
    endfor
  endfor
endfor
call writefile(s:out, 'out')
qa!
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "a.txt").write_text("a\n  b\nd\ne\n")
        (home / "b.txt").write_text("a\n  b\n  c\nd {{{\ne }}}\nf\n")
        cases = {"start": START, "end": END, "update": UPDATE, "fold": FOLD}
        (home / "cases.json").write_text(json.dumps(cases))
        (home / "s.vim").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want), f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:10]:
        print(f"FAIL\n  rvim {ours}\n  nvim {theirs}")
    print(f"folds after an undrawn diff update: {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
