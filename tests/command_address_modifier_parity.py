#!/usr/bin/env python3
"""The addresses and the modifiers in front of a command as in nvim.

Every address form in every address domain, right and wrong, the modifiers with their abbreviations,
`:filter` and `:tab`, the range that moves behind the modifiers, 'diffanchors', the target of :copy and
:move, nvim_parse_cmd(), Ex mode and the pattern range of 'incsearch'. Each probe runs in both editors
from the same buffer; messages, errors, text, cursor, windows and tab pages must be equal.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ADDRESSES = [
    "", ".", "$", "%", "*", "1", "0", "7", "99", "2147483647", "99999999999", "99999999999999999999",
    "'a", "'b", "'x", "'", "'<", "'>", "'A", "'<,'>", "'a,'b", "'b,'a", "'x,$", "2,", ",3", "3;+2", "0;+1",
    "2;/foo/", "/foo/", "/foo/;/foo/", "/foo/+1", "/foo", "?foo?", "?foo?-1", "/none/", "?none?", "/foo/e", "\\/",
    "\\?", "\\&", "\\x", "\\", "/foo//bar/", "/fo[/", "+", "-", "+2", "-2", "++", "+-+", "3 4", "3+4-2", ".+3", "$-2",
    "+2147483647", "5+2147483646", "+99999999999", "1,2,3", "1,2,3,4", " 2 , 4 ", ":::3", "%,3", "*,3", "1,%", "14", "14+1",
    "14,15+1", "15-1", "/a\\/b/", "'a/foo/", "'a+1", ";", ",", ";;", "3;", "é", "2é", "<", "'é",
]  # fmt: skip
DOMAINS = ["echo 'x'|d", "d", "bdelete", "bwipe", "buffer", "ls", "close", "wincmd w", "tabnext", "tabclose", "argdelete",
           "argument", "cc", "cdo ec 1", "cfdo ec 1", "Range", "Count", "Buf", "Load", "Win", "Tab", "Arg", "Qf", "Other",
           "resize", "undo", "sleep 0", "", "|p", '"x', "Nosuch", "nosuch", "!!", "k z", "normal! x", "s/foo/X/"]  # fmt: skip
SOME = ["", ".", "$", "%", "*", "1", "0", "2", "9", "$-1", ".+1", ".-1", "+", "-", "1,$", "1,2", "'a", "/foo/", "\\/", "2147483647", "+2147483647", "1,.", "99"]  # fmt: skip
MODIFIERS = [
    "silent", "sil", "si", "silent!", "silent !", "sil!", "unsilent", "uns", "un", "verbose", "verb", "ver", "3verbose", "0verbose",
    "99999999999verbose", "tab", "ta", "0tab", "$tab", ".tab", "+tab", "-tab", "9tab", "%tab", "'atab", "/foo/tab", "1,2tab", "+9tab",
    "keepalt", "keepa", "keep", "keepmarks", "kee", "ke", "keepjumps", "keepj", "keeppatterns", "keepp", "lockmarks", "loc",
    "lo", "noautocmd", "noa", "no", "noswapfile", "nos", "sandbox", "san", "sa", "vertical", "vert", "ver", "horizontal", "hor", "ho",
    "topleft", "to", "botright", "bo", "aboveleft", "abo", "leftabove", "lefta", "left", "rightbelow", "rightb", "belowright", "bel",
    "browse", "bro", "confirm", "conf", "hide", "hid", "hi", "2hide", "filter", "filter /foo/", "filter! /foo/", "filter !/foo/",
    "filter foo", "filt foo", "filter /foo", "filter /fo[/", "filter /foo/g", "filter #a#", "filter /a/ filter /b/",
    "silent keepalt", "silent! 2verbose tab", "vertical topleft", ":silent:", " silent ", "silent|", "silent\"", "3silent",
    "'<,'>silent", "'<,'>keepj sil", "'<,'> ", "'<,'>filter /foo/", "'<,'>", "'<,'>9tab", "'<,'>|", "2,3silent",
]  # fmt: skip
UNDER = ["ec 'x'", "new", "2d", "ls", "p", "", "|p", "Range", "nosuch", '"c', "s/foo/X/", "hide", "split|new"]
SETUP_LINES = ["foo one", "bar", "a/b", "foo two", "five", "six", "foo three", "eight", "nine", "ten", "f1", "f2", "f3", "fourteen", "last"]
COMPOSED = ["e\u0301\u0302", "\u1100\u1161\u11a8", "\U0001f468\u200d\U0001f469", "\u00a0", "ab", "\u0301"]
PROBES = [
    # A last :filter without a command stays where it is when the range moves (#704).
    *([f"'<,'>{m}{f}"] for m in ("silent ", "silent keepalt ", "filter /a/ ", "") for f in ("filter /xyzabc/", "filter //", "filt//", "filter! /a/", "filter abcdefgh", "filter /a/|p")),
    # A long command is cut between characters with their composing ones (#705).
    *([f"Nope {'x' * pad}{text * (1100 // len(text.encode()))}"] for text in COMPOSED for pad in range(7)),
    *([f"{a}{c}"] for a in ADDRESSES for c in ("d", "Range", "", "s/o/0/")),
    *([f"{a}{c}"] for c in DOMAINS for a in SOME),
    *([f"{m} {c}"] for m in MODIFIERS for c in UNDER),
    *([f"{m}{c}"] for m in ("silent!", "tab", "'<,'>silent", "filter/foo/", "filter!/foo/") for c in ("new", "2d", "!x", "|p")),
    *([f"2{c} {a}"] for c in ("copy", "move", "t") for a in [*ADDRESSES, "3|p", "3 p", "3 x"]),
    *([f"set diffanchors={a}", "diffthis", "new", "diffthis", "diffupdate"] for a in
      ("1", "1,2", "'a", "/foo/", "/none/", "$", "$+1", "$+2", "99", ",", "1,,2", "1,", "x", "0", "'", "\\x", "'x", "2x", "%", ".+1,3")),
    *(["set verbose=1", f"{m} nosuch"] for m in ("filter /foo/", "'<,'>filter /foo/", "'<,'>silent", "silent", "'<,'>keepj filter foo", "filter /a/ filter /b/", "'<,'>filter /a/ filter b", "filter /a/ filter /b/ filter /c/", "filter /a/ filter /[/")),
    *([f"call Parse({json.dumps(a + b)})"] for a in ("", "2,3", "%", "'<,'>silent ", "9tab ", "+tab ", "filter /a/ ", "silent! ", "/foo/", "/none/", "'x", "\\x", "3verbose ", "1,2,3")
      for b in ("d", "Range x", "", "nosuch", "split a", "|p")),
    *([f'call Exmode("{a}")'] for a in ("", "silent", "'<,'>", "'<,'>silent", "'<,'>filter /foo/", "'<,'>keepj sil", "3", "tab", "+", "|", "3|", ":", "silent|")),
    *([f'call Typed("{a}")'] for a in (
        "s/foo", "%s/foo", "2,4s/foo", "'<,'>s/foo", "'<,'>silent s/foo", "'<,'>keepj silent! s/foo", "silent '<,'>s/foo", "3;+2s/foo", "9,2s/foo",
        "g/foo", "filter /x/ s/foo", "'<,'>filter /x/ g/foo", "'xs/foo", "2tab s/foo", "/none/s/foo", "vimgrep /foo", "sort /foo", "'<,'>|s/foo", "1,99s/foo",
        "silent! %s/foo", "vert sil g/foo", "5verbose s/foo", "silent", "'<,'>silent", "'<,'>silent ", " :sil :2,4s/foo", "'<,'>vert sil! g!/foo", "/foo/,$s/foo")),
]  # fmt: skip

DRIVER = r"""
set nomore hidden nofixeol shortmess+=I noswapfile incsearch
let s:probes = json_decode(join(readfile('probes.json'), "\n"))
let s:out = []
for [s:name, s:how] in items({'Range': '-range', 'Count': '-count', 'Buf': '-range -addr=buffers', 'Load': '-range=% -addr=loaded_buffers',
      \ 'Win': '-range=% -addr=windows', 'Tab': '-range=% -addr=tabs', 'Arg': '-range=% -addr=arguments', 'Qf': '-range=% -addr=quickfix', 'Other': '-range -addr=other'})
  exe 'command! -bar -nargs=*' s:how s:name 'let g:log += [[<line1>, <line2>, <count>, <range>, <q-mods>, <q-args>]]'
