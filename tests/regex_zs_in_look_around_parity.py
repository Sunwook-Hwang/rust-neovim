#!/usr/bin/env python3
r"""A `\zs` or `\ze` in a look-around moves the match as in nvim 0.12.6 (func-ledger #784).

What a look-around finds stays in the captures that the later starts of the match begin with. rvim
tried `\(\zs.*\)\@<=$` only at the end of the line, where nvim tries it from the first column on:
searchpos() gave the end of a line in place of its first column, and `:s` replaced other text.
Usage: regex_zs_in_look_around_parity.py [rvi-binary]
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

TEXT = ["one", "two three", "", "한글 a", "last"]
PATTERNS = [
    r"\(\zs.*\)\@<=$", r"\(\zs.*\)\@<=[at]", r"\(.*\zs\)\@<=$", r"\(\zs\_.*\)\@<=$", r"\(\zs.*\|x\)\@<=$",
    r"\(\ze.*\)\@<=$", r"\(\zs.*\ze\)\@<=$", r"\(\(\zs.*\)\@<=\)\@<=$", r"\(\zs.*\)\@<=\(e\|t\)$",
    r"\w\(\zs.*\)\@<=$", r"[et]\(\zs.*\)\@<=[ e]", r"\(\zs.*\)\@<!$", r"\(\(\zs.*\)\@<=e\)\@=", r"\(\zs.*\)\@>$",
    r"\zs\@<=$", r"\zs\@<=a", r"\(\zs\)\@<=$", r"\(e\n\zs\)\@<=t", r"\(\zse\n\)\@<=t", r"\zs\@=t",
    r"\(\n\zs\)\@<=.", r"\(\_.*\n\zs\)\@=t", r"\ze\@<=t", r"\(\zee\n\)\@<=\zst", r"\(o\zs\)\@<=n",
]  # fmt: skip

SCRIPT = r"""
let [text, patterns] = json_decode(readfile($CASES)[0])
let answers = []
func Ask(pattern)
  let all = []
  for [line, column] in [[1, 1], [1, 3], [2, 1], [2, 9], [3, 1], [5, 4]]
    for flags in ['', 'b', 'c', 'e', 'W', 'bc']
      call cursor(line, column)
      call add(all, searchpos(a:pattern, flags .. 'n'))
    endfor
  endfor
  call add(all, matchbufline('%', a:pattern, 1, '$'))
  for command in ['%s/%p/X/', '%s/%p/X/g', '2s/%p/<&>/', '3s/%p/X/', 'g/%p/s//Y/', '%s/%p//gn']
    silent %delete _
    call setline(1, g:text)
    let error = ''
    try
      let said = execute(substitute(command, '%p', escape(a:pattern, '\&'), ''))
    catch
      let said = v:exception
    endtry
    call add(all, [said, getline(1, '$')])
  endfor
  silent %delete _
  call setline(1, g:text)
  return all
endfunc
call setline(1, text)
for engine in [0, 1, 2]
  let &regexpengine = engine
  for pattern in patterns
    call add(answers, [engine .. ' ' .. pattern, Ask(pattern)])
  endfor
endfor
call writefile([json_encode(answers)], $ANSWERS)
qall!
"""


def ask(binary: Path) -> list:
    with tempfile.TemporaryDirectory(prefix="zs-look-around-") as tmp:
        home = Path(tmp)
        (home / "t.vim").write_text(SCRIPT)
        (home / "cases").write_text(json.dumps([TEXT, PATTERNS], ensure_ascii=False))
        env = editor_env(binary, home, CASES=str(home / "cases"), ANSWERS=str(home / "answers"))
        run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.vim")],
                             env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        if not (home / "answers").exists():
            raise SystemExit(f"FAIL: {binary} ended with {run.returncode}: {run.stderr[-300:]!r}")
        return json.loads((home / "answers").read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    want, got = ask(ORACLE), ask(binary)
    wrong = 0
    for (name, nvim), (_, rvim) in zip(want, got, strict=True):
        if nvim != rvim:
            wrong += 1
            pairs = [f"  nvim {a}\n  rvim {b}" for a, b in zip(nvim, rvim) if a != b]
            print(f"FAIL {name}\n" + "\n".join(pairs[:3]))
    print(f"regex_zs_in_look_around_parity: {len(want) - wrong}/{len(want)} pass")
    return int(wrong > 0)


if __name__ == "__main__":
    raise SystemExit(main())
