#!/usr/bin/env python3
"""What the editor writes to a pipe that is full goes out later, like in nvim 0.12.6.

stdioopen() makes the pipe that stdout and stderr share non-blocking. A write that gave up when the pipe took nothing at the
moment lost all but the first 64 KiB of what chansend(v:stderr) had to say; `--api-info` writes in the same way.

usage: stderr_full_pipe_parity.py <binary>
"""

import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
CASES = {
    "chansend": (["+call stdioopen({})", '+echo chansend(v:stderr, repeat("x", 200000))', "+q"], True),
    "chansend twice": (["+call stdioopen({})", '+echo chansend(v:stderr, repeat("x", 90000)) chansend(v:stderr, repeat("y", 90000))', "+q"], True),
    "api-info": (["--api-info"], True),
    "api-info to a non-blocking pipe": (["--api-info"], False),
}


def run(binary: Path, arguments: list[str], blocking: bool) -> tuple[int, int, bytes]:
    """The exit status, how much arrived at a reader that begins late, and the end of it."""
    with tempfile.TemporaryDirectory() as home:
        read, write = os.pipe()
        os.set_blocking(write, blocking)
        editor = subprocess.Popen(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", *arguments],
            env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, stdout=write, stderr=write,
        )
        os.close(write)
        time.sleep(1)
        with os.fdopen(read, "rb") as pipe:
            text = pipe.read()
        try:
            return editor.wait(20), len(text), text[-40:]
        finally:
            editor.kill()


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary, wrong = Path(sys.argv[1]).resolve(), 0
    with ThreadPoolExecutor(4) as pool:
        both = {name: [pool.submit(run, editor, *case) for editor in (binary, ORACLE)] for name, case in CASES.items()}
        for name, (ours, theirs) in both.items():
            if ours.result() != theirs.result():
                wrong += 1
                print(f"{name}: editor {ours.result()} | oracle {theirs.result()}")
    print(f"{'FAIL' if wrong else 'PASS'} {len(CASES)} writers, {wrong} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
