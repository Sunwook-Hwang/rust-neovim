#!/usr/bin/env python3
"""A key sequence that was cut gives the keys that nvim 0.12.6 makes of it, and the keys after it arrive (#765).

A CSI sequence can lose bytes on a slow line, or another one can come in its middle. rvim called a parameter
with a byte that is no digit an error, and nothing took an error out of the buffer: no key arrived any more,
CTRL-C neither.
"""

import fcntl
import os
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

FINALS = "ABCDEFHPQRSZ~uMmy"
CUTS = [b"\x03", b"\x1b", b"\x1b[", b"\x1bP", b"\x1b]", b"a\x18", b"\x00", b"\xc3"]
CASES = [
    b"\x1b[97;5" + cut + final.encode() for final in FINALS for cut in (b"\x03", b"\x1b", b"\x18", b"\x01")
] + [b"\x1b[1;5:" + cut + b"A" for cut in CUTS]
CASES += [b"\x1b[" + start + cut for start in (b"1;", b"<0;1", b"<0;1;1", b"27;5;", b"?2026;", b"?62") for cut in CUTS]
CASES += [
    b"\x1b[<0;1\x1bP1$r0m\x1b\\", b"\x1b[<0;1;\x03M", b"\x1b[<0;1\x1b[<0;1;1M", b"\x1b[M\x1b[A", b"\x1b[M!",
    b"\x1b[?2026;1\x03$y", b"\x1b[?1;\x03R", b"\x1b[3\x03;5~", b"\x1b[27;5\x03;97~", b"\x1bOP\x1bO\x03", b"\x1bO\x1b[A",
    b"\x1bP1$r\x03", b"\x1b]11;rgb:\x03", b"\x1b_G\x03", b"\x9b97;5\x03u", b"\x8f\x03", b"\x1b[99999999999;5u", b"\x1b[:::u",
]  # fmt: skip
# nvim reads in front of a table for a key below 0: only that the next keys arrive.
UNDEFINED = [b"\x1b[0\x03u", b"\x1b[9\x03u", b"\x1b[3\x01;5u"]
# And far behind another table for a final byte P after `<`.
UNDEFINED += [case for case in CASES if case.startswith(b"\x1b[<0;1") and b"\x1bP" in case]
CASES = [case for case in CASES if case not in UNDEFINED]

LISTEN = r"""
local file = io.open(vim.env.OUT, 'w')
file:setvbuf('no')
vim.on_key(function(_, typed)
  if typed == '\4' then vim.cmd('qa!') end
  file:write(vim.fn.keytrans(typed), typed == '|' and '\n' or ' ')
  return ''
end)
"""


def run(binary: str, cases: list[bytes]) -> list[str]:
    """The keys of each case, up to the "|" that is typed after it."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "listen.lua").write_text(LISTEN)
        out = home / "out"
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        editor = subprocess.Popen(
            [binary, "--clean", "-n", "-i", "NONE", "-S", "listen.lua"], cwd=home,
            env=editor_env(binary, home, OUT=str(out), TERM="xterm-256color"),
            stdin=slave, stdout=slave, stderr=slave, start_new_session=True,
        )  # fmt: skip
        os.close(slave)

        def drain(seconds: float, done=lambda: False) -> None:
            end = time.monotonic() + seconds
            while time.monotonic() < end and not done():
                if select.select([master], [], [], 0.01)[0]:
                    try:
                        os.read(master, 65536)
                    except OSError:
                        return

        def rows() -> list[str]:
            return out.read_text(errors="replace").split("\n") if out.exists() else []

        try:
            drain(10, out.exists)
            drain(0.5)
            for number, case in enumerate(cases):
                os.write(master, case)
                drain(0.15)  # 'ttimeoutlen' is 50
                # An OSC, a DCS or an APC that has no end takes what follows.
                os.write(master, b"\x07" if case[1:2] in b"P]_" else b"")
                drain(0.05)
                for _ in range(3):
                    os.write(master, b"|")
                    drain(3, lambda n=number: len(rows()) > n + 1)
                    if len(rows()) > number + 1:
                        break
                if len(rows()) != number + 2:
                    return [*rows()[: number + 1], "no key arrives any more"]
            return rows()[: len(cases)]
        finally:
            editor.kill()
            editor.wait()
            os.close(master)


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    parts = [CASES[n::6] for n in range(6)]
    with ThreadPoolExecutor(6) as pool:
        got = list(pool.map(lambda part: run(rvim, part), parts))
        want = list(pool.map(lambda part: run(str(oracle_path()), part), parts))
        undefined = [run(rvim, UNDEFINED)]
    failures = 0
    for part, ours, theirs in zip(parts, got, want):
        assert len(theirs) == len(part), theirs[-1]
        for case, our, their in zip(part, ours, theirs):
            if our != their:
                failures += 1
                print(f"FAIL {case!r}\n  rvim {our}\n  nvim {their}")
    if len(undefined[0]) != len(UNDEFINED):
        failures += 1
        print("FAIL", undefined[0])
    print(f"tui_cut_key_sequence_parity: in {len(UNDEFINED)} cases only the next keys of rvim are checked: nvim reads outside of a table")
    print(f"cut key sequences: {len(CASES) + len(UNDEFINED)} cases, {failures} failures")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
