"""`:function`, `:call` and `:delfunction` accept and refuse the same function names as nvim 0.12.6.

nvim's name check stops at the end of the name, so an empty name passes it: `:function g:()`
defines a function. rvim refused it with an empty "E475: Invalid argument: ", also when the real
error was in the arguments (`:function g:(a b)`). Found by the #171 message sweep.

Usage: function_name_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

# rvim always finds these; nvim does when its allocator puts the name behind the command.
OWN = {"call {'g:Fine'}(1)": "\\nfine [1]", "let g:pre = 'g:Fi' | call {g:pre}ne(2)": "\\nfine [2]"}
EXPECTED = {
    "echo g:()": r"\n5",
    "function g:(X()\nendfunction": r"Vim(function):E475: Invalid argument: X()\nendfunction",
}
COMMANDS = [
    "function g:()\nreturn 5\nendfunction", "echo g:()", "call g:()", "function g:", "function g:()\nendfunction",
    "function! g:()\nreturn 6\nendfunction", "echo g:()", "function g:(X()\nendfunction", "function s:(X()\nendfunction",
    "function s:()\nreturn 7\nendfunction", "echo s:()", "function s:", "delfunction g:", "delfunction s:", "delfunction g:",
    "function <SID>()\nreturn 1\nendfunction", "echo <SID>()", "delfunction <SID>", "function ()\nendfunction",
    "function 1()\nendfunction", "function g:1()\nendfunction", "function s:1()\nreturn 3\nendfunction", "echo s:1()",
    "function g:a()\nreturn 2\nendfunction", "function s:a#b()\nendfunction", "function g:a:b()\nendfunction",
    "function g:a-b()\nendfunction", "function d.()\nendfunction", "function d['']()\nreturn 8\nendfunction", "echo d['']()",
    "function d['a-b']()\nreturn 9\nendfunction", "echo d['a-b']()", "function d.x-y()\nendfunction",
    "function g:(a, b)\nreturn a:a + a:b\nendfunction", "echo g:(1, 2)", "echo function('g:')", "echo function('')",
    "echo call('', [1, 2])", "function /^$", "function g:X(a b)\nendfunction", "function g:X(a,)\nendfunction",
    "function g:X(1)\nendfunction", "function g:X(... , a)\nendfunction", "function g:X(a=1, b)\nendfunction",
    "function g:X() closure\nendfunction",
    # Names with an expression in braces. One that gives a colon, as `{'g:X'}`, is no row but in OWN: whether
    # nvim says E884 depends on where the allocator put the name.
    "function! g:Fine(...)\necho 'fine' a:000\nendfunction", "call {'Fine'}(1)",
    "function {'s:Own'}()\nreturn 'own'\nendfunction", "echo s:Own()", "echo s:{'Own'}()", "delfunction {'s:Own'}", "echo s:Own()",
    "delfunction Fi{'ne'} | echo 'next'", "call Fine()", "call {no_such}()", "call {'Fi'}{'ne'}()",
    # What follows the name or the call.
    "call d['a-b']() | echo 'after'", "call d['a-b']() trailing", "call d['a-b']", "call d.nokey()", "call d.nokey", "call [1]()", "call 5()",
    "call toupper('x') | echo 'after'", "call toupper('x').foo", "call toupper", "call toupper(", "call", "call ()", "call v:lua.type(1) | echo 1",
    "call v:lua.no.such()", "call v:lua.()", "call v:lua()", "let P = function('toupper', ['x'])", "call P()", "call P('y')", "call g:P('y') | echo 2",
    "delfunction d['a-b'] | echo keys(d)", "delfunction d['a-b']", "delfunction d.nokey", "delfunction toupper", "delfunction 5", "delfunction P",
    "delfunction Nope", "delfunction! Nope", "delfunction Nope trailing", "delfunction", "delfunction /x/", "defer toupper('x')", "let d.n = 5",
    "delfunction d.n", "call d.n()", "function d.n()\nendfunction", "function! d.n()\nreturn 'n'\nendfunction", "echo d.n()", "function d.n",
    "lockvar d", "function d.new()\nendfunction", "function! d.n()\nendfunction", "unlockvar d", "function g:.x()\nendfunction",
    "echo function('s:NoSuch')", "echo function('<SID>NoSuch')", "echo function('toupper x')", "echo funcref('toupper')", "echo function('<lambda>9')",
    "echo exists('*toupper') exists('*toupper(') exists('*toupper x') exists('*s:x') exists('*{\"tolower\"}')", "function <lambda>9", "function /zz9/ | echo 3",
    "0call append(0, 'x')", "1,99999call toupper('x')", "function Out()\nfunction In()\nendfunction\nendfunction", "call Out()", "call In()", "function Out",
]
PROBE = r"""
let s:out = []
let d = {}
for s:command in json_decode(join(readfile('commands.json')))
  let s:result = ''
  try
    let s:result = execute(s:command)
  catch
    let s:result = v:exception
  endtry
  call add(s:out, substitute(s:result, "\n", '\\n', 'g'))
endfor
call writefile(s:out, 'out')
qa!
"""


def probe(binary: Path, runtime: Path | None = None, commands: list[str] = COMMANDS) -> list[str]:
    # A build tree holds only part of the runtime, so rvim there sourced no startup script and said
    # `<SNR>1_` for nvim's `<SNR>22_`. The ids are compared too, so both editors get a full runtime.
    env = editor_env(binary)
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    with tempfile.TemporaryDirectory(prefix="function-name-") as raw:
        directory = Path(raw)
        (directory / "commands.json").write_text(json.dumps(commands))
        (directory / "probe.vim").write_text(PROBE)
        run = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-S", "probe.vim"],
            cwd=directory, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
        )
        out = directory / "out"
        if not out.exists():
            raise SystemExit(f"{binary}: no result, exit {run.returncode}: {run.stderr.decode(errors='replace')[-800:]}")
        return out.read_text(errors="backslashreplace").splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    actual = probe(binary, ROOT / "runtime")
    failures = [
        f"{command!r}: got {actual[COMMANDS.index(command)]!r}, want {want!r}"
        for command, want in EXPECTED.items()
        if actual[COMMANDS.index(command)] != want
    ]
    define = next(command for command in COMMANDS if command.startswith("function! g:Fine"))
    own = probe(binary, ROOT / "runtime", [define, *OWN])[1:]
    failures += [f"{command!r}: got {got!r}, want {want!r}" for (command, want), got in zip(OWN.items(), own, strict=True) if got != want]
    if ORACLE.is_file():
        failures += [
            f"{command!r}: got {got!r}, nvim {want!r}"
            for command, got, want in zip(COMMANDS, actual, probe(ORACLE), strict=True)
            if got != want
        ]
    for failure in failures:
        print(f"FAIL {failure}")
    if not failures:
        print(f"function_name_parity: {len(COMMANDS)} commands match nvim 0.12.6")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
