#!/usr/bin/env python3
"""The attributes of a closed fold in windows with matches (#274).

The text of a closed fold is not searched for matches, but the end of its line asks where the match
was in the line drawn before. Every cell must have the attributes Neovim 0.12.6 gives it: with
'cursorline', 'cursorcolumn', 'colorcolumn' and 'list', at both 'wrap' settings, for matches of
patterns and positions, also a match added just before the redraw and one of an earlier redraw.

    fold_line_match_attributes_parity.py <editor binary>
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

MATCHES = [
    "", "call matchadd('Error', 'q')", "call matchadd('Error', 'aaa')", "call matchadd('Error', '^')",
    "call matchadd('Error', 'c$')", "call matchadd('Error', 'c\\n')", "call matchadd('Error', '\\n')",
    "call matchadd('Error', 'b\\nc')", "call matchaddpos('Error', [1])", "call matchaddpos('Error', [[3, 1, 3]])",
    "call matchaddpos('Error', [2, 3])", "match Error /ccc/", "call matchadd('Error', 'q') | 2match Todo /^c/",
    "let @/ = 'a' | set hlsearch", "let @/ = 'q' | set hlsearch | match Error /$/", "call matchadd('Conceal', 'a', 10, -1, {'conceal': 'x'})",
]
OPTIONS = [
    "cursorline", "cursorline cursorlineopt=screenline", "nocursorline", "cursorline cursorcolumn", "nocursorline cursorcolumn",
    "cursorline colorcolumn=3,16", "cursorline list listchars=eol:$", "cursorline nowrap", "cursorline nowrap foldtext=",
    "cursorline foldtext=", "cursorline foldtext= list", "cursorline rightleft", "cursorline number signcolumn=yes", "cursorline conceallevel=2",
]
FOLDS = [[1, 2], [2, 4]]
SCRIPT = r"""
let g:results = []
highlight CursorLine guibg=#111111 ctermbg=1
highlight Folded guifg=#222222 ctermfg=2
function Attributes()
  redraw!
  return map(range(1, 6), {_, row -> map(range(1, &columns), {_, column -> screenattr(row, column)})})
endfunction
function Shape(rows)
  " Attribute numbers differ between editors: name them in the order they are seen.
  let seen = {}
  let shape = []
  for row in a:rows
    let line = ''
    for cell in row
      if !has_key(seen, cell)
        let seen[cell] = nr2char(97 + len(seen))
      endif
      let line .= seen[cell]
    endfor
    call add(shape, line)
  endfor
  return shape
endfunction
set columns=20 lines=12
for [matches, options, fold, early] in json_decode(readfile('cases.json')[0])
  silent only!
  enew!
  call setline(1, ['aaa', 'bbb', 'ccc', 'ddd', 'eee'])
  set hlsearch&
  let @/ = 'zz'
  setlocal foldmethod=manual foldtext& wrap& nolist nocursorline nocursorcolumn cursorlineopt& colorcolumn=
  setlocal norightleft nonumber signcolumn& conceallevel=0 listchars&
  execute 'setlocal' options
  let shapes = []
  if early
    redraw!
    execute matches
    call add(shapes, Shape(Attributes()))
  endif
  execute fold[0] .. ',' .. fold[1] .. 'fold'
  call cursor(fold[0], 1)
  if !early
    execute matches
  endif
  call add(shapes, Shape(Attributes()))
  call add(shapes, Shape(Attributes()))
  normal! G
  call add(shapes, Shape(Attributes()))
  call cursor(fold[0], 1)
  redraw
  call add(shapes, Shape(map(range(1, 6), {_, row -> map(range(1, &columns), {_, column -> screenattr(row, column)})})))
  call clearmatches()
  match none
  2match none
  call add(g:results, shapes)
endfor
call writefile([json_encode(g:results)], 'out.json')
qall!
"""


def cases():
    return [[matches, options, fold, early] for matches in MATCHES for options in OPTIONS for fold in FOLDS for early in (0, 1)]


def run(binary, root):
    root.mkdir()
    (root / "cases.json").write_text(json.dumps(cases()))
    (root / "case.vim").write_text(SCRIPT)
    subprocess.run([binary, "--clean", "-n", "-i", "NONE", "--headless", "--cmd", "autocmd VimEnter * source case.vim"], cwd=root,
                   env=editor_env(root, Path(binary)), stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
    return json.loads((root / "out.json").read_text())


def main():
    with TemporaryDirectory() as directory:
        expected = run(oracle_path(), Path(directory) / "nvim")
        actual = run(str(Path(sys.argv[1]).resolve()), Path(directory) / "rvim")
    wrong = [(case, want, got) for case, want, got in zip(cases(), expected, actual, strict=True) if want != got]
    for case, want, got in wrong[:6]:
        at = next(at for at, (a, b) in enumerate(zip(want, got)) if a != b)
        print(case, "draw", at, "\nnvim:", *want[at], "\nrvim:", *got[at], sep="\n  ")
    print(f"fold_line_match_attributes_parity: {len(expected) - len(wrong)} of {len(expected)} cases equal")
    return bool(wrong) or not expected


if __name__ == "__main__":
    sys.exit(main())