endfor
func! Parse(line)
  let g:log += [luaeval('{pcall(vim.api.nvim_parse_cmd, _A, {})}', a:line)]
endfunc
func! Exmode(line)
  call feedkeys("gQ" .. a:line .. "\<CR>vi\<CR>", 'xt')
  let g:log += [mode(1)]
endfunc
func! Note()
  let g:log += [getcmdline(), getcmdpos()]
  return ''
endfunc
func! Typed(line)
  call feedkeys(":" .. a:line .. "\<C-g>\<C-r>=Note()\<CR>\<C-g>\<C-t>\<C-r>=Note()\<CR>\<Esc>", 'xt')
endfunc
func! Fresh()
  silent! diffoff!
  silent! tabonly!
  silent! only!
  silent! %bwipe!
  set diffanchors& verbose=0
  silent args one two three
  enew
  call setline(1, json_decode(join(readfile('lines.json'), '')))
  tabnew side
  tabfirst
  call setqflist([{'bufnr': bufnr('two'), 'lnum': 1, 'text': 'q'}, {'text': 'none'}, {'bufnr': bufnr('one'), 'lnum': 1}])
  call setpos("'a", [0, 3, 1, 0])
  call setpos("'b", [0, 9, 1, 0])
  delmarks x
  11,13fold
  call setpos("'<", [0, 2, 1, 0])
  call setpos("'>", [0, 4, 1, 0])
  let @/ = 'foo'
  call cursor(5, 1)
  set nomodified
