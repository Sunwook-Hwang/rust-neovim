#!/usr/bin/env python3
"""An editor that a signal ends says so, keeps its swap file, and ends at once with the exit status of nvim 0.12.6.

SIGTERM, SIGHUP (the terminal window was closed) and SIGQUIT come in as callbacks of the event loop, and the editor ends right there, so
the loop is closed while it still turns. A check that refused this ended the editor with SIGABRT, without VimLeave and ShaDa.
Text that is not in the swap file yet is written to it there, all of its blocks: a poll of the loop after the first one is another way to
end with SIGABRT, and loses the others.

usage: deadly_signal_exit_parity.py <binary>
"""

import os
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SIGNALS = (signal.SIGTERM, signal.SIGHUP, signal.SIGQUIT)
BUSY = {
    "idle": "",
    "handles": "lua t = vim.uv.new_timer(); t:start(5, 5, function() end); p = vim.uv.new_pipe(); p:bind('sock'); p:listen(1, print)",
    "job": "call jobstart(['cat']) | call timer_start(20, {-> 0}, {'repeat': -1})",
    "unsaved": "set updatecount=100000 updatetime=600000 | call append(0, map(range(3000), {i -> 'line ' .. i .. ' of the text'}))",
}


def run(binary, number, setup):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory).resolve()
        script = root / "a.vim"
        script.write_text(
            "set updatecount=1 directory=.\nedit text\ncall setline(1, 'changed')\nautocmd VimLeave * call writefile([v:dying, v:exiting is v:null], 'left')\n"
            f"{BUSY[setup]}\ncall writefile(['up'], 'up')\n"
        )
        editor = subprocess.Popen(
            [binary, "--clean", "--headless", "-i", "shada", "-S", str(script)],
            env=editor_env(binary, root),
            cwd=root,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        until = time.monotonic() + 20
        while not (root / "up").exists() and time.monotonic() < until and editor.poll() is None:
            time.sleep(0.02)
        time.sleep(0.1)
        start = time.monotonic()
        editor.send_signal(number)
        try:
            said, _ = editor.communicate(timeout=20)
        except subprocess.TimeoutExpired:
            editor.kill()
            said, _ = editor.communicate()
        slow = time.monotonic() - start > 10
        left = (root / "left").read_text().split() if (root / "left").exists() else None
        swap = root / ".text.swp"
        kept = swap.read_bytes() if swap.exists() else b""
        lines = sum(b"line %d of the text" % number in kept for number in range(3000))
        return editor.returncode, said.decode(errors="replace").splitlines(), left, (root / "shada").exists(), (root / "sock").exists(), slow, lines


def main():
    binary = os.path.abspath(sys.argv[1])
    cases = [(number, setup) for number in SIGNALS for setup in BUSY]
    with ThreadPoolExecutor(3) as pool:
        ours = list(pool.map(lambda case: run(binary, *case), cases))
        theirs = list(pool.map(lambda case: run(str(ORACLE), *case), cases))
    wrong = 0
    for case, mine, other in zip(cases, ours, theirs):
        if mine != other:
            wrong += 1
            print(f"{case[0].name} {case[1]}\n  nvim: {other}\n  rvim: {mine}")
    print(f"{'FAIL' if wrong else 'PASS'} {len(cases)} ends, {wrong} wrong")
    all_kept = all(other[-1] == 3000 for case, other in zip(cases, theirs) if case[1] == "unsaved")
    return 1 if wrong or not all_kept or not all(other[2] for other in theirs) else 0


if __name__ == "__main__":
    sys.exit(main())
