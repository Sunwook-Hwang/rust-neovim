#!/usr/bin/env python3
"""A back-reference inside of its own group finds nothing of an earlier string.

The end of a group that has just been opened is unknown. In a string the NFA engine took the end that an
earlier execution had left there, in another string: the editor ended with E41 when the two texts lay
2 GiB or more apart, and matchlist() ended it when the match ran past its text.
SURVIVE only has to come to its end: nvim reads memory without a value for some of these.
Usage: regex_open_group_backref_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import wrong_rows

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

STRINGS = ["AbC aab", "aaa bbb", "abcabc abab", "ab한글\t글c", "b", "aabbccaabbcc", "abab cc a", ""]

# nvim gives the same for these whatever its unused memory holds.
SAME = [
    r"a\+\(\1\)\@<=b\@=",
    r".\(\1\|\w\)[ab]\@<=",
    r"\(\1\+\1\)\+[ab]\@<=",
    r"\(\1\?\)\{-}[ab]\@<=",
    r"\(\1\+\|\1\)\{-}a\@<=",
    r"\(\1\@=\1\{-}\).\@<=\1",
    r"\(\1\@<=c\|\1\)\?\w\@<=",
    r"\1\+\(\1\{,3}\)\@<=\s\@=",
    r"[ab]\?\(\1\@<=\)\@<=\|\1",
    r"\(a*\1\{-}\|\s\)\{2}\s\@<=",
    r"\(\w\?\(\(\3\+\)\@<=\)\@=\)",
    r"\(\w\{2}\1\@<=\|\1\)\?\s\@<=",
    r"\(b*\(\2\@<=\)\@<=\2\@<=\)\?",
    r"\(\(\s*\1\1\@<=\)\@<=\)\+b\@=",
    r"\(\1\{,3}\1\)\{2}\(b\{2}\)\@<=",
    r"\1*\(\(\w[ab]\@<=\2\)*b\@<=a\)",
    r"\(c\?\1\{-}c*\)\{,3}b\@<=\1\{2}",
    r"\(\(\s*\2\)\{2}a\{-}\)\{2}.\@<=",
    r"\(\w*\(\2\{,3}a\@<!\)\@<=\)\|\2",
    r"\(\(\(\2\+\3\)\@<=\)\@<=a\+\)\@=",
    r"\(\(\2\)\2\@=b\@<=\)\@=.\1\+\|\s",
    r"\(\(\([ab]*\1\2\)\@=\)\@<=\)\@<!",
    r"b\{2}\(\(\2\2\@<=\)\+\)\@<=\2\@<=",
    r"\(\(\(\s\)\)\{-}\1\s\{-}\)*\s\@<=",
]

SURVIVE = [
    r"b\(c\{-}\(\2\)\{,3}@<=\)",
    r"\%#=2\(\s\+\|\t\(\2\?\%.l\e\{-,2}\)\{,3}\)[a-c]\%x61\%[abc]\?\|"
    r"\(\(\h\_s\h\{2}\)\u\|[^a]\{2,}\h\)\@<=[a-]e\S\&\_.~",
    r"\%#=2\(.\1\1\|\1\)\+\(\(\s\?\)\@=\(a\|[ab]\)\@<=\)a",
    r"\%#=2\(\([ab]\{-}[ab]\(\3\w\?\)\{-}\|\2\)\(a\{,3}[ab]\@=\)*\)\@<=a\@<!",
]

SCRIPT = """
let [same, survive, strings] = json_decode(readfile($CASES)[0])
func Ask(pattern, strings)
  let all = []
  for s in a:strings
    let one = 'error'
    silent! let one = [matchstrpos(s, a:pattern), matchlist(s, a:pattern)]
    call add(all, one)
  endfor
  return all
endfunc
let answers = []
for p in same
  call add(answers, Ask('\\%#=2' .. p, strings))
endfor
for round in range(20)
  for p in survive
    " One of them has a ~ without a substitution before it.
    silent! call matchstrpos(strings, p)
    silent! call substitute("b", p, 'x', 'g')
    " A new string each time: the text of the round before it is free memory.
    let longer = []
    for s in strings
      call add(longer, s .. repeat(' ', round * 97))
    endfor
    call Ask(p, longer)
  endfor
endfor
call writefile([json_encode(answers)], $ANSWERS)
qall!
"""


def ask(binary: Path) -> list | str:
    with tempfile.TemporaryDirectory(prefix="open-group-") as tmp:
        home = Path(tmp)
        (home / "t.vim").write_text(SCRIPT)
        (home / "cases").write_text(json.dumps([SAME, SURVIVE, STRINGS], ensure_ascii=False))
        env = editor_env(binary, home, CASES=str(home / "cases"), ANSWERS=str(home / "answers"))
        run = subprocess.run([str(binary), "--headless", "--clean", "-n", "-i", "NONE", "-S", str(home / "t.vim")],
                             env=env, cwd=home, capture_output=True, timeout=600)
        if run.stderr or not (home / "answers").exists():
            return f"ended with exit code {run.returncode}: {run.stderr[-300:].decode(errors='replace')}"
        return json.loads((home / "answers").read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    got = ask(binary)
    if isinstance(got, str):
        print(f"FAIL {binary} {got}")
        return 1
    want = ask(ORACLE)
    if isinstance(want, str):
        print(f"FAIL {ORACLE} {want}")
        return 1
    rows = [[json.dumps(answer) for answer in side[: len(SAME)]] for side in (want, got)]
    why = "nvim compares with a group that is still open, whose end is what was in the memory"
    wrong = wrong_rows("regex_open_group_backref_parity", *rows, why, None)
    for row in wrong:
        print(f"FAIL {SAME[row]}\n  nvim {want[row]}\n  rvim {got[row]}")
    print(f"regex_open_group_backref_parity: {len(SAME) - len(wrong)}/{len(SAME)} pass")
    return int(bool(wrong))


if __name__ == "__main__":
    raise SystemExit(main())
