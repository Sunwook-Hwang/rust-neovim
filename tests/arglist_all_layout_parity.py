#!/usr/bin/env python3
"""`:all` with files that already have a window gives the windows and the errors of nvim (#669).

A file that is twice in the argument list can have its window in another row or column than the current
window. It cannot be moved after that one then: "E249: Window layout changed unexpectedly". rvim gave
the text of E1159 there.
"""

import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

from _editor_env import editor_env, oracle_path

ARGUMENTS = ["x1 x2 x3 x1", "x1 x2 x3", "x1 x1", "x1 x2 x1 x2 x3", "x1 x2 x3 x3"]
BEFORE = ["", "all", "vert all", "tab all", "all | tab all", "vert all | all", "split | vsplit", "vsplit | split x2 | wincmd w | vsplit x3"]
COMMANDS = ["all", "vert all", "tab all", "sall", "vert sall", "all 2", "vert ball"]
SCRIPT = r"""
let g:out = []
for s:case in readfile('cases')
  let [s:arguments, s:before, s:command] = split(s:case, "\t", 1)
  silent! tabonly! | silent! only! | silent! %bwipe!
  exe 'args' s:arguments
  silent! exe s:before
  let s:error = ''
  try | exe s:command | catch | let s:error = v:exception | endtry
  let s:tabs = map(range(1, tabpagenr('$')), {_, t -> map(range(1, tabpagewinnr(t, '$')), {_, w -> [bufname(tabpagebuflist(t)[w - 1]), argidx(), win_screenpos(win_getid(w, t))]})})
  call add(g:out, string([s:error, tabpagenr(), winnr(), s:tabs]))
endfor
call writefile(g:out, 'out')
qa!
"""


def run(binary: str, cases: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.vim").write_text(SCRIPT)
        (home / "cases").write_text("\n".join(cases) + "\n")
        subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "--headless", "-S", "t.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
        )  # fmt: skip
        return (home / "out").read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    cases = ["\t".join(case) for case in product(ARGUMENTS, BEFORE, COMMANDS)]
    ours, theirs = run(rvim, cases), run(str(oracle_path()), cases)
    assert len(ours) == len(theirs) == len(cases), (len(ours), len(theirs), len(cases))
    assert sum("E249" in line for line in theirs) > 5
    failures = [(c, o, t) for c, o, t in zip(cases, ours, theirs) if o != t]
    for case, got, want in failures[:20]:
        print(f"FAIL {case!r}\n  rvim {got}\n  nvim {want}")
    print(f":all with windows that are there: {len(cases)} cases, {len(failures)} differ")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
