#!/usr/bin/env python3
"""No test sends a signal to more than the one process it means, and none runs on as a copy of itself.

kill(-1) reaches every process of the user and kill(0) the whole process group. On 2026-12-24 a sweep that
called every builtin function with -1 ran debugbreak(-1), which is kill(-1, SIGINT), and ended the login
session twice. On 2026-12-26 a test forked, its exec failed, and the copies of the test forked on until the
machine had no pty left. These rules keep both out of tests/ and scripts/:
1. uv.kill and debugbreak name their process: the first argument says "pid" or "child". A number, a loop
   variable or a table entry is refused.
2. Python signals a child through its Popen handle (kill, terminate, send_signal), which knows when the
   child was reaped and its number is free for another process. os.kill takes os.getpid() only; os.killpg
   is refused.
3. A sweep over all functions (of Vim script, vim.fn or vim.uv) names debugbreak or kill, to skip it.
4. `pid = os.fork()` or `pid, fd = pty.fork()` is followed at once by `if pid == 0: try: ... finally:
   os._exit(...)`, so the child cannot run the test's code. pty.spawn has no such end and is refused.
   tests/_pty_process.py needs no fork: use it to run a program in a terminal.
At run time tests/_editor_env.py refuses os.kill and os.killpg for a target of 1 or less.
"""
from __future__ import annotations

import ast
import os
import re
import signal
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _editor_env  # noqa: E402,F401  (installs the run-time guard)

ROOT = Path(__file__).resolve().parents[1]
ARGUMENT = r"\(\s*((?:[^(),]|\([^()]*\))*)"
SIGNAL_CALL = re.compile(r"\b(debugbreak|(?:uv|loop)\.kill)\s*" + ARGUMENT)
# Matched in the text, so that Python code held in a string counts too.
NUMBER_SIGNALLED = re.compile(r"\bos\.kill(?:pg\s*\(|\s*\((?!\s*os\.getpid\(\)\s*,))[^\n]*")
FORK = re.compile(r"\b(?:os|pty)\.(?:fork|forkpty)\s*\(")
HIDDEN = re.compile(r"\bpty\.spawn\s*\(|^\s*from (?:os|pty) import [^\n]*\b(?:fork|forkpty|spawn|kill|killpg)\b", re.MULTILINE)
ONE_PROCESS = re.compile(r"pid|child", re.IGNORECASE)
SWEEPS = {
    re.compile(r"getcompletion\(\s*(['\"])\1\s*,\s*['\"]function['\"]"): "debugbreak",
    re.compile(r"\b(?:pairs|tbl_keys)\(\s*vim\.fn\s*\)"): "debugbreak",
    re.compile(r"\b(?:pairs|tbl_keys)\(\s*vim\.(?:uv|loop)\s*\)"): "kill",
}


def ends_in_exit(child: ast.stmt | None, pid: str) -> bool:
    """Whether `child` is `if <pid> == 0:` around one `try: ... finally: os._exit(...)` and nothing else."""
    return (
        isinstance(child, ast.If) and ast.unparse(child.test) == f"{pid} == 0"
        and len(child.body) == 1 and isinstance(child.body[0], ast.Try)
        and ast.unparse(child.body[0].finalbody[0] if child.body[0].finalbody else child).startswith("os._exit(")
    )


def safe_forks(source: str) -> int:
    """How many forks of a Python file have a child that always ends in os._exit."""
    try:
        tree = ast.parse(source)
    except SyntaxError:
        return 0
    count = 0
    for node in ast.walk(tree):
        for block in (getattr(node, name, None) for name in ("body", "orelse", "finalbody")):
            if not isinstance(block, list):
                continue
            for fork, child in zip(block, [*block[1:], None]):
                if isinstance(fork, ast.Assign) and FORK.match(ast.unparse(fork.value)):
                    target = fork.targets[0]
                    first = target.elts[0] if isinstance(target, ast.Tuple) else target
                    count += ends_in_exit(child, ast.unparse(first))
    return count


