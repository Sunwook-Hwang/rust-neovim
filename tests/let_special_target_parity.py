#!/usr/bin/env python3
"""`:let`, `:const` and `:for` with an option, an environment variable or a register as the target.

The matrix is target x operator x value x form (alone, in `[...]`, `:for`, `:const`, with text after
the target, in a function), plus loops over text and Blobs and `:function /pattern`. The message,
v:errmsg and the value of every target afterwards are those of nvim 0.12.6.

Usage: let_special_target_parity.py BINARY [--seed N] [--share N]
"""
from __future__ import annotations

import argparse
import random
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
LONG = "$" + "LONG_NAME_" * 9

PRELUDE = r"""
set nomore
let s:out = []
let s:state = ['&ts', '&g:ts', '&l:ts', '&ul', '&g:ul', '&l:ul', '&wrap', '&g:wrap', '&autoread', '&l:autoread', '&g:autoread',
      \ '&path', '&g:path', '&l:path', '&tags', '&l:tags', '&opfunc', '&t_xx', '&aleph', '&cedit', '$X', '$LONG', 'getreg("a", 1, 1)',
      \ 'getregtype("a")', 'getreg("A")', '@"', '@/', 'getreg("=", 1)', '@z', '@1', 'getreg("_")', 'g:seen', 'g:v']
func State()
  return join(map(copy(s:state), {_, e -> e ==# '$LONG' ? getenv($LONGNAME) : string(eval(e))}), ' ')
endfunc
func Reset()
  set ts=8 ul=1000 wrap autoread& path& tags& opfunc& cedit& noautoread
  setlocal ul=-123456 autoread< path= tags= ts=8
  let $X = 'env'
  call setenv($LONGNAME, 'long')
  call setreg('a', ['one', 'two'], 'l')
  let @/ = 'search'
  let @z = 'zet'
  let @1 = 'first'
  let @" = 'unnamed'
  let g:seen = []
  let g:v = 'old'
endfunc
func Case(statement)
  for quiet in [0, 1]
    call Reset()
    let v:errmsg = ''
    let error = ''
    try
      if quiet
        silent! exe a:statement
      else
        exe a:statement
      endif
    catch
      let error = v:exception
    endtry
    call add(s:out, substitute(error .. ' | ' .. v:errmsg .. ' | ' .. State(), '\n', '\\n', 'g'))
  endfor
endfunc
func Listed()
  return 1
endfunc
func ListedToo()
  return 2
endfunc
"""

TARGETS = ["&ts", "&g:ts", "&l:ts", "&l:ul", "&wrap", "&g:wrap", "&l:autoread", "&path", "&l:path", "&g:tags", "&opfunc",
           "&t_xx", "&t_", "&aleph", "&cedit", "&nosuchoption", "&g:nosuch", "&", "&g:", "&1", "&ts8", "$X", LONG, "$", "$1x", "$X-Y",
           "@a", "@A", '@"', "@@", "@/", "@=", "@_", "@1", "@~", "@%", "@"]
VALUES = ["4", "-3", "0", "2.5", "'7'", "'0'", "''", "'text'", "v:true", "v:false", "v:null", "[1]", "{'a': 1}", "0z01",
          "function('len')", "{x -> x}", "\"two\\nlines\"", "99999999999"]
OPERATORS = ["=", "+=", "-=", "*=", "/=", "%=", ".=", "..="]
FORMS = ["let {t} {o} {v}", "let [{t}, g:v] {o} [{v}, 5]", "let [g:v; {t}] {o} [5, {v}]", "const {t} {o} {v}",
         "for {t} in [{v}, 1] | call add(g:seen, {v}) | endfor", "for [g:v, {t}] in [[1, {v}]] | endfor", "let {t} x {o} {v}",
         "let   {t}   {o}   {v} | let g:v = 'next'", "let {t}{o}{v}", "let {t}[0] {o} {v}", "let [{t} g:v] {o} [{v}, 5]"]
IN_FUNCTION = "function! Inner()\n  let l:n = 1\n  let {t} {o} {v}\n  return l:n\nendfunction\ncall Inner()"
LOOPS = [f"for g:v in {over} | call add(g:seen, g:v) | endfor" for over in
         ("'abc'", "''", "'a\u0301e\u0301x'", "'\u20ac\u3042z'", "\"\\xffa\\x80\"", "0z", "0z01ff00", "[]", "v:_null_list", "v:_null_blob",
          "v:_null_string", "['s', [1], 0z01]", "'" + "k" + "\u0301" * 40 + "z'")]
LOOPS += [f"for {t} in {over} | call add(g:seen, [@a, &ts, $X]) | endfor" for t in ("@a", "&ts", "$X", "[@a, &ts]", "[@a; g:v]")
          for over in ("'pq'", "0z0407", "[3, 5]", "[[1, 2], [3, 4]]")]
LISTINGS = [f"let g:v = execute('function {what}')" for what in
            ("/Listed", "/^Listed$/", "/Listed/ | let g:seen = [1]", "/ListedT*o*$", "/nomatch", "/\\(", "/Lis\\/ted/", "Listed", "Listed | let g:seen = [2]",
             "! Listed", "Nope", "Nope | let g:seen = [3]", "Listed x")]

