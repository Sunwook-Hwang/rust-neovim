#!/usr/bin/env python3
"""A real terminal Ctrl-C interrupts has('node') during a slow provider probe."""

from __future__ import annotations
from _pty_process import PtyProcess

from collections.abc import Callable
import errno
import os
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
CHILD_SLEEP = 5
BOUND_MS = 1500
PROBE_INTERVAL = 0.025
TERMINAL_REPLIES = {
    b"\x1b[6n": b"\x1b[1;1R",
    b"\x1b[c": b"\x1b[?1;2c",
    b"\x1b[0c": b"\x1b[?1;2c",
    b"\x1b]10;?": b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
    b"\x1b]11;?": b"\x1b]11;rgb:0000/0000/0000\x1b\\",
}


def wait_for(
    fd: int, deadline: float, ready: Callable[[bytearray], bool], stage: str,
    probe: bytes | None = None,
) -> None:
    output = bytearray()
    next_probe = 0.0
    while not ready(output):
        now = time.monotonic()
        remaining = deadline - now
        if remaining <= 0:
            raise AssertionError(f"{stage}; terminal tail: {bytes(output[-500:])!r}")
        if probe is not None and now >= next_probe:
            os.write(fd, probe)
            next_probe = now + PROBE_INTERVAL
        if not select.select([fd], [], [], min(remaining, 0.01))[0]:
            continue
        try:
            data = os.read(fd, 65536)
        except OSError as error:
            if error.errno != errno.EIO:
                raise
            data = b""
        if not data:
            raise AssertionError(f"editor exited while {stage}; terminal tail: {bytes(output[-500:])!r}")
        previous_size = len(output)
        output.extend(data)
        for query, reply in TERMINAL_REPLIES.items():
            pos = output.find(query, max(0, previous_size - len(query) + 1))
            while pos != -1:
                os.write(fd, reply)
                pos = output.find(query, pos + len(query))
    if time.monotonic() > deadline:
        raise AssertionError(stage)


def run_case(binary: Path, runtime: Path | None) -> float:
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory)
        bindir = tmp / "bin"
        bindir.mkdir()
        node = bindir / "node"
        node.write_text(
            '#!/bin/sh\n[ "$1" = -v ] || exit 2\n'
            f": > child-started\nsleep {CHILD_SLEEP}\n: > child-finished\necho v20.0.0\n"
        )
        node.chmod(0o755)
        env = dict(os.environ, TERM="xterm-256color", LC_ALL="C",
                   PATH=f"{bindir}:{os.environ['PATH']}", XDG_STATE_HOME=directory,
                   XDG_DATA_HOME=directory, XDG_CACHE_HOME=directory)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([
            binary, "--clean", "--cmd", "autocmd VimEnter * call writefile([], 'editor-ready')",
            "--cmd", "nnoremap <silent> <F8> <Cmd>call setline(1, '__PING__')<CR>",
        ], env, cwd=tmp)
        fd = editor.fd
        try:
            wait_for(fd, time.monotonic() + 10, lambda _: (tmp / "editor-ready").exists(),
                     "waiting for VimEnter")
            # SafeState acknowledges the return to normal input after has() unwinds.
            # Interrupt handling can discard typeahead already sent to the PTY.
            os.write(fd, b':execute "autocmd SafeState * ++once call writefile([], \'editor-idle\')"'
                         b' | call has("node")\r')
            wait_for(fd, time.monotonic() + 10, lambda _: (tmp / "child-started").exists(),
                     "waiting for the slow node -v child")
            start = time.monotonic()
            deadline = start + BOUND_MS / 1000
            os.write(fd, b"\x03")
            idle = tmp / "editor-idle"
            wait_for(fd, deadline, lambda output: idle.exists() or b"Press ENTER" in output,
                     "has('node') did not return to terminal input after Ctrl-C")
            if not idle.exists():
                os.write(fd, b"\r")
                wait_for(fd, deadline, lambda _: idle.exists(), "waiting for input after hit-enter")
            # SafeState can precede the final typeahead flush. F8 edits the line
            # idempotently, so retrying it cannot mask a blocked loop or change the deadline.
            wait_for(fd, deadline, lambda output: b"__PING__" in output,
                     f"no editable terminal echo within {BOUND_MS} ms of Ctrl-C",
                     probe=b"\x1b[19~")
            assert not (tmp / "child-finished").exists(), "the node -v child completed on its own"
            return (time.monotonic() - start) * 1000
        finally:
            editor.close()


def default_binary() -> Path:
    for candidate in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if candidate.is_file():
            return candidate
    raise SystemExit("blocking_child_interruptible_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()).resolve()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    elapsed = run_case(rvi, runtime)
    note = "no v0.12.6 oracle"
    if ORACLE.is_file() and subprocess.run([str(ORACLE), "--version"], capture_output=True,
                                           text=True).stdout.startswith("NVIM v0.12.6"):
        run_case(ORACLE, None)
        note = "nvim 0.12.6 also under bound"
    print(f"blocking_child_interruptible_parity: ok has-node {elapsed:.0f} ms ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
