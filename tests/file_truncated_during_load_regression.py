#!/usr/bin/env python3
"""Loading a file survives another process truncating it at that moment.

Files were read through a memory map of the live file, so a truncate during the load killed the
editor with SIGBUS. The buffer must hold text the file had, and the editor must stay alive.
Usage: file_truncated_during_load_regression.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import threading
from pathlib import Path
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
LINE = b"some text in a line of the file\n"
SCRIPT = """
set autoread noswapfile undolevels=-1
let s:wrong = 0
for s:i in range(60)
  silent! edit! f
  let s:wrong += len(filter(getline(1, '$')[:-2], 'v:val !=# "some text in a line of the file"'))
endfor
call writefile([s:wrong], 'done')
qall!
"""


def load_while_truncating(binary: Path, size: int, threshold: int) -> str:
    text = LINE * (size // len(LINE))
    with tempfile.TemporaryDirectory(prefix="load-truncate-") as scratch:
        directory = Path(scratch)
        file = directory / "f"
        file.write_bytes(text)
        (directory / "s.vim").write_text(SCRIPT)
        stop = threading.Event()

        def writer() -> None:
            with open(file, "r+b", buffering=0) as handle:
                while not stop.is_set():
                    for keep in (0, len(LINE) * (len(text) // len(LINE) // 2)):
                        os.ftruncate(handle.fileno(), keep)
                        os.pwrite(handle.fileno(), text[keep:], keep)

        thread = threading.Thread(target=writer)
        thread.start()
        try:
            editor = subprocess.run(
                [binary, "-u", "NONE", "-i", "NONE", "--headless", "-S", "s.vim"],
                cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
                env=editor_env(binary, RVIM_LARGE_FILE_THRESHOLD=str(threshold), XDG_STATE_HOME=scratch),
            )
        finally:
            stop.set()
            thread.join()
        if editor.returncode:
            return f"editor ended with {editor.returncode}: {editor.stderr[-300:]!r}"
        wrong = (directory / "done").read_text().strip()
        return "" if wrong == "0" else f"{wrong} lines that were never in the file"


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    cases = {"below the large-file threshold": 1 << 30, "large file": 65536}
    failed = 0
    for name, threshold in cases.items():
        problem = load_while_truncating(binary, 2 << 20, threshold)
        failed += bool(problem)
        if problem:
            print(f"FAIL {name}: {problem}")
    print(f"file_truncated_during_load_regression: {len(cases) - failed}/{len(cases)} passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
