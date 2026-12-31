#!/usr/bin/env python3
"""The files that keys come from and go to behave as in nvim 0.12.6: `-s file`, `-s -`,
`:source! file` (nested, missing, a directory, expanded names, more than 15), `-w` and `-W`.

    script_files_parity.py <editor binary>
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

END = ":call writefile(getline(1,'$') + [string(getcurpos()[1:2]), v:errmsg], 'out')\r:qa!\r"
FILES = {
    "keys": "ione\x1bo한 two\x1b" + END,
    "inner": "Ainner\x1b",
    "nul": "ia\x00b\x1bA\x80é\x1b" + END,
    "nested": ":source! inner\rA-outer\x1b" + END,
    "missing": ":source! none\rimissing\x1b" + END,
    "directory": ":source! .\rafter\x1b" + END,
    "expanded": ":let $NAME = 'inner'\r:source! $NAME\rAx\x1b" + END,
    "itself": ":let g:n = get(g:, 'n') + 1\r:if g:n < 20 | source! itself | endif\r:call setline(1, g:n)\r" + END,
    "waits": "ino end",
    "insert_twice": "3ix\x1bRyy\x1bgR\tz\x1bA\x0f0q\x1b" + END,
    "typed": "ione\x1b\x0c:echo 'a' | echo 'b'\r\rAtwo\x1b" + END,
}
# The arguments, what stdin holds, and what the file `log` has before.
CASES = [
    *((["-s", name], "", None) for name in FILES if name not in ("waits", "inner")),
    (["-s", "-"], FILES["keys"], None),
    (["-s", "none"], "", None),
    (["-s", "waits", "-c", "call timer_start(500, {-> execute('qa!')})"], "", None),
    (["-w", "log", "-s", "typed"], "", None),
    (["-w", "log", "-s", "typed"], "", "before"),
    (["-W", "log", "-s", "typed"], "", "before"),
    (["-w", "no/dir/log", "-s", "typed"], "", None),
    (["-c", "source! nested"], "", None),
]


def run(binary: Path, case: tuple) -> dict:
    arguments, stdin, log = case
    with tempfile.TemporaryDirectory() as name:
        home = Path(name)
        for file, keys in FILES.items():
            (home / file).write_bytes(keys.encode("utf-8", "surrogateescape"))
        if log is not None:
            (home / "log").write_text(log, encoding="utf-8")
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", *arguments]
        try:
            done = subprocess.run(command, input=stdin.encode(), env=editor_env(binary, home), cwd=home,
                                  capture_output=True, timeout=20, check=False)
        except subprocess.TimeoutExpired:
            return {"out": "never ends"}
        read = {file: (home / file).read_bytes() if (home / file).exists() else None for file in ("out", "log")}
        return {**read, "status": done.returncode, "stderr": done.stderr.replace(str(binary).encode(), b"EDITOR")}


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    failed = 0
    for case in CASES:
        ours, theirs = run(Path(sys.argv[1]).resolve(), case), run(Path(oracle_path()), case)
        if ours != theirs:
            failed += 1
            print(f"FAIL {case[0]}\n  editor {ours}\n  nvim   {theirs}")
    print(f"script_files_parity: {len(CASES) - failed} of {len(CASES)} cases equal")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
