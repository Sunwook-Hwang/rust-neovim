#!/usr/bin/env python3
"""<Tab> between the tabs of an indent that wraps gives the text that nvim 0.12.6 gives (func-ledger #783).

With 'smarttab' the blanks before the cursor become tabs as far as they fit before the column of the
cursor. nvim measures these tabs one by one, each as a line of its own, so the indent that
'breakindent' repeats is that of a lone tab; rvim measured them in the line: 'tabstop' 5, 60 tabs, <Tab>
behind the 34th gave 92 tabs in place of 68. In a narrow window more tabs can fit than there are blanks
before the cursor: the editor ended there in the mode of `gR`. The same for `<` on a block: the text
behind the block was put in twice, with spaces before it, where nvim leaves the line as it is.
Usage: tab_in_wrapped_indent_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

SCRIPT = r"""
let answers = []
set noswapfile lines=16 cpoptions-=L
let settings = ['nobri', 'bri', 'bri briopt=min:0 sbr=>', 'bri briopt= sbr=', 'bri briopt=min:5,shift:3', 'bri briopt=sbr sbr=>', 'bri briopt= sbr=+++', 'lbr sbr=', 'nobri nolbr sbr=>\ ',
      \ 'bri lbr sbr=xxxxxxxx', 'bri sbr= sts=3', 'bri sts=0 vts=4,9,2', 'bri vts= sts=-1 sw=3', 'bri sts=0 sw=8 list', 'bri nolist et', 'bri noet cpo+=L list']
func Try(name, indent, keys)
  for column in [1, 5, 10, 20, 34, 35, 36, 50, 59]
    call setline(1, a:indent .. "x\ty")
    call cursor(1, column + 1)
    exe 'normal! ' .. a:keys .. "\<Esc>"
    call add(g:answers, [a:name .. ' ' .. a:keys .. ' ' .. column, getline(1), getpos('.'), getpos("'[")])
  endfor
endfunc
for width in [54, 20, 13]
  let &columns = width
  for ts in [2, 5, 8, 13]
    set sw=8 sts=0 vts= nolist noet cpo-=L sbr= briopt= nobri nolbr
    let &ts = ts
    for setting in settings
      exe 'set ' .. setting
      for keys in ["i\t", "i\t\t", "R\t", "gR\t"]
        call Try(width .. ' ts' .. ts .. ' ' .. setting, repeat("\t", 60), keys)
      endfor
      for keys in ["\<C-V><", "\<C-V>l3<", "\<C-V>l>"]
        call Try(width .. ' ts' .. ts .. ' ' .. setting, repeat("\t", 25), keys)
      endfor
      call Try(width .. ' ts' .. ts .. ' mixed ' .. setting, repeat("\t   ", 15), "i\t")
    endfor
  endfor
endfor
call writefile(map(answers, 'json_encode(v:val)'), $ANSWERS)
qall!
"""


def ask(binary: Path, tries: int = 1) -> list:
    with tempfile.TemporaryDirectory(prefix="tab-wrapped-") as tmp:
        home = Path(tmp)
        (home / "t.vim").write_text(SCRIPT)
        env = editor_env(binary, home, ANSWERS=str(home / "answers"))
        run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.vim")],
                             env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
        if run.returncode < 0 and tries > 1:
            return ask(binary, tries - 1)
        if run.stderr or not (home / "answers").exists():
            raise SystemExit(f"FAIL: {binary} ended with {run.returncode}: {run.stderr[-300:]!r}")
        return [json.loads(line) for line in (home / "answers").read_text().splitlines()]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    # nvim writes behind the text of a line in some of these rows, and now and then it ends by that.
    want, got = ask(ORACLE, tries=6), ask(binary)
    wrong = [pair for pair in zip(want, got, strict=True) if pair[0] != pair[1]]
    for nvim, rvim in wrong[:10]:
        print(f"FAIL {nvim[0]!r}\n  nvim {nvim[1:]}\n  rvim {rvim[1:]}")
    print(f"tab_in_wrapped_indent_parity: {len(want) - len(wrong)}/{len(want)} pass")
    return int(bool(wrong) or len(want) < 12000)


if __name__ == "__main__":
    raise SystemExit(main())
