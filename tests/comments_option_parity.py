#!/usr/bin/env python3
"""'comments' means the same as in nvim for new lines, C indenting, formatting and joining (#254).

The Rust file type gives a start and an end part of a comment without a middle part. nvim lines a new
empty line in such a comment up with its start; rvim never did, because it looked for the missing part
as a text of one NUL. This runs each command that reads 'comments' on every line of a text of comments,
with each value that a file type plugin sets, and with values that leave out, empty, repeat or flag a part.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from itertools import product
from pathlib import Path

from _editor_env import editor_env, oracle_path

FLAGS = ["", "l", "r", "b", "f", "n", "O", "x", "3", "-2", "r2", "l-1", "lx", "rb", "0", "rn"]
VALUES = [
    "", ":", ",", "s:/*,e:*/", "s:/*,m:,e:*/", "s:,m:,e:", "s:,m:*,e:*/", "s:/*,m:*,e:", "m:*,e:*/", "e:*/", "s:/*", "m:*",
    "s:/*,m:*", "e:*/,m:*,s:/*", "s0:/*!,ex:*/,s1:/*,mb:*,ex:*/", "s0:/*!,m:,ex:*/,:///,://", "s:/*,e:*/,s:/**,m:**,e:*/",
    "s:/*,m:*,e:*/,s:/*!,e:*/", "s2:/*!,m:\\ ,e:*/", "sr:/*,m: ,ex:*/", "sr:/*,m:\\,,ex:*/", "s:/*,m:.,e:*/", "s:/*,m: *,e:*/",
    "sr:/*,mb:*,ex-3:*/", "s:/*,m:*,er:*/", "s:/*,m:*,el:*/", "s:/*,m:*,e4:*/", ":/*,:*,:*/", "s:/*,e:*/,:*", "n:>,fb:-", "n:,:#",
    "s:" + "/*" * 40 + ",m:*,e:*/", "s:/*,m:" + "*" * 60 + ",e:*/", "s:가,m:나,e:다", "s:/*,m:*,e:*/,b:#,:%",
    *(f"s{flag}:/*,m:*,e:*/" for flag in FLAGS), *(f"s{flag}:/*,e:*/" for flag in FLAGS),
    *(f"s:/*,m{flag}:*,ex:*/" for flag in FLAGS), *(f"s:/*,m{flag}:,ex:*/" for flag in FLAGS),
    *(f"sr:/*,m:*,e{flag}:*/" for flag in FLAGS), *(f"{flag}:/*,{flag}:*,{flag}:#" for flag in FLAGS),
]  # fmt: skip

TYPES = ["rust", "c", "cpp", "cs", "java", "javascript", "typescript", "go", "php", "scala", "swift", "kotlin", "dart", "css"]

TEXT = [
    "fn main() {", "    /* first", "       second", "    */", "", "    /*! first", "     * second", "", "\tthird", "     */",
    "  /**", "   * one", "   */", "  /*", "  */", "    /* one */ x", "// line", "    // line", "# hash", "- item", "  > quote",
    "% x", "/*", "*", "*/", "가 first", "  나 second", "다", "}",
]  # fmt: skip

SCRIPT = r"""
set nomore noswapfile report=0 textwidth=14 shiftwidth=4 undolevels=-1
let s:text = json_decode(readfile('text.json')[0])
let s:commands = ["ox\<Esc>", "o\<Esc>", "Ox\<Esc>", "Sx\<Esc>", "S\<Esc>", "A\<CR>x\<Esc>", "A\<CR>/\<Esc>", "A more words\<Esc>",
      \ "I\<CR>x\<Esc>", "==", "gqq", "gqj", "J", "3J", "o\<CR>\<Esc>"]
let s:out = []
filetype plugin indent on
syntax on
for s:value in json_decode(readfile('values.json')[0])
  " A file type brings its value and an 'indentexpr' that may use cindent().
  for s:how in s:value =~# '^filetype=' ? [s:value .. ' textwidth=14'] : ['cindent formatoptions=croql', 'nocindent autoindent formatoptions=croqlnj', 'cindent cinoptions=C1,c5 formatoptions=tcroj']
    enew!
    exe 'setlocal' s:how
    if s:value !~# '^filetype='
      let &l:comments = ''
      try
        let &l:comments = s:value
      catch
      endtry
    endif
    let s:row = [s:value, s:how, v:errmsg]
    for s:command in s:commands
      let s:changed = []
      for s:line in range(1, len(s:text))
        call setline(1, s:text)
        call cursor(s:line, 1)
        exe 'silent! normal!' s:command
        call add(s:changed, [s:line, getline(max([1, s:line - 1]), s:line + 2), line('$'), getpos('.')[1:2]])
        silent %d _
      endfor
      call add(s:row, [s:command, s:changed])
    endfor
    call add(s:out, json_encode(s:row))
    bwipe!
  endfor
endfor
call writefile(s:out, 'out')
qa!
"""

COLLECT = r"""
let s:values = {}
for s:type in getcompletion('', 'filetype')
  enew!
  exe 'silent! setfiletype' s:type
  let s:values[&l:comments] = 1
  bwipe!
endfor
call writefile([json_encode(sort(keys(s:values)))], 'out')
qa!
"""


def run(binary: str, script: str, values: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.vim").write_text(script)
        (home / "text.json").write_text(json.dumps(TEXT))
        (home / "values.json").write_text(json.dumps(values))
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    shipped = json.loads(run(str(oracle_path()), COLLECT, [])[0])
    assert len(shipped) > 40, shipped
    values = shipped + [value for value in VALUES if value not in shipped]
    values += [f"filetype={name}" for name in TYPES]
    parts = [values[start::2] for start in range(2)]
    with ThreadPoolExecutor(3) as pool:
        results = pool.map(lambda job: run(job[0], SCRIPT, job[1]), product((str(oracle_path()), rvim), parts))
        first, second, *ours = results
    want, got = first + second, ours[0] + ours[1]
    assert len(want) == len(got) == 3 * len(values) - 2 * len(TYPES), (len(want), len(got), len(values))
    failures = 0
    for mine, theirs in zip(map(json.loads, got), map(json.loads, want)):
        if mine == theirs:
            continue
        failures += 1
        if failures <= 30:
            print(f"FAIL comments={theirs[0]!r} {theirs[1]}")
            pairs = [(a[0], x, y) for a, b in zip(mine[3:], theirs[3:]) for x, y in zip(a[1], b[1]) if x != y]
            for command, x, y in pairs[:3]:
                print(f"  {command!r} on line {x[0]}: rvim {x[1:]}\n  {'':>12} nvim {y[1:]}")
            if mine[2] != theirs[2]:
                print(f"  rvim {mine[2]!r}, nvim {theirs[2]!r}")
    print(f"'comments' parity: {len(want)} settings, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