SHOWN = ["g:v", "g:v g:seen", "g:", "s:", "[g:v]", "[g:v", "[g:v, g:seen]", "g:v nosuch g:seen", "nosuch", "$X", "&ts", "@a", "g:v | let g:v = 1",
         "g:v[0]", "g:seen[0:]", "g:v x", "g:{'v'}", "g:{", "g:v = ", "g:v =", "g:v = 1 2", "g:v = 1 | let g:seen = 2",
         "g:v = 1 || | let g:seen = 2", "g:v = nosuch | let g:seen = 2", "g:v += | let g:seen = 2", "[a; b; c] = [1]", "[g:v; g:seen] = [1]",
         "[g:v; g:seen] = [1, 2, 3]", "[] = [1]", "[g:v, ] = [1]", "g:v ==1", "g:v => 1", "1", "g:v = 1\nlet g:seen = 2"]
LISTINGS += [f"{word} {what}" for what in SHOWN for word in ("let", "const")]
LISTINGS += [f"let g:seen = execute('{word} {what}')" for what in SHOWN if "'" not in what for word in ("let", "if 0 | let")]
RETURNS = ["", "1", "1 | let g:v = 1", "| let g:v = 1", "nosuch", "nosuch | let g:v = 1", "1 +", "[1", "1 2", '" text', "&ts", "Nope()", "1 || | let g:v = 1",
           "execute('let g:v = 3')", "s:nosuch(1)"]
LISTINGS += [f"function! Inner()\n  {before}return {value}\n  let g:v = 'after'\nendfunction\nlet g:seen = Inner()" for value in RETURNS
             for before in ("", "if 0 | ", "silent! ", "try | ")]
LISTINGS += [f"function! Inner()\n  for {what}\n    call add(g:seen, g:v)\n  endfor\n  let g:v = 'after'\nendfunction\ncall Inner()" for what in
             ("g:v in", "g:v in 3", "g:v in nosuch", "g:v in [1", "g:v in [1, 2] 3", "g:v in {}", "g:v on [1]", "g:v", "[g:v; g:x; g:y] in [1]",
              "g:v in 0z0102 | let g:seen = [9]", "g:v index", "g:v in\t[4, 5]", "g:v   in   'ab'", "[g:v, g:v] in [[1, 2]]")]
LISTINGS += [f"function! Inner(a, b = {default}, c = a:b)\n  return [a:a, a:b, a:c]\nendfunction\nlet g:v = Inner(1)\nlet g:seen = Inner(1, 2)"
             for default in ("2", "a:a", "nosuch", "[a:a, 1]", "&ts", "Nope()", "execute('let g:x = 1')")]


def quote(text: str) -> str:
    text = text.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{text}"'


def statements(seed: int, share: int) -> list[str]:
    out = [form.format(t=t, o=o, v=v) for form in FORMS for t in TARGETS for o in OPERATORS for v in VALUES
           # `:for` with a name that does not end there swallows the :endfor and waits for another one.
           if not form.startswith("for") or (o == "=" and t not in ("&1", "$1x", "$X-Y", "@"))]
    out += [IN_FUNCTION.format(t=t, o=o, v=v) for t in TARGETS for o in OPERATORS for v in VALUES]
    plain = [f"let {t} = {v}" for t in TARGETS for v in VALUES]
    return random.Random(seed).sample(out, len(out) // share) + plain + LOOPS + LISTINGS


def run(binary: Path, todo: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        lines = [PRELUDE]
        lines += [f"call Case({quote(command)})".replace("\n", "\\n") for command in todo]
        lines += [f"call writefile(s:out, '{out}')", "qa!"]
        script.write_text("\n".join(lines) + "\n", encoding="utf-8")
        env = editor_env(binary, tmp, LC_ALL="en_US.UTF-8", LONGNAME=LONG[1:])
        try:
            done = subprocess.run([str(binary), "-n", "-u", "NONE", "-i", "NONE", "--headless", "-S", str(script)], env=env,
                                  cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        if not out.exists():
            return [f"NO OUTPUT rc={done.returncode} {done.stderr[-400:]!r}"]
        return out.read_text(errors="replace").replace(str(Path(tmp).resolve()), "TMP").splitlines()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", default=str(ROOT / "rvim"))
    parser.add_argument("--seed", type=int, default=20261224)
    parser.add_argument("--share", type=int, default=20, help="run one in SHARE of the generated statements")
    parser.add_argument("--show", type=int, default=12)
    args = parser.parse_args()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    todo = statements(args.seed, args.share)
    got, want = (run(binary, todo) for binary in (Path(args.binary).resolve(), ORACLE))
    if len(want) != 2 * len(todo):
        print(f"FAIL the oracle answered {len(want)} of {2 * len(todo)} cases: {want[-1:]}")
        return 1
    fails = 0
    for i, expected in enumerate(want):
        answer = got[i] if i < len(got) else f"<missing> {got[-1][:300]}"
        if answer != expected:
            fails += 1
            if fails <= args.show:
                at = next((k for k, (x, y) in enumerate(zip(answer, expected)) if x != y), min(len(answer), len(expected)))
                at = max(at - 60, 0)
                print(f"FAIL {todo[i // 2]!r}\n     rvi ={answer[at:at + 220]!r}\n     nvim={expected[at:at + 220]!r}")
    print(f"let_special_target_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
