#!/usr/bin/env python3
"""After a restart, v:oldfiles lists the files in nvim's order, also those last used in the same
second (all files of a session that opened them in windows or tab pages): the order was a random
one, and so was the choice of the files that `'N` in 'shada' keeps.

Every scenario runs in the nvim 0.12.6 oracle and in the tested editor; the file marks in the ShaDa
file and v:oldfiles of the next session have to be the same.

    shada_oldfiles_order_parity.py <editor binary>
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

DUMP = r"""
let marks = []
let shada = msgpackparse(readfile('s.shada', 'b'))
for i in range(0, len(shada) - 4, 4)
  let value = shada[i + 3]
  if index([7, 8, 10, 11], shada[i]) >= 0
    call add(marks, [shada[i], shada[i + 1], fnamemodify(value.f, ':t'), get(value, 'n', 34), get(value, 'l', 1)])
  endif
endfor
call writefile([json_encode([marks, map(copy(v:oldfiles), 'fnamemodify(v:val, ":t")')])], 'dump')
qa!
"""
# name: ('shada', the sessions: their arguments and commands, which end in the way the editor is left)
SCENARIOS = {
    "windows": ("'100", (("-O 1-6", ["qa!"]),)),
    "many windows": ("'100", (("-o 1-9", ["qa!"]),)),
    "tab pages": ("'100", (("-p 1-10", ["qa!"]),)),
    "windows closed one by one": ("'100", (("-O 1-8", ["windo q!"]),)),
    "tab pages closed one by one": ("'100", (("-p 1-8", ["tabdo windo q!"]),)),
    "limit": ("'5", (("-O 1-9", ["qa!"]),)),
    "limit and marks": ("'4,f1", (("-p 1-9", ["bufdo normal! 3Gmaix", "normal! mA", "wqa"]),)),
    "argument list": ("'100", (("1-20", ["argdo normal! G", "qa!"]),)),
    "large argument list": ("'100", (("1-60", ["argdo normal! G", "qa!"]),)),
    "hidden, deleted, wiped": ("'100", (("1-12", ["argdo normal! G", "bdelete f3", "bwipe f5", "edit f4", "qa!"]),)),
    "next session": ("'100", (("-O 1-9", ["qa!"]), ("-O 4-7", ["wincmd l", "qa!"]))),
    "next session, limit": ("'6", (("-p 1-9", ["bufdo normal! 3Gix", "wqa"]), ("-O 8-12", ["qa!"]))),
}  # fmt: skip


def files(arguments: str) -> list[str]:
    *flags, span = arguments.split()
    first, last = span.split("-")
    return flags + [f"f{number}" for number in range(int(first), int(last) + 1)]


def run(binary: Path, home: Path, shada: str, arguments: list[str]) -> None:
    command = [binary, "-u", "NONE", "-n", "--headless", "-i", "s.shada", "--cmd", f"set hidden shada={shada}", *arguments]
    subprocess.run(
        command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60, check=True,
    )


def result(binary: Path, name: str) -> tuple[list, list[str], bool]:
    """The marks (with the rank of their time), v:oldfiles, and whether each session took one second."""
    shada, sessions = SCENARIOS[name]
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        for number in range(1, 61):
            (home / f"f{number}").write_text("a b\nc d\ne f\ng\n", encoding="ascii")
        for arguments, commands in sessions:
            (home / "session.vim").write_text("\n".join([*commands, "qa!"]), encoding="ascii")
            time.sleep(1.01 - time.time() % 1)  # the times are in seconds: start with a new one
            run(binary, home, shada, [*files(arguments), "-S", "session.vim"])
        (home / "dump.vim").write_text(DUMP, encoding="ascii")
        run(binary, home, shada, ["-S", "dump.vim"])
        marks, oldfiles = json.loads((home / "dump").read_text(encoding="utf-8"))
    times = sorted({mark[1] for mark in marks})
    ranked = [[mark[0], times.index(mark[1]), *mark[2:]] for mark in marks]
    return ranked, oldfiles, len(times) <= len(sessions)


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary, oracle = Path(sys.argv[1]).resolve(), Path(oracle_path())

    def compare(name: str) -> str | None:
        for _ in range(8):  # again while a session on a loaded machine runs into the next second
            want, got = result(oracle, name), result(binary, name)
            if want == got:
                return None
            if want[2] and got[2]:
                break
        return f"{name}\n  oracle {want[1]}\n  got    {got[1]}\n  first  {next((p for p in zip(*(want[0], got[0])) if p[0] != p[1]), None)}"

    with ThreadPoolExecutor(3) as pool:
        failures = [failure for failure in pool.map(compare, SCENARIOS) if failure]
    for failure in failures:
        print("FAIL", failure)
    print(f"{len(SCENARIOS)} scenarios, {len(failures)} differ")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
