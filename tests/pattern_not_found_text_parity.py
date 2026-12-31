#!/usr/bin/env python3
"""How messages show the pattern of a failed command, also in a right-to-left window (#273).

In a window with 'rightleft' and 'rightleftcmd' the pattern is shown from its end. Every command that
names its pattern must show it as Neovim 0.12.6 does, also when the pattern is a remembered one and
when 'rightleft' changed after it was typed.

    pattern_not_found_text_parity.py <editor binary>
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

PATTERNS = ["bar", "b\\+x", "héb", "a\\/b", "日本x", "e\u0301z", "x", ""]
COMMANDS = [
    "s/{}/y/", "%s/{}/y/g", "s/{}/y/n", "s/{}/y/e", "s?{}?y?", "&&", "&", "~", "s", "s//y/", "%s//y/", "s/{}/y/|&&",
    "g/{}/p", "v/a/p", "v/{}/p", "g//p", "/{}/", "?{}?", "/{}/;/zz/", "normal! /{}\r", "normal! ?{}\r", "normal! n",
    "normal! N", "normal! *", "call search('{}')", "call searchpair('{}', '', 'q', 'x')", "/{}/s/a/b/", "/{}", "\\/",
    "sort /{}/", "vimgrep /{}/ %", "lvimgrep /{}/ %", "ijump /{}/", "isearch /{}/", "ilist /{}/", "djump /{}/",
    "normal! gn", "silent! s/{}/y/|s//z/", "call matchadd('Error', '{}')|s//y/", "keeppatterns s/{}/y/",
]
SCRIPT = r"""
let g:results = []
for [before, after, pattern, command] in json_decode(readfile('cases.json')[0])
  enew!
  call setline(1, ['foo a', 'second a', 'third a'])
  let @/ = 'zz'
  execute 'set' before
  silent! substitute/old one/y/
  execute 'set' after
  let messages = []
  for wrapscan in [1, 0]
    let &wrapscan = wrapscan
    2
    try
      let shown = execute(command)
      call add(messages, ['shown', shown])
    catch
      call add(messages, ['error', v:exception])
    endtry
    call add(messages, [getcurpos()[1:2], getline(1, '$'), @/])
  endfor
  call add(g:results, messages)
endfor
call writefile([json_encode(g:results)], 'out.json')
qall!
"""
WINDOWS = ["norightleft", "rightleft rightleftcmd=search", "rightleft rightleftcmd="]


def cases():
    return [[before, after, pattern, command.replace("{}", pattern)]
            for before in WINDOWS for after in WINDOWS for command in COMMANDS
            for pattern in (PATTERNS if "{}" in command and before == after else PATTERNS[:1])]


def run(binary, root):
    root.mkdir()
    (root / "cases.json").write_text(json.dumps(cases()))
    (root / "case.vim").write_text(SCRIPT)
    subprocess.run([binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "case.vim"], cwd=root,
                   env=editor_env(root, Path(binary)), stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
    return json.loads((root / "out.json").read_text())


def main():
    with TemporaryDirectory() as directory:
        expected = run(oracle_path(), Path(directory) / "nvim")
        actual = run(str(Path(sys.argv[1]).resolve()), Path(directory) / "rvim")
    wrong = [(case, want, got) for case, want, got in zip(cases(), expected, actual, strict=True) if want != got]
    for case, want, got in wrong[:10]:
        print(case, "\nnvim:", json.dumps(want), "\nrvim:", json.dumps(got))
    print(f"pattern_not_found_text_parity: {len(expected) - len(wrong)} of {len(expected)} cases equal")
    return bool(wrong) or not expected


if __name__ == "__main__":
    sys.exit(main())
