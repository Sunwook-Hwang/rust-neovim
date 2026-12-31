#!/usr/bin/env python3
"""A program replaced during a match is the one its owner keeps (pinned nvim 0.12.6).

When the NFA engine runs into 'maxmempattern' it gives up with E363, frees the program and
compiles the pattern for the backtracking engine. Everything that keeps a program across
matches must take the new one: shared autocommand patterns, file name patterns, `:function
/pat`, histdel(), :argdelete and 'wildignore'. Patterns over 4096 bytes are not in the
shared program cache, so a stale program there is freed memory.
"""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

SCRIPT = r"""
set nomore maxmempattern=1
let g:out = {}
let g:log = []
let s:name = repeat('abc', 12) . 'x.zz'
let s:re = '\(a\|b\|c\).*\(a\|b\|c\).*\(a\|b\|c\).*\1.*\2.*\3.*[xy]\.zz'
let s:pad = repeat('Q', 4200)

func Case(name, code)
  messages clear
  let g:log = []
  for line in a:code
    exe line
  endfor
  let g:out[a:name] = [g:log, count(execute('messages'), 'E363')]
  for i in range(300)
    call matchstr('foo' . i, 'f.*' . i . '[a-z]*')
  endfor
endfunc

for [kind, tail] in [['cached', '[xy].zz'], ['uncached', '{[xy].zz,' . s:pad . '}']]
  let pat = '*{a,b,c}*{a,b,c}*{a,b,c}*\1*\2*\3*' . tail
  " Every autocommand has its own error; sharing the program must not show.
  call Case(kind . ' autocmd', [
        \ 'augroup one',
        \ 'autocmd BufNewFile ' . pat . ' call add(g:log, "one")',
        \ 'autocmd BufReadPost ' . pat . ' call add(g:log, "two")',
        \ 'augroup END',
        \ 'doautocmd BufNewFile ' . s:name,
        \ 'doautocmd BufNewFile ' . s:name,
        \ 'doautocmd BufNewFile abc.zz',
        \ 'autocmd BufWritePre ' . pat . ' call add(g:log, "three")',
        \ 'doautocmd BufWritePre ' . s:name,
        \ 'doautocmd BufReadPost ' . s:name,
        \ 'autocmd! one',
        \ 'autocmd BufReadPost ' . pat . ' call add(g:log, "four")',
        \ 'doautocmd BufReadPost ' . s:name,
        \ 'doautocmd BufWritePre ' . s:name,
        \ 'doautocmd BufNewFile ' . s:name,
        \ 'autocmd! BufReadPost',
        \ 'autocmd! BufWritePre',
        \ ])
  " A pattern with a slash is tried on the full name, then on the name as given.
  call Case(kind . ' autocmd path', [
        \ 'autocmd BufNewFile */sub/' . pat . ' call add(g:log, "full")',
        \ 'autocmd BufNewFile sub/' . pat . ' call add(g:log, "short")',
        \ 'doautocmd BufNewFile sub/' . s:name,
        \ 'doautocmd BufNewFile sub/' . s:name,
        \ 'doautocmd BufNewFile other/' . s:name,
        \ 'autocmd! BufNewFile',
        \ ])
  " No regexp at all.
  call Case(kind . ' buffer autocmd', [
        \ 'autocmd User <buffer> call add(g:log, "local")',
        \ 'doautocmd User ' . s:name,
        \ 'autocmd! User',
        \ ])
  call Case(kind . ' wildignore', [
        \ 'let &wildignore = "*.o," . escape(g:pat, ",")',
        \ 'call add(g:log, glob("*.zz", 0, 1))',
        \ 'call add(g:log, glob("*.zz", 0, 1))',
        \ 'call add(g:log, glob("*.zz", 1, 1))',
        \ 'set wildignore&',
        \ ])
  let g:re = s:re . (kind == 'cached' ? '' : '\%(' . s:pad . '\)\=')
  call Case(kind . ' histdel', [
        \ 'call histdel(":")',
        \ 'call histadd(":", "keep 1")',
        \ 'call histadd(":", s:name)',
        \ 'call histadd(":", "x" . s:name)',
        \ 'call histadd(":", "keep 2")',
        \ 'call add(g:log, histdel(":", g:re))',
        \ 'call add(g:log, map(range(1, 5), "histget(\":\", v:val)"))',
        \ 'call add(g:log, histdel(":", g:re))',
        \ ])
  call Case(kind . ' function list', [
        \ 'call add(g:log, execute("function /" . g:fre))',
        \ 'call add(g:log, execute("function /" . g:fre))',
        \ ])
  " `=~` with a constant pattern keeps its program in the compiled function.
  exe "func! Match()\n return s:name =~ '" . g:re . "'\nendfunc"
  call Case(kind . ' match operator', [
        \ 'call add(g:log, [Match(), Match(), Match()])',
        \ ])
  call Case(kind . ' formatlistpat', [
        \ 'enew! | call setline(1, [s:name . repeat(" word", 60), s:name . repeat(" more", 60)])',
        \ 'setlocal breakindent breakindentopt=list:-1 linebreak wrap',
        \ 'let &l:formatlistpat = "^" . g:re . "\\s*"',
        \ 'redraw',
        \ 'call add(g:log, map([1, 100, 200, 300], "screenpos(0, 1, v:val)"))',
        \ 'call add(g:log, map([1, 100, 200, 300], "screenpos(0, 2, v:val)"))',
        \ 'enew!',
        \ ])
  call Case(kind . ' argdelete', [
        \ 'exe "args keep1 " . s:name . " keep2 y" . s:name',
        \ 'exe "argdelete " . g:pat',
        \ 'call add(g:log, argv())',
        \ 'argdelete *',
        \ ])
  call Case(kind . ' string functions', [
        \ 'call add(g:log, matchstr(s:name, g:re))',
        \ 'call add(g:log, matchstr(s:name, g:re))',
        \ 'call add(g:log, substitute(s:name . s:name, g:re, "#", "g"))',
        \ 'call add(g:log, split("1" . s:name . "2", g:re))',
        \ 'call add(g:log, filter([s:name, "abc"], "v:val =~ g:re"))',
        \ ])
endfor
call writefile([json_encode(g:out)], $OUT)
qa!
"""

