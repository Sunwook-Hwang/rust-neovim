#!/usr/bin/env python3
"""CTRL-C typed in a real terminal while `:s` runs and at the prompt of its `c` flag.

A long `:s` stops part-way: the changed lines are the first ones, one undo restores all of them and the
editor goes on. What CTRL-C leaves behind at the prompt is compared with nvim 0.12.6.
"""

from __future__ import annotations

import json
import os
import re
import select
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from _pty_process import PtyProcess

ORACLE = pinned_nvim()
LONG = 1_000_000
SLOW = "func Slow()\ncall writefile([], 'go')\nsleep 1m\nreturn 'X'\nendfunc"
# command, number of lines
RUNS = {
    "text": ("%s/a/X/g", LONG),
    "pattern": ("%s/a\\+/X/g", LONG),
    "expression": ("%s/a/\\=Slow()/g", 20_000),
}
PROMPTS = {
    "at once": ["\x03"],
    "after y": ["y", "\x03"],
    "after y n y": ["y", "n", "y", "\x03"],
    "after scrolling": ["\x05", "\x19", "\x03"],
}


class Editor:
    def __init__(self, binary: Path, home: Path):
        self.home = home
        home.mkdir(parents=True)
        (home / ".local/state/nvim").mkdir(parents=True, exist_ok=True)
        env = editor_env(binary, home, TERM="xterm-256color", LC_ALL="en_US.UTF-8")
        self.program = PtyProcess([binary, "--clean", "-n"], env, cwd=home, size=(24, 80))
        self.fd = self.program.fd
        self.source("set noswapfile shortmess+=I")

    def pump(self, seconds: float) -> None:
        end = time.monotonic() + seconds
        while (left := end - time.monotonic()) > 0:
            if select.select([self.fd], [], [], left)[0]:
                try:
                    os.read(self.fd, 65536)
                except OSError:
                    return

    def type(self, keys: str) -> None:
        os.write(self.fd, keys.encode())

    def wait(self, name: str, seconds: float = 60, step: float = 0.002) -> None:
        end = time.monotonic() + seconds
        while not (self.home / name).exists():
            if time.monotonic() > end:
                raise SystemExit(f"FAIL {name} did not appear in {seconds} s")
            self.pump(step)
        (self.home / name).unlink()

    def source(self, script: str) -> None:
        (self.home / "step.vim").write_text(f"{script}\ncall writefile([], 'sourced')\n")
        self.type(":source step.vim\r")
        self.wait("sourced")

    def state(self) -> dict:
        self.source(
            "call writefile([json_encode({'lines': getline(1, 40), 'changed': len(filter(getline(1, '$'), 'v:val =~# \"X\"')),"
            " 'cursor': getcurpos(), 'marks': [getpos(\"'[\"), getpos(\"']\")], 'mode': mode(1), 'seq': undotree().seq_cur,"
            " 'last': get(g:, 'last', -1), 'messages': filter(split(execute('messages'), '\\n'), {_, m -> m !~# '^E1568'})})], 'state')"
        )
        text = (self.home / "state").read_text()
        (self.home / "state").unlink()
        return json.loads(re.sub(r'\d+ seconds? ago', 'ago', text))

    def close(self) -> None:
        self.program.close()


def long_run(binary: Path, home: Path, command: str, count: int) -> str | None:
    """Interrupts `command` on `count` lines. None when it was over before CTRL-C arrived."""
    editor = Editor(binary, home)
    try:
        editor.source(f"{SLOW}\ncall setline(1, repeat(['a b a'], {count}))\nset ul=1000")
        head = "" if "Slow" in command else "call writefile([], 'go') | "
        editor.type(f":{head}{command}\r")
        editor.wait("go")
        editor.pump(0.05)
        editor.type("\x03")
        # The editor throws away what is typed until it has seen the interrupt.
        editor.pump(1.5)
        editor.source("let g:last = line('$') - match(reverse(getline(1, '$')), 'X')")
        stopped = editor.state()
        if stopped["changed"] in (0, count):
            return None
        if stopped["changed"] != stopped["last"]:
            return f"{stopped['changed']} lines changed, the last one is {stopped['last']}"
        editor.type("u")
        undone = editor.state()
        if undone["changed"] or undone["lines"] != ["a b a"] * 40:
            return f"undo left {undone['changed']} changed lines"
        editor.type(":1s/a/X/\r")
        if (after := editor.state())["changed"] != 1:
            return f"the next :s changed {after['changed']} lines"
        return ""
    finally:
        editor.close()


def prompt_run(binary: Path, home: Path, keys: list[str]) -> list[dict]:
    editor = Editor(binary, home)
    try:
        editor.source("call setline(1, repeat(['a b a', 'none', 'aa'], 5))")
        editor.type(":%s/a/X/gc\r")
        editor.pump(0.5)
        for key in keys:
            editor.type(key)
            editor.pump(0.4)
        stopped = editor.state()
        editor.type("u")
        return [stopped, editor.state()]
    finally:
        editor.close()


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} BINARY")
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="subst-int-") as directory:
        tmp = Path(directory).resolve()
        for name, (command, count) in RUNS.items():
            results = (long_run(binary, tmp / f"{name}{n}", command, count) for n in range(4))
            problem = next((r for r in results if r is not None), "CTRL-C never arrived in time")
            if problem:
                raise SystemExit(f"FAIL {name}: {problem}")
        if ORACLE.is_file():
            for n, (name, keys) in enumerate(PROMPTS.items()):
                want = prompt_run(ORACLE.resolve(), tmp / f"nvim{n}", keys)
                got = prompt_run(binary, tmp / f"rvim{n}", keys)
                if want != got:
                    raise SystemExit(f"FAIL {name}\n  nvim {json.dumps(want)}\n  rvim {json.dumps(got)}")
    print(f"PASS substitute_interrupt_pty ({len(RUNS)} long runs, {len(PROMPTS)} prompts)")


if __name__ == "__main__":
    main()
