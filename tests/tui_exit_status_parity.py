#!/usr/bin/env python3
"""TUI: the process exits with the editor's exit code.

The TUI process and the editor are separate. The editor announces a nonzero code
with the `error_exit` UI event, and the TUI must exit with it: `:cquit 3` gave 0.
The editor runs in a real pty; every status must match nvim 0.12.6.

Usage: tui_exit_status_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import select
import sys
import tempfile
import time
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _pty_process import PtyProcess

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
CASES = [("qa!", 0), ("cquit", 1), ("cquit 3", 3), ("2cquit", 2), ("cquit 0", 0)]


def run(binary: Path, runtime: Path | None, command: str) -> int:
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, TERM="xterm-256color", XDG_STATE_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "-c", command], env)
        fd = editor.fd
        deadline = time.time() + 20
        try:
            while time.time() < deadline:
                if select.select([fd], [], [], 0.05)[0]:
                    try:
                        data = os.read(fd, 65536)
                    except OSError:
                        data = b""
                    for _ in range(data.count(b"\x1b[c")):
                        os.write(fd, b"\x1b[?62;22c")
                if editor.proc.poll() is not None:
                    return editor.proc.returncode
            raise AssertionError(f"{binary}: `{command}` did not exit")
        finally:
            editor.close()


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    for command, expected in CASES:
        want = run(ORACLE, None, command)
        assert want == expected, f"nvim 0.12.6 `{command}`: {want}, expected {expected}"
        got = run(binary, ROOT / "runtime", command)
        assert got == want, f"`{command}`: exit status {got}, nvim 0.12.6 gives {want}"
    print("tui_exit_status_parity: ok (matches nvim 0.12.6)")


if __name__ == "__main__":
    main()