def problems_in(source: str) -> list[str]:
    found = [
        f"{call[0].strip()}...: the target does not name one process"
        for call in SIGNAL_CALL.finditer(source)
        if not ONE_PROCESS.search(call[2])
    ]
    found += [f"{call[0].strip()}: signals a process number, not a Popen handle" for call in NUMBER_SIGNALLED.finditer(source)]
    found += [f"{use[0].strip()}: hides a fork or a signal" for use in HIDDEN.finditer(source)]
    if (forks := len(FORK.findall(source))) and (unsafe := forks - safe_forks(source)):
        found.append(f"{unsafe} forks whose child can run on in the test's code; use _pty_process.PtyProcess")
    found += [
        f"calls all functions ({sweep.search(source)[0]}) and does not skip {name}"
        for sweep, name in SWEEPS.items()
        if sweep.search(source) and not re.search(rf"\b{name}\b", source)
    ]
    return found


def self_test() -> list[str]:
    refused = [
        "os.kill(-1, 2)", "os.kill(0, 9)", "os.killpg(1, 9)", "vim.uv.kill(-1, 'sigint')", "vim.uv.kill(v, 9)",
        "call debugbreak(-1)", "vim.fn.debugbreak(values[i])", "for f in getcompletion('', 'function')",
        "for name in pairs(vim.uv) do", "vim.tbl_keys(vim.fn)",
        "os.kill(pid, 9)", "os.kill(proc.pid, 9)", "os.kill(int(pid_text), 0)", "os.killpg(proc.pid, 9)",
        "os.killpg(os.getpid(), 9)", "from os import kill, path", "pty.spawn(['x'])", "from pty import fork",
        "pid = os.fork()", "pid, fd = pty.fork()\nif pid == 0:\n    os.execve(a, b, c)",
        "pid, fd = pty.fork()\nif pid == 0:\n    os.execve(a, b, c)\n    os._exit(127)",
        "pid, fd = pty.fork()\nif pid == 0:\n    os.chdir(d)\n    try:\n        os.execve(a, b, c)\n    finally:\n        os._exit(127)",
        "pid = os.fork()\nif pid == 0:\n    try:\n        os.execv(a, b)\n    except OSError:\n        os._exit(127)",
        "pid = os.fork()\nif pid == 0:\n    try:\n        os.execv(a, b)\n    finally:\n        if x:\n            os._exit(127)",
        "pid = os.fork()\nprint(pid)\nif pid == 0:\n    try:\n        os.execv(a, b)\n    finally:\n        os._exit(127)",
    ]
    accepted = [
        "os.kill(os.getpid(), 9)", "proc.kill()", "proc.send_signal(2)", "vim.uv.kill(vim.fn.getpid(), 9)",
        "pid, fd = pty.fork()\nif pid == 0:\n    try:\n        os.execve(a, b, c)\n    finally:\n        os._exit(127)",
        "def f():\n    self.pid = os.fork()\n    if self.pid == 0:\n        try:\n            os.execv(a, b)\n        finally:\n            os._exit(1)",
        "from os import path", "getcompletion('Fuzzy', 'function')", "skip debugbreak; getcompletion('', 'function')",
        "kill = 1; pairs(vim.uv)",
    ]
    wrong = [f"accepted: {s}" for s in refused if not problems_in(s)] + [f"refused: {s}" for s in accepted if problems_in(s)]
    # Signal 0 only asks whether the target exists, so a missing guard harms nobody here.
    for send, target in (os.kill, -1), (os.kill, 0), (os.kill, 1), (os.kill, -os.getpid()), (os.killpg, 0), (os.killpg, 1):
        try:
            send(target, 0)
            wrong.append(f"_editor_env let {send.__name__}({target}) through")
        except ValueError:
            pass
        except OSError as error:
            wrong.append(f"_editor_env let {send.__name__}({target}) through: {error}")
    os.kill(os.getpid(), signal.Signals(signal.SIGCONT))
    return wrong


def main() -> int:
    problems = [f"self-test: {p}" for p in self_test()]
    files = [p for folder in ("tests", "scripts") for p in sorted((ROOT / folder).rglob("*")) if p.suffix in {".py", ".lua", ".vim", ".sh"}]
    for path in files:
        if path != Path(__file__).resolve():
            source = path.read_text(encoding="utf-8", errors="replace")
            problems += [f"{path.relative_to(ROOT)}: {p}" for p in problems_in(source)]
    for problem in problems:
        print("FAIL:", problem)
    if not problems:
        print(f"signal targets: {len(files)} files signal only the one process they mean and leave no copy of a test running")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