# `:function /pat` runs on every function name, which must hold a match.
FUNCTIONS = """
let g:fre = '\\(a\\|b\\|c\\).*\\(a\\|b\\|c\\).*\\(a\\|b\\|c\\).*\\1.*\\2.*\\3.*[xy]'
func F_abcabcabcabcabcabcabcabcabcabcabcabcx()
endfunc
func F_abcabcabcabcabcabcabcabcabcabcabcabcy()
endfunc
func F_other()
endfunc
"""


def run(binary: Path, home: Path) -> dict:
    work = home / "work"
    (work / "sub").mkdir(parents=True)
    name = "abc" * 12 + "x.zz"
    for path in (name, "abc.zz", "keep.zz", f"sub/{name}", "sub/abc.zz"):
        (work / path).write_text("")
    script = home / "case.vim"
    script.write_text(FUNCTIONS + SCRIPT)
    out = home / "out.json"
    env = dict(os.environ, OUT=str(out), HOME=str(home), NVIM_LOG_FILE=os.devnull)
    env.pop("VIMRUNTIME", None)
    if binary != ORACLE:
        env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(binary), "-u", "NONE", "-i", "NONE", "-n", "--headless", "-S", str(script)],
        cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120,
    )
    if not out.is_file():
        return {"crash": [proc.returncode, proc.stderr[-400:]]}
    return json.loads(out.read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="regex-fallback-") as tmp:
        root = Path(tmp).resolve()
        got = run(binary, root / "rvim")
        want = run(ORACLE, root / "nvim") if ORACLE.is_file() else None
    if want is None:
        print(f"FAIL: nvim 0.12.6 not found at {ORACLE}", file=sys.stderr)
        return 1
    # The cases prove nothing unless the engine really gave up.
    # nvim cuts a 'wildignore' item off at MAXPATHL, so the long one never matches.
    unused = ("cached buffer autocmd", "uncached buffer autocmd", "uncached wildignore")
    idle = [k for k, v in want.items() if k not in unused and v[1] == 0]
    bad = [k for k in {**want, **got} if want.get(k) != got.get(k)]
    for key in idle:
        print(f"[FAIL] {key}: no engine fallback in nvim")
    for key in bad:
        print(f"[FAIL] {key}\n  rvim {str(got.get(key))[:600]}\n  nvim {str(want.get(key))[:600]}")
    if idle or bad:
        return 1
    print(f"regex_engine_fallback_owner_parity: {len(want)}/{len(want)} match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
