#!/usr/bin/env python3
"""`:syntax list` shows the same lines as Neovim 0.12.6 (#272).

Keywords share a line only while their options are the same, and one with "nextgroup" or
"containedin" always has a line of its own. Compared are pairs of keyword commands with every set of
options, at three widths of the screen, and the whole list of some syntax files.

    syntax_list_keywords_parity.py <editor binary>
"""
import itertools
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

OPTIONS = ["contained", "nextgroup=Two", "containedin=Two", "skipnl", "skipwhite", "skipempty", "conceal cchar=x", "transparent"]
FILETYPES = ["vim", "c", "python", "sh", "html", "tex"]
SCRIPT = r"""
let g:results = {}
syntax on
highlight link One Comment
for [first, second] in json_decode(readfile('cases.json')[0])
  let key = first .. '|' .. second
  for width in [40, 80, 200]
    let &columns = width
    syntax clear
    execute 'syntax keyword One' first 'alpha beta gam[ma]'
    execute 'syntax keyword One' second 'delta alpha'
    syntax match Two /two/
    let g:results[key .. width] = [execute('syntax list One'), execute('syntax list')]
  endfor
endfor
set columns=80
for name in json_decode(readfile('cases.json')[1])
  enew!
  let &filetype = name
  let g:results[name] = split(execute('syntax list'), "\n")
endfor
call writefile([json_encode(g:results)], 'out.json')
qall!
"""


def option_sets():
    alone = [" ".join(chosen) for count in range(3) for chosen in itertools.combinations(OPTIONS, count)]
    return alone + ["nextgroup=Two skipnl skipwhite skipempty", "contained nextgroup=Two containedin=Two skipwhite"]


def run(binary, root):
    root.mkdir()
    sets = option_sets()
    pairs = [[first, second] for first in sets for second in sets]
    (root / "cases.json").write_text(json.dumps(pairs) + "\n" + json.dumps(FILETYPES) + "\n")
    (root / "case.vim").write_text(SCRIPT)
    subprocess.run([binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "case.vim"], cwd=root,
                   env=editor_env(root, Path(binary)), stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
    return json.loads((root / "out.json").read_text())


def main():
    with TemporaryDirectory() as directory:
        expected = run(oracle_path(), Path(directory) / "nvim")
        actual = run(str(Path(sys.argv[1]).resolve()), Path(directory) / "rvim")
    wrong = [key for key in expected if expected[key] != actual.get(key)]
    for key in wrong[:6]:
        want, got = expected[key], actual.get(key)
        if key in FILETYPES:
            print(key, len(want), "lines, rvim", len(got),
                  next(((a, b) for a, b in zip(want, got) if a != b), "one list is the start of the other"))
        else:
            print(repr(key), "\nnvim:", want[0], "\nrvim:", got and got[0])
    print(f"syntax_list_keywords_parity: {len(expected) - len(wrong)} of {len(expected)} lists equal")
    return bool(wrong) or not expected


if __name__ == "__main__":
    sys.exit(main())