endfunc
for s:lines in s:probes
  call Fresh()
  let g:log = []
  let s:first = bufnr('')
  let s:step = []
  for s:line in s:lines
    let v:errmsg = ''
    try
      let s:text = execute(s:line, '')
    catch
      let s:text = v:exception
    endtry
    let s:step += [[substitute(s:text, '\<' .. s:first .. '\>', 'N', 'g'), v:errmsg]]
  endfor
  let s:base = s:first
  let s:out += [[s:lines, g:log, s:step, getbufline(s:first, 1, '$'), getcurpos(), bufname(), winlayout()[0], winnr('$'), tabpagenr(), tabpagenr('$'),
        \ @/, argc(), getqflist({'idx': 0}).idx, getbufvar(s:first, '&mod')]]
endfor
call writefile([json_encode(s:out)], 'out')
qall!
"""


def run(binary: str) -> list:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        for name in ("one", "two", "three", "side"):
            (home / name).write_text(f"{name}\nfoo\nend\n")
        (home / "lines.json").write_text(json.dumps(SETUP_LINES))
        (home / "probes.json").write_text(json.dumps(PROBES))
        (home / "driver.vim").write_text(DRIVER)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-S", "driver.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=280,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        text = out.read_text(errors="surrogateescape").replace(str(home), "<home>")
        # The two programs of `:!split|new` run side by side: either may complain first.
        first, second = r"sh: new: command not found\n", r"split: read: Inappropriate ioctl for device\n"
        text = text.replace(second + first, first + second)
        return json.loads(re.sub(r"<Lua \d+", "<Lua N", text))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    for want, got in zip(run(str(oracle_path())), run(rvim), strict=True):
        if want != got:
            bad += 1
            if bad <= 40:
                print(f"FAIL {want[0]!r}")
                for a, b in zip(want[1:], got[1:], strict=True):
                    if a != b:
                        print(f"  rvim {str(b)[:300]}\n  nvim {str(a)[:300]}")
    print(f"addresses and modifiers of commands: {len(PROBES)} probes, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
