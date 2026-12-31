#!/usr/bin/env python3
""":echo, :echon, :echomsg, :echoerr and :execute with every kind of value, and skipped by `if 0`.

A command that is skipped is still parsed: `if 0 | echo f() (x) | endif` freed a string constant and
aborted. The output, the exception, v:errmsg and whether the next command runs are those of nvim 0.12.6.

Usage: echo_execute_parity.py BINARY [--seed N]
"""
from __future__ import annotations

import argparse
import itertools
import random
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

PRELUDE = r"""
set nomore
let s:out = []
let g:l = [1, 2]
func F(...)
  echo 'inner'
  return 7
endfunc
func Bad()
  let x = undefined_thing
  return 1
endfunc
func Case(statement)
  for silent in ['', 'silent!']
    let g:n = 0
    let v:errmsg = ''
    let error = ''
    let shown = ''
    try
      let shown = execute(a:statement, silent)
    catch
      let error = v:exception
    endtry
    call add(s:out, string([a:statement, shown, error, v:errmsg, g:n]))
  endfor
endfunc
"""
COMMANDS = ["echo", "echon", "echomsg", "echoerr", "execute", "silent! echo", "silent! execute"]
SKIPPED = ["if 0 | echo", "if 0 | execute", "if 0 | echomsg", "if 0 | let g:n =", "if 0 | return", "if 0 | call F", "if 1 | else | echo",
           "if 0 | throw", "if 0 | for x in", "if 0 | while", "if 0 | if", "if 0 | eval", "if 0 | unlet"]
VALUES = ["1", "'a b'", "[1,'x']", "{'k':0z01}", "v:null", "2.5", "nope", "'unended", "(1", "F()", "Bad()", "function('len')", '"l1\\nl2"',
          "''", "1 +", "x{y}", "[1", "'it''s'", "0z", "&ts", "$HOME[0:0]", "g:l[1]"]
CALLED = ["F()", "len('a')", "function('len')", "g:F()", "s:F(1, 2)", "'a'->len()", "len(1) (2)", "{x -> x}(3)", "g:l", "F", "F(F() (1))",
          "[F() (1)]", "{'a': F() (1)}", "g:l[F() (1)]", "F() (1).x", "F() (1)->len()", "v:lua.f()"]
AFTER = [" (1", " (1)", " (1) (2)", "(1)", " (1) | let g:n = 1", " (1)[0]", " ('a', 'b') . 'x'", " ? 1 : 2", " [0]", " .x", " ->len()"]
MORE = ["execute 'let g:n = 3' '| let g:n += 1'", "execute 'echo 1' | echo 2", "execute 'nosuch'", "execute 'if 1' | echo 5 | endif",
        'execute "let g:n = 5\\nlet g:n += 1"', "for i in range(3) | echon i | endfor"]


def statements(seed: int) -> list[str]:
    choose = random.Random(seed)
    out = list(MORE)
    for command in COMMANDS + SKIPPED:
        out += [f"{command} {a}{tail}" for a in VALUES + [""] for tail in ("", " | let g:n = 1", ' " c', "\n")]
        out += [f"{command} {a} {b} | let g:n = 2" for a, b in choose.sample(list(itertools.product(VALUES, VALUES)), 60)]
        out += [f"{command} {a}{b}" for a, b in choose.sample(list(itertools.product(VALUES, VALUES)), 20)]
    out += [f"{command} {call}{after}" for command in SKIPPED + ["echo", "echo 0 ? 1 :", "echo 1 ||", "echo 0 &&"] for call in CALLED for after in AFTER]
    return out


def run(binary: Path, todo: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        lines = [PRELUDE]
        for command in todo:
            text = command.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
            lines.append(f'call Case("{text}")')
        lines += [f"call writefile(s:out, '{out}')", "qa!"]
        script.write_text("\n".join(lines) + "\n", encoding="utf-8")
        try:
            done = subprocess.run([str(binary), "-n", "-u", "NONE", "-i", "NONE", "--headless", "-S", str(script)], env=editor_env(binary, tmp),
                                  cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        if not out.exists():
            return [f"NO OUTPUT rc={done.returncode} {done.stderr[-300:]!r}"]
        return out.read_text(errors="replace").replace(str(Path(tmp).resolve()), "TMP").splitlines()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", default=str(ROOT / "rvim"))
    parser.add_argument("--seed", type=int, default=20261224)
    parser.add_argument("--show", type=int, default=12)
    args = parser.parse_args()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    todo = statements(args.seed)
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
                print(f"FAIL {todo[i // 2]!r}\n     rvi ={answer[:260]!r}\n     nvim={expected[:260]!r}")
    print(f"echo_execute_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
