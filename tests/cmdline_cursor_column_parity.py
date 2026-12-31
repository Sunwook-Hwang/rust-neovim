#!/usr/bin/env python3
"""The screen column of the cursor in the command line is that of nvim after each key.

Texts with control, wide, composing, emoji and invalid characters are typed, moved over and changed in
the middle, in screens so narrow that they wrap, also for a secret text and with 'arabicshape'.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
let g:out = []
func Note()
  call add(g:row, [getcmdpos(), getcmdscreenpos()])
  return ''
endfunc
cnoremap <expr> <F2> Note()
cnoremap <F3> <Cmd>call setcmdpos(7)<CR>
let s:texts = ['the quick brown fox jumps over the lazy dog', repeat('x', 130), repeat('가', 40), 'a' .. repeat('나다', 30),
      \ "\x01b\x7fc \x02", 'é ñ á', "e\u0301a\u0308\u0323o", '👨👩👧 ☺️ ❤ 👍🏽 ±', repeat('👍', 25), "ab\xffc\x80 \xe4\xbd",
      \ 'سلام لا', "\u200bz\u00adw", 'a b가 c나다 d', "\t \t", '']
let s:keys = ["\<Left>\<F2>\<Left>\<F2>\<Right>\<F2>", "\<C-Left>\<F2>\<C-Left>\<F2>X\<F2>\<C-Right>\<F2>",
      \ "\<Home>\<F2>\<Right>\<F2>\<Right>\<F2>가\<F2>\<Del>\<F2>", "\<F3>\<F2>\<C-v>\x01\<F2>y\<F2>\<BS>\<F2>\<C-w>\<F2>",
      \ "\<Home>\<Insert>한\<F2>Z\<F2>\<End>\<F2>", "\<F3>\<C-r>\<C-r>a\<F2>\<C-u>\<F2>", "\<Home>\<C-Right>\<F2>\<C-End>\<F2>\<S-Left>\<F2>"]
let s:starts = {'command': ':', 'search': '/', 'input': "\<Cmd>call input('질문: ')\<CR>",
      \ 'secret': "\<Cmd>call inputsecret('p: ')\<CR>"}
call setreg('a', '나b')
for g:columns in [12, 13, 40, 80]
  let &columns = g:columns
  for s:options in ['', 'ambiwidth=double', 'isprint=@', 'display=uhex', 'noemoji', 'noarabicshape']
    if s:options != '' && g:columns != 13 | continue | endif
    if s:options != '' | exe 'set' s:options | endif
    for s:text in s:texts
      for s:key in s:keys
        for [s:kind, s:start] in items(s:starts)
          let g:row = []
          let s:typed = substitute(s:text, '[[:cntrl:]]', "\<C-v>&", 'g')
          call feedkeys(s:start .. s:typed .. "\<F2>" .. s:key .. "\<Esc>", 'xt')
          call add(g:out, [g:columns, s:options, s:kind, index(s:texts, s:text), index(s:keys, s:key), g:row])
        endfor
      endfor
    endfor
    set ambiwidth& isprint& display& emoji& arabicshape&
  endfor
endfor
call writefile([json_encode(g:out)], 'out')
qa!
"""


def run(binary: str) -> list:
    with tempfile.TemporaryDirectory(prefix="cmdline-column-") as tmp:
        home = Path(tmp).resolve()
        (home / "s.vim").write_bytes(b"scriptencoding utf-8\n" + SCRIPT.encode())
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120, check=False,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return json.loads(out.read_bytes().decode("utf-8", "replace"))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want), f"{len(got)} rows, nvim has {len(want)}"
    assert sum(len(row[-1]) for row in want) > 3 * len(want), "the keys did not run"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:10]:
        print(f"FAIL {theirs[:-1]}\n  rvim {ours[-1]}\n  nvim {theirs[-1]}")
    print(f"cursor in the command line: {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
