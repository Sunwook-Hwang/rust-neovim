"""One program in a terminal of its own, held by a handle from its start to its end.

A child made by a plain fork is a copy of the whole test. When its `exec` fails (the editor was deleted or
replaced) the exception runs on in the copy: a copy of a thread-pool worker then takes the next case from
its copy of the queue and forks again, so every copy makes more copies until the machine has no pty left.
On 2026-12-26 that left 482 processes. Here `subprocess.Popen` starts the program: a failed start is an
exception in the test, the child never runs the test's code. Nothing is signalled but the held handle.

The first start checks that enough ptys are free and sets a hard deadline for the whole test.
"""
# make-test: skip import-only helper exercised by the pty tests

from __future__ import annotations

import fcntl
import glob
import os
import pty
import struct
import subprocess
import sys
import termios
import threading
from collections.abc import Mapping, Sequence
from pathlib import Path

__all__ = ["PtyProcess", "whole_test_deadline"]
FREE_PTYS = 40
DEADLINE = 1200.0  # seconds, for a whole test that names no deadline of its own

_lock = threading.Lock()
_live: set[PtyProcess] = set()
_timer: threading.Timer | None = None


def _pty_use() -> tuple[int, int]:
    """How many ptys are in use, and how many the system allows."""
    if sys.platform == "darwin":
        limit = subprocess.run(["/usr/sbin/sysctl", "-n", "kern.tty.ptmx_max"], capture_output=True, text=True, check=True)
        return len(glob.glob("/dev/ttys[0-9][0-9][0-9]")), int(limit.stdout)
    kernel = Path("/proc/sys/kernel/pty")
    return int((kernel / "nr").read_text()), int((kernel / "max").read_text())


def _expire(seconds: float) -> None:
    _lock.acquire(timeout=5)  # never released: no program starts any more
    held = list(_live)
    for program in held:
        program.proc.kill()
    print(f"FAIL: the test did not end in {seconds:.0f} s; stopped with {len(held)} programs running", file=sys.stderr, flush=True)
    os._exit(1)


def whole_test_deadline(seconds: float) -> None:
    """End the test and every program it holds after `seconds`, whatever its threads are doing."""
    global _timer
    if _timer:
        _timer.cancel()
    _timer = threading.Timer(seconds, _expire, [seconds])
    _timer.daemon = True
    _timer.start()


def _before_first_start() -> None:
    used, limit = _pty_use()
    if limit - used < FREE_PTYS:
        raise SystemExit(f"FAIL: {used} of {limit} ptys are in use; this test needs {FREE_PTYS} free ones. Look for leaked processes.")
    if not _timer:
        whole_test_deadline(DEADLINE)


def _own_terminal() -> None:
    """In the child, between setsid and exec: Popen ends the child when this fails."""
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)


class PtyProcess:
    """`argv` with a new terminal as its controlling terminal, stdin, stdout and stderr.

    `fd` is the terminal's other side, `proc` the Popen handle. `close()` (or leaving the `with` block)
    kills the program, frees the pty and reaps the program; it may be called again.
    """

    _started = False

    def __init__(self, argv: Sequence[str | Path], env: Mapping[str, str], cwd: str | Path | None = None,
                 size: tuple[int, int] | None = None) -> None:
        with _lock:
            if not PtyProcess._started:
                _before_first_start()
                PtyProcess._started = True
            self.fd, terminal = pty.openpty()
            try:
                if size:
                    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", *size, 0, 0))
                self.proc = subprocess.Popen([str(a) for a in argv], env=env, cwd=cwd, stdin=terminal, stdout=terminal,
                                             stderr=terminal, start_new_session=True, preexec_fn=_own_terminal)
            except BaseException:
                os.close(self.fd)
                raise
            finally:
                os.close(terminal)
            _live.add(self)

    def close(self) -> None:
        with _lock:
            if self not in _live:
                return
            _live.remove(self)
        self.proc.kill()
        os.close(self.fd)  # before the wait: an exiting program may wait for its output to be read
        self.proc.wait(timeout=30)

    def __enter__(self) -> PtyProcess:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()
