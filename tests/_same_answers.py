"""Runs one Vim script in rvim and in the nvim 0.12.6 oracle and compares the lines it leaves in g:o."""
# make-test: skip import-only helper exercised by the parity tests

from __future__ import annotations

import json
import re
import resource
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, oracle_path

# An editor that needs more memory than this has gone wrong and would take the machine with it.
MOST_MEMORY = 1 << 30
ROOT = Path(__file__).resolve().parents[1]
DEFAULT = ROOT / "build/reovim/bin/nvim"


def _end_with_the_editor() -> None:
    """A signal that ends this script becomes an exception, so that `_watched()` ends its editor first."""
    for number in (signal.SIGTERM, signal.SIGALRM, signal.SIGHUP):
        if signal.getsignal(number) == signal.SIG_DFL:
            signal.signal(number, lambda number, _: sys.exit(128 + number))


def _watched(command: list[str], seconds: float, **options) -> tuple[int, bytes]:
    """Runs an editor: its exit status and what it said. One that grows or does not end is ended here, which is an
    error whichever editor it is."""
    _end_with_the_editor()
    # The system ends an editor that is still busy long after this script was killed.
    most = int(seconds) + 10
    options["preexec_fn"] = lambda: resource.setrlimit(resource.RLIMIT_CPU, (most, most))
    with tempfile.TemporaryFile() as said, subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=said, **options) as editor:
        end = time.monotonic() + seconds
        try:
            while True:
                try:
                    status = editor.wait(0.2)
                    break
                except subprocess.TimeoutExpired:
                    shown = subprocess.run(["ps", "-o", "rss=", "-p", str(editor.pid)], capture_output=True, text=True, check=False)
                memory = int(shown.stdout.strip() or 0) * 1024
                if memory > MOST_MEMORY or time.monotonic() > end:
                    raise RuntimeError(f"{command[0]} was ended: {memory >> 20} MB, limit {seconds} s")
        finally:
            # Whatever ends this function, the editor does not outlive it.
            if editor.poll() is None:
                editor.kill()
                editor.wait()
        said.seek(0)
        return status, said.read()


def _answers(binary: str | Path, script: str, runs: int, seconds: float = 300, extra: dict[str, str] | None = None,
             loud: bool = False) -> list[str]:
    lines: list[str] = []
    binary = Path(binary).resolve()  # the editor starts in another directory
    for run in range(runs):
        with tempfile.TemporaryDirectory(prefix="same-answers-") as temporary:
            work = Path(temporary).resolve()
            (work / "home").mkdir()
            source = f"set nomore encoding=utf-8\nlet g:o = []\n{script}\ncall writefile(g:o, 'out')\nqa!\n"
            (work / "s.vim").write_bytes(source.encode("utf-8", "surrogateescape"))
            env = editor_env(binary, work / "home", LANG="en_US.UTF-8", LC_ALL="en_US.UTF-8", **(extra or {}))
            command = [str(binary), "--clean", "-n", "--headless", "-S", "s.vim"]
            status, stderr = _watched(command, seconds, cwd=work, env=env)
            if not loud and b"Error in command line" in stderr:
                raise RuntimeError(f"the script fails in {binary}: {stderr.decode(errors='replace')[:600]}")
            out = work / "out"
            text = out.read_bytes().decode("utf-8", "backslashreplace") if out.exists() else ""
            said = stderr.decode("utf-8", "backslashreplace").replace(str(work), "$WORK")
            said = re.sub("0x[0-9a-f]+", "ADDRESS", said)  # of a C function in a traceback
            # Whether a command like `true` ends before its input is written is a race, in nvim too.
            said = re.sub("(?m)^E5677: Error writing input to shell-command: EPIPE\\n?", "", said).rstrip("\n")
            answers = text.replace(str(work), "$WORK").splitlines()
            lines += [f"run {run}: exit {status}, said {said!r}", *answers]
    return lines


def compare(argv: list[str], script: str, runs: int = 1, seconds: float = 300, extra: dict[str, str] | None = None,
            loud: bool = False) -> int:
    """The exit status of a test: 0 when both editors give the same lines in every one of `runs`.

    `extra` is what the environment of rvim has besides. A script that is `loud` gives error messages and goes on:
    these are compared too.
    """
    oracle = oracle_path()
    if oracle is None:
        print("SKIP: nvim 0.12.6 is not available")
        return 0
    binary = Path(argv[1] if len(argv) > 1 else DEFAULT).resolve()
    expected, actual = _answers(oracle, script, runs, seconds, loud=loud), _answers(binary, script, runs, seconds, extra, loud)
    wrong = [pair for pair in zip(expected, actual) if pair[0] != pair[1]]
    for nvim, rvim in wrong[:8]:
        print(f"  nvim: {nvim[:400]}\n  rvim: {rvim[:400]}")
    if wrong or len(expected) != len(actual):
        print(f"FAIL: {len(wrong)} of {len(expected)} answers differ, {len(actual)} answers")
        return 1
    print(f"ok: {len(expected)} answers")
    return 0


def compare_in_slots(argv: list[str], script: str, least: int) -> int:
    """`compare()`, and rvim ran at least `least` calls of user functions with their locals in slots."""
    with tempfile.TemporaryDirectory(prefix="same-answers-") as temporary:
        counters = Path(temporary) / "calls"
        status = compare(argv, script, extra={"RVI_USERFUNC_STATS_PATH": str(counters)})
        if status or not counters.exists() and oracle_path() is None:
            return status
        calls = json.loads(counters.read_text())["slot_calls"]
    print(f"{calls} calls in slots")
    if calls < least:
        print(f"FAIL: {calls} calls in slots, not {least}: the test does not test what it is for")
        return 1
    return 0
