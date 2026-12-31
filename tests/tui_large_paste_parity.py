#!/usr/bin/env python3
"""TUI: a bracketed paste of any size reaches the buffer whole.

What one read gave beyond 4096 bytes was dropped: 10000 pasted bytes became 8186. A terminal gives
short reads, a pipe long ones, so the input comes both ways here: from a pty, and from a pipe to a
`--remote-ui`. nvim 0.12.6 gets the same input.

Usage: tui_large_paste_parity.py [rvi-binary]
"""
from __future__ import annotations

import fcntl
import os
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
SIZES = [1, 4095, 4096, 4097, 8191, 8192, 8193, 10000, 65536, 300000]
START, END = b"\x1b[200~", b"\x1b[201~"
# After a paste its text is in the next file and the buffer is empty again.
AFTER = """lua local paste, n = vim.paste, 0
vim.paste = function(lines, phase)
  local more = paste(lines, phase)
  if phase == -1 or phase == 3 then
    n = n + 1
    vim.cmd(('silent write! out%d.part'):format(n))
    vim.uv.fs_rename(('out%d.part'):format(n), ('out%d'):format(n))
    vim.cmd('silent %delete _')
  end
  return more
end"""


def text(size: int) -> bytes:
    """`size` bytes of numbered lines with characters of one to four bytes, cut at any byte."""
    lines = (f"{i:05d} abc \u00e9 \uac00\ub098 \U0001f600 " + "x" * (i % 90) + "\r" for i in range(size // 24 + 1))
    data = "".join(lines).encode()[: size - 1]
    return data.decode(errors="ignore").encode().ljust(size - 1, b"y") + b"z"


def pastes(binary: Path, way: str) -> dict[int, bytes]:
    with tempfile.TemporaryDirectory(prefix="paste-", dir="/tmp") as tmp:
        env = editor_env(binary, tmp, TERM="xterm-256color", LANG="en_US.UTF-8", LC_ALL="en_US.UTF-8")
        clean = [str(binary), "--clean", "-n", "-i", "NONE", "--cmd", AFTER]
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        started, got = [], {}
        source = None
        done = threading.Event()
        try:
            if way == "pipe":
                sock = f"{tmp}/s"
                started.append(subprocess.Popen([*clean, "--headless", "--listen", sock], env=env, cwd=tmp, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
                wait(lambda: os.path.exists(sock), "the server")
                source, target = os.pipe()
                ui = [str(binary), "--clean", "--server", sock, "--remote-ui"]
            else:
                target, ui = master, clean
            started.append(subprocess.Popen(ui, env=env, cwd=tmp, stdin=slave if source is None else source, stdout=slave, stderr=slave, start_new_session=True))

            def drain() -> None:
                while not done.is_set():
                    if select.select([master], [], [], 0.05)[0]:
                        try:
                            if b"\x1b[c" in os.read(master, 65536):
                                os.write(target, b"\x1b[?62;22c")
                        except OSError:
                            return

            threading.Thread(target=drain, daemon=True).start()
            time.sleep(1)
            for number, size in enumerate(SIZES, 1):
                out = Path(tmp, f"out{number}")
                send(target, START + text(size) + END)
                wait(out.exists, f"{binary}: a paste of {size} bytes, {way}")
                got[size] = out.read_bytes()
        finally:
            done.set()
            for process in reversed(started):
                process.kill()
                process.wait()
            time.sleep(0.1)
            for fd in {master, slave, source, target if way == "pipe" else None} - {None}:
                os.close(fd)
        return got


def send(fd: int, data: bytes) -> None:
    while data:
        data = data[os.write(fd, data):]


def wait(condition, what: str) -> None:
    deadline = time.time() + 40
    while not condition():
        assert time.time() < deadline, f"{what}: not done in 40 s"
        time.sleep(0.02)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    failed = 0
    for way in ("pty", "pipe"):
        nvim = pastes(pinned_nvim(), way)
        rvim = pastes(binary, way)
        for size in SIZES:
            want = text(size).replace(b"\r", b"\n") + b"\n"
            assert nvim[size] == want, f"nvim 0.12.6, {way}, {size} bytes: {len(nvim[size])} written, expected {len(want)}"
            if rvim[size] != want:
                failed += 1
                print(f"FAIL {way}: a paste of {size} bytes: {len(rvim[size])} written, expected {len(want)}")
    if failed:
        sys.exit(f"tui_large_paste_parity: {failed} pastes differ")
    print(f"tui_large_paste_parity: ok ({len(SIZES)} sizes from a pty and from a pipe, as nvim 0.12.6)")


if __name__ == "__main__":
    main()
