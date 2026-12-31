#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity: a pattern gives its message each time that it is used (#853).

nvim compiles a pattern for every use. rvim keeps the program, and kept those too whose compile gave a
message: E864 of a wrong engine number after \\%#=, and with 'verbose' that a pattern went over to the
backtracking engine. searchcount() compiles for each match. The options that a program depends on change between the uses as well.
What the kept programs hold has a limit in bytes: many large patterns do not make the editor grow.

usage: regex_kept_message_parity.py [rvim-binary]
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
PATTERNS = [
    r"\%#=", r"\%#=9a", r"\%#=a", r"\%#=3", r"\%#=~", r"\%#=0a", r"\%#=1a", r"\%#=2a", r"\%#=1", r"\%#=1[\l]", r"\%#=2[\l]",
    r"a\{2,900}", r"\%(\k\)\{1,300}", r"\(a\)\2", "a**", "[a", "[\\l]", r"[^\l]", r"[[:keyword:]]\+", r"[[:print:]]\+",
    r"\k\+", r"\p\+", "~", r"\cfoo", "foo", r"\vfo+", "a.c*", r"\%.l.", r"\%.c.", r"\%#a", r"\%V.", "\u0644", r"\z(a\)",
]
SETS = [
    "", "set re=1", "set re=2", "set re=0 cpo+=l", "set cpo-=l isk+=-", "set isk-=- isp=@", "set isp&", "set ic", "set scs",
    "set noic nomagic", "set magic", "set noarabicshape", "set arabicshape", "s/foo/x9/e", "s/x9/foo/e", "call cursor(3, 2)",
    "set verbose=1", "set re=1", "set re=2", "set re=0", "set verbose=0",
]
SCRIPT = r"""
set nomore shortmess+=S
call setline(1, ['a b\c foo', 'Foo-bar x9', "tab\tl\u0627\u0644 \u00e9", 'x', '', 'aaa~bbb'])
let [s:pats, s:sets] = json_decode(readfile('cases')[0])
for s:i in range(len(s:pats))
  exe 'func F' .. s:i .. "(t)\n return a:t =~ '" .. s:pats[s:i] .. "'\nendfunc"
endfor
func Use(how, i, p)
  let l:r = []
  redir => l:m
  for l:k in [1, 2, 3]
    let l:v = 'none'
    try
      if a:how == 'func' | let l:v = [F{a:i}('Foo l-a'), F{a:i}("9 x\u00e9")]
      elseif a:how == 'match' | let l:v = [match('aaFoo ~x-y', a:p), 'Foo l-a' !~# a:p]
      elseif a:how == 'sub' | let l:v = [substitute('aa Foo-b~', a:p, '<&>', 'g'), split('aa Foo-b~', a:p)]
      elseif a:how == 'search' | let l:v = [searchpos(a:p, 'nw'), searchpos(a:p, 'nbw')]
      elseif a:how == 'count' | let l:v = [searchcount({'pattern': a:p, 'maxcount': 0, 'timeout': 0})]
      elseif a:how == 'global' | let l:v = [execute('g/' .. a:p .. '/s//X/n')]
      elseif a:how == 'silent' | silent! let l:v = [match('aaFoo', a:p)]
      elseif a:how == 'wildignore' | let &wildignore = escape(a:p, ' \') | let l:v = [glob('*', 0, 1)]
      endif
    catch
      let l:v = [substitute(v:exception, '^.\{-}\zeE\d', '', '')]
    endtry
    call add(l:r, l:v)
  endfor
  redir END
  return [string(l:r), l:m]
endfunc
let s:answers = []
for s:set in s:sets
  silent! exe s:set
  for s:how in ['func', 'match', 'sub', 'search', 'count', 'global', 'silent', 'wildignore']
    for s:i in range(len(s:pats))
      call add(s:answers, [s:set .. ': ' .. s:how .. ' ' .. s:pats[s:i]] + Use(s:how, s:i, s:pats[s:i]))
    endfor
  endfor
endfor
set verbose=0
call writefile([json_encode(s:answers)], 'answers')
qa!
"""
GROW = r"""
vim.o.regexpengine = 2
local function held() return vim.uv.resident_set_memory() / 1e6 end
local before = held()
for i = 1, 40 do vim.fn.match('xx', ('\\v(b{500}){200}c%d'):format(i)) end
vim.fn.writefile({ vim.json.encode(held() - before) }, 'answers')
vim.cmd('qall!')
"""


def ask(binary: Path, name: str, script: str) -> object:
    with tempfile.TemporaryDirectory(prefix="regex-kept-") as tmp:
        home = Path(tmp)
        (home / name).write_text(script, encoding="utf-8")
        (home / "cases").write_text(json.dumps([PATTERNS, SETS]), encoding="utf-8")
        run = subprocess.run([str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", name],
                             env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=120)
        if not (home / "answers").exists():
            raise SystemExit(f"FAIL: {binary} ended with {run.returncode}: {run.stderr[-600:].decode(errors='replace')}")
        return json.loads((home / "answers").read_text(encoding="utf-8"))


def answers(binary: Path) -> list[tuple[str, str, list[str]]]:
    """The case, its values, and which messages came."""
    return [(case, values, re.findall(r"E\d+:|Switching", told)) for case, values, told in ask(binary, "t.vim", SCRIPT)]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    want, got = answers(Path(oracle_path())), answers(binary)
    wrong = [(w, g) for w, g in zip(want, got, strict=True) if w != g]
    for w, g in wrong[:12]:
        print(f"FAIL {w[0]}\n  nvim {w[1][:300]} {w[2]}\n  rvim {g[1][:300]} {g[2]}")
    # 40 programs of about 3 MB, of which 8 MB stay.
    grown = ask(binary, "grow.lua", GROW)
    print(f"regex_kept_message_parity: {len(want) - len(wrong)}/{len(want)} pass, 40 large patterns: {grown:.0f} MB more")
    return int(bool(wrong) or grown > 60)


if __name__ == "__main__":
    raise SystemExit(main())
