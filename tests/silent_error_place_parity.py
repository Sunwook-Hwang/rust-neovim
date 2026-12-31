#!/usr/bin/env python3
"""Where an error says it happened, and where a silent error is written, against nvim 0.12.6.

"Error in <script or function>:" and "line N:" stand before an error, once per place. Under
`:silent!` nothing is shown, but `:redir`, execute() and 'verbosefile' still get the error with
its place. Each case runs the failing commands in a script, a function and a nested function.
usage: silent_error_place_parity.py [binary]
"""

import os
import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
FAILS = ["let y = nope", "let y = nope | let y = nope", "call Nope()", "nosuchcommand", "echoerr 'mine'", "call assert_equal(1, 2)", "unlet nope", "call Fails()", "call Outer()", "source $PART"]
QUIET = ["", "silent! ", "silent ", "noautocmd silent! ", "verbose silent! "]
SINKS = {
    "nothing": ("", ""),
    "variable": ("redir => g:sink", "redir END"),
    "register": ("redir @a", "redir END"),
    "file": ("redir! > $SINK", "redir END"),
    "verbosefile": ("set verbosefile=$SINK.verbose", "set verbosefile="),
    "execute": ("let g:sink = execute(%s, '')", ""),
    "execute silent!": ("let g:sink = execute(%s, 'silent!')", ""),
}
HEAD = """
func Fails()
  let a = 1
  let y = nope
  let y = nope
  silent! let y = nope
  let y = nope2
endfunc
func Outer()
  call Fails()

  let y = nope3
endfunc
"""


def script() -> str:
    lines = [HEAD]
    for number, (sink, quiet, fail) in enumerate(product(SINKS, QUIET, FAILS)):
        start, stop = SINKS[sink]
        command = quiet + (fail if " | " not in fail else fail.replace(" | ", " | " + quiet))
        if sink == "variable" and "Outer" in fail:
            command = f"exe 'echo 1' | {command}"
        body = [start % ("'" + command.replace("'", "''") + "'")] if "%s" in start else [start, command, stop]
        lines += ["messages clear", "let v:errmsg = '' | let g:sink = '' | let @a = '' | let v:errors = []"]
        lines += ["call delete($SINK) | call delete($SINK . '.verbose')", *body]
        lines += [
            f"call add(g:out, [{number}, {sink!r}, {command.replace(chr(39), '`')!r}, v:errmsg, g:sink, @a, "
            "filereadable($SINK) ? readfile($SINK) : 0, filereadable($SINK . '.verbose') ? readfile($SINK . '.verbose') : 0, "
            "v:errors, execute('messages')])"
        ]
    fails = "call assert_fails('call Outer()', 'E121', '', 1, 'Fails')"
    lines += ["let v:errors = []", fails, "call add(g:out, v:errors)"]
    return "\n".join(["let g:out = []", *lines, "call writefile(map(g:out, {_, v -> string(v)}), $RESULT)", "qall!", ""])


def results(binary: Path, home: Path) -> list[str]:
    home.mkdir()
    (home / "run.vim").write_text(script())
    (home / "part.vim").write_text("let y = nope\n\nlet y = nope\nsilent! let y = nope4\ncall Fails()\nlet y = nope5\n")
    names = {"RESULT": "result", "SINK": "sink", "PART": "part.vim"}
    env = editor_env(binary, str(home)) | {name: str(home / file) for name, file in names.items()}
    argv = [str(binary), "--clean", "-u", "NONE", "--headless", "-i", "NONE", "-n", "-S", str(home / "run.vim")]
    done = subprocess.run(argv, env=env, cwd=home, capture_output=True, text=True, timeout=120)
    if not (home / "result").exists():
        raise SystemExit(f"FAIL: {binary} wrote no result (exit {done.returncode}): {done.stderr[-2000:]}")
    shown = done.stderr.replace("\r", "").split("\n")
    lines = (home / "result").read_text(errors="replace").splitlines() + shown
    return [line.replace(str(home), "HOME") for line in lines]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="silent-error-") as home:
        # One length of the path for both: a message is cut to the width of the screen.
        want, got = (results(b, Path(home) / n) for n, b in (("nvim", ORACLE), ("rvim", binary)))
    different = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in different[:20]:
        print(f"nvim: {w}\nrvim: {g}")
    failed = bool(different) or len(want) != len(got) or len(want) < len(SINKS) * len(QUIET) * len(FAILS)
    print(f"FAIL ({len(different)} of {len(want)}, {len(got)} lines)" if failed else f"PASS ({len(want)} lines)")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
