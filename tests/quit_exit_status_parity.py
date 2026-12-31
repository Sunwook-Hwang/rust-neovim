#!/usr/bin/env python3
"""An editor in a real terminal ends with the exit status of nvim 0.12.6, however it is left.

What the values of a thread do when they are dropped at its end runs after `:q`, when nothing can report it: an arena that
gave its blocks back to a pool that was gone ended every interactive editor with SIGABRT. No headless test sees this.

usage: quit_exit_status_parity.py <binary>
"""

import os
import select
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _pty_process import PtyProcess

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
CASES = {
    "plain": [
        ":q\r",
    ],
    "edit": [
        "ihello\x1b",
        ":w f\r",
        ":q\r",
    ],
    "function": [
        ":function! F()\rreturn 1\rendfunction\r",
        ":let g:P=function(\"F\")\r",
        ":let g:L={-> F()}\r",
        ":qa!\r",
    ],
    "dict": [
        ":let g:d={}\r",
        ":function! g:d.f()\rreturn self\rendfunction\r",
        ":let g:d.p=function(g:d.f,[1],g:d)\r",
        ":qa!\r",
    ],
    "lua": [
        ":lua X=vim.fn[\"function\"](\"tr\"); vim.g.a={1}; vim.uv.new_timer():start(5,5,function() end)\r",
        ":qa!\r",
    ],
    "term": [
        ":terminal\r",
        "echo hi\r",
        ":qa!\r",
        "\x1c\x0e:qa!\r",
    ],
    "regex": [
        "ifoo\x1b",
        ":s/f/\\=toupper(submatch(0))/\r",
        ":qa!\r",
    ],
    "ZQ": [
        "iabc\x1bZQ",
    ],
    "cq": [
        ":cq 3\r",
    ],
    "float": [
        ":lua vim.api.nvim_open_win(0,true,{relative=\"editor\",row=1,col=1,width=5,height=5})\r",
        ":qa!\r",
    ],
}


def leave(binary: Path, keys: list[str]) -> str:
    """How the editor ended after `keys`, with the panic message if there is one."""
    with tempfile.TemporaryDirectory() as home:
        env = {**editor_env(binary, home), "TERM": "xterm-256color"}
        with PtyProcess([binary, "--clean", "-n", "-i", "NONE"], env, home, (30, 100)) as editor:
            shown, waiting, end, turn = b"", list(keys), time.monotonic() + 30, None
            while time.monotonic() < end:
                if select.select([editor.fd], [], [], 0.05)[0]:
                    try:
                        data = os.read(editor.fd, 65536)
                    except OSError:
                        break
                    if not data:
                        break
                    shown, turn = shown + data, time.monotonic() + 0.3
                elif waiting and turn and time.monotonic() > turn:
                    os.write(editor.fd, waiting.pop(0).encode())
                    turn = time.monotonic() + 0.3
            try:
                status = editor.proc.wait(5)
            except subprocess.TimeoutExpired:
                status = None
        at = shown.find(b"panicked at")
        return f"exit {status}" + (f": {shown[at:at + 300].decode(errors='replace')}" if at >= 0 else "")


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary, wrong = Path(sys.argv[1]).resolve(), 0
    with ThreadPoolExecutor(4) as pool:
        actual = [pool.submit(leave, binary, keys) for keys in CASES.values()]
        expected = [pool.submit(leave, ORACLE, keys) for keys in CASES.values()]
        for name, ours, theirs in zip(CASES, actual, expected):
            if ours.result() != theirs.result():
                wrong += 1
                print(f"{name}: editor {ours.result()} | oracle {theirs.result()}")
    print(f"{'FAIL' if wrong else 'PASS'} {len(CASES)} ways to leave, {wrong} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
