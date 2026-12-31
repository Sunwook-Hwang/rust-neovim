#!/usr/bin/env python3
# make-test: skip (run by tests/run_parity_verifiers.py)
"""`autoload/provider/clipboard.vim` with its `v:lua` paths, rvim vs official Neovim.

The provider calls Lua through `v:lua` in two places: the OSC 52 provider
(`v:lua.require'vim.ui.clipboard.osc52'`) and the tmux version check (`v:lua.vim.version`).

1. tmux: `g:clipboard = 'tmux'`, `$TMUX` set, a fake `tmux` on `$PATH`. For tmux 3.4 (copy
   with `-w`) and 3.1 (without): the provider name, the argv the fake tmux receives, the
   copied bytes and the paste result.
2. OSC 52: `g:clipboard = 'osc52'` with the real TUI on a pty: the OSC 52 copy bytes written
   to the terminal, the paste query, and the paste result from a reply this test writes back;
   also a paste reply that is not UTF-8.
3. `v:lua.vim.version.lt` / `parse` called directly (string arguments, lists, dicts,
   `{'strict': ...}`).
"""
# mode: rvim Lua vs official Neovim
from __future__ import annotations

import base64
import fcntl
import json
import os
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
from collections.abc import Callable
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _parity import binaries, isolated_env, report  # noqa: E402

ESC = b"\x1b"

FAKE_TMUX = """#!/bin/sh
printf '%s\\n' "$*" >> "$FAKE_TMUX_DIR/argv.log"
case "$1" in
  -V) echo "tmux $FAKE_TMUX_VERSION" ;;
  load-buffer) cat > "$FAKE_TMUX_DIR/part" && mv "$FAKE_TMUX_DIR/part" "$FAKE_TMUX_DIR/buffer" ;;
  save-buffer) cat "$FAKE_TMUX_DIR/buffer" ;;
esac
"""

TMUX_PROBE = """
call setline(1, ['hello', 'world'])
let s:name = provider#clipboard#Executable()
%yank +
call wait(30000, {-> filereadable($FAKE_TMUX_DIR . '/buffer')})
let s:paste = getreg('+', 1, 1)
call writefile([json_encode({'name': s:name, 'paste': s:paste})], $PROBE_OUT)
qa!
"""


def write_init(sub: Path, clipboard: str) -> Path:
    init = sub / "init.lua"
    init.write_text(f"vim.g.clipboard = {clipboard!r}\n", encoding="utf-8")
    return init


def run_tmux(binary: Path, root: Path, tag: str, version: str) -> dict:
    sub = root / f"tmux_{tag}_{version}"
    bindir = sub / "bin"
    bindir.mkdir(parents=True)
    tmux = bindir / "tmux"
    tmux.write_text(FAKE_TMUX, encoding="utf-8")
    tmux.chmod(0o755)
    probe = sub / "probe.vim"
    probe.write_text(TMUX_PROBE, encoding="utf-8")
    out = sub / "out.json"
    env = isolated_env(sub / "xdg", {
        "PATH": f"{bindir}:{os.environ.get('PATH', '/usr/bin:/bin')}",
        "TMUX": "/tmp/fake-tmux,1,0",
        "FAKE_TMUX_DIR": str(sub),
        "FAKE_TMUX_VERSION": version,
        "PROBE_OUT": str(out),
        "LC_ALL": "C",
    })
    init = write_init(sub, "tmux")
    proc = subprocess.run(
        [str(binary), "--headless", "-u", str(init), "-i", "NONE", "-c", f"source {probe}"],
        cwd=sub,
        env=env,
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    assert proc.returncode == 0 and out.is_file(), (
        f"{binary} tmux {version} failed ({proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
    )
    state = json.loads(out.read_text(encoding="utf-8"))
    state["argv"] = (sub / "argv.log").read_text(encoding="utf-8").splitlines()
    state["buffer"] = (sub / "buffer").read_text(encoding="utf-8")
    return state


class Pty:
    def __init__(self, argv: list[str], env: dict, cwd: Path):
        self.master, slave = os.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        self.proc = subprocess.Popen(
            argv, stdin=slave, stdout=slave, stderr=slave, env=env, cwd=cwd, start_new_session=True
        )
        os.close(slave)
        self.output = b""
        self.status_replies = 0

    def answer_status_queries(self) -> None:
        """Answers each DSR as a terminal does. Without it the editor waits, then shows E1568 at a
        time that depends on the load, and its hit-enter prompt eats a typed command."""
        while self.status_replies < self.output.count(ESC + b"[5n"):
            self.send(ESC + b"[0n")
            self.status_replies += 1

    def read_for(self, seconds: float) -> None:
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            ready, _, _ = select.select([self.master], [], [], 0.05)
            if ready:
                try:
                    self.output += os.read(self.master, 65536)
                    self.answer_status_queries()
                except OSError:
                    return

    def read_until(self, done: Callable[[], bool], seconds: float = 30) -> bool:
        """Reads until `done()`: how long the editor takes depends on the machine's load."""
        deadline = time.monotonic() + seconds
        while not done() and time.monotonic() < deadline:
            self.read_for(0.05)
        return done()

    def send(self, data: bytes) -> None:
        os.write(self.master, data)

    def close(self) -> None:
        try:
            self.proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
        os.close(self.master)


def osc52_sequences(data: bytes) -> list[bytes]:
    seqs = []
    start = data.find(ESC + b"]52;")
    while start != -1:
        end = data.find(ESC + b"\\", start)
        if end == -1:
            break
        seqs.append(data[start : end + 2])
        start = data.find(ESC + b"]52;", end)
    return seqs


def run_osc52(
    binary: Path, root: Path, tag: str, reply: bytes
) -> dict:
    sub = root / f"osc52_{tag}"
    sub.mkdir()
    out = sub / "out.json"
    env = isolated_env(sub / "xdg", {"TERM": "xterm-256color", "LC_ALL": "C"})
    env.pop("TMUX", None)
    init = write_init(sub, "osc52")
    # No statusline or ruler: keeps the pty output to the clipboard traffic.
    ready = sub / "ready"
    argv = [str(binary), "--cmd", "set laststatus=0 noruler",
            "--cmd", f"autocmd UIEnter * call writefile([], '{ready}')", "-u", str(init), "-i", "NONE", "-n"]
    term = Pty(argv, env, sub)
    try:
        term.read_until(ready.is_file)
        term.send(b":call setline(1, ['hello', 'world'])\r")
        term.send(b":%yank +\r")
        query = ESC + b"]52;c;?" + ESC + b"\\"
        copy_seen = term.read_until(
            lambda: ESC + b"]52;c;" + base64.b64encode(b"hello\nworld\n") in term.output
        )
        # One command: nothing is typed while getreg() waits for the reply. json_encode() reports
        # E474 for the binary reply and still returns text, so the error must not stop the rename.
        part = json.dumps(f"{out}.part")
        term.send(
            f":let g:pasted = getreg('+', 1, 1) | silent! call writefile([json_encode("
            f"{{'name': provider#clipboard#Executable(), 'paste': g:pasted}})], {part})"
            f" | silent! call rename({part}, {json.dumps(str(out))})\r".encode()
        )
        query_seen = term.read_until(lambda: query in term.output)
        term.send(ESC + b"]52;c;" + base64.b64encode(reply) + ESC + b"\\")
        term.read_until(out.is_file)
        term.send(b":qa!\r")
        term.read_until(lambda: term.proc.poll() is not None)
    finally:
        term.close()
    assert copy_seen and query_seen and out.is_file(), (
        f"{binary} osc52 run incomplete: copy={copy_seen} query={query_seen} out={out.is_file()}\n"
        f"OUTPUT tail: {term.output[-2000:]!r}"
    )
    text = out.read_text(encoding="utf-8", errors="replace")
    try:
        state = json.loads(text)
    except json.JSONDecodeError:
        # A paste that is not UTF-8 makes json_encode() fail (E474): compare the raw file.
        state = {"raw": text}
    state["osc52"] = [seq.decode() for seq in osc52_sequences(term.output)]
    return state


VERSION_CASES = [
    "lt('0.9.0', '0.10.0')",
    "lt('0.10.0', '0.9.0')",
    "lt([1, 2], '1.2.1')",
    "lt('v1.2.3-rc1', '1.2.3')",
    "lt('tmux 3.3a', [3, 2, 0])",
    "lt({}, [0, 0, 1])",
    "lt({'major': 3, 'minor': 2, 'patch': 0, 'prerelease': 'rc2'}, [3, 2, 0])",
    "parse('1.0')",
    "parse('tmux 3.3a')",
    "parse('v1.2.3-rc1+b.9')",
    "parse('nope')",
    "parse('1.0', {'strict': v:true})",
    "parse('1.2.3', {'strict': v:true})",
    "parse('1.2.3-rc1', {'strict': 1})",
    "parse('1.0', {'strict': v:false})",
]


def run_headless(
    binary: Path, sub: Path, init: Path, probe_lines: list[str]
) -> list:
    probe = sub / "probe.vim"
    out = sub / "out.json"
    probe.write_text(
        "\n".join(["let g:out = []", *probe_lines, "call writefile([json_encode(g:out)], $PROBE_OUT)", "qa!"])
        + "\n",
        encoding="utf-8",
    )
    env = isolated_env(sub / "xdg", {"PROBE_OUT": str(out), "LC_ALL": "C"})
    proc = subprocess.run(
        [str(binary), "--headless", "-u", str(init), "-i", "NONE", "-c", f"source {probe}"],
        cwd=sub,
        env=env,
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    assert proc.returncode == 0 and out.is_file(), (
        f"{sub.name} failed ({proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
    )
    return json.loads(out.read_text(encoding="utf-8"))


def run_version(binary: Path, root: Path, tag: str) -> list:
    sub = root / f"version_{tag}"
    sub.mkdir()
    lines = [f"call add(g:out, v:lua.vim.version.{case})" for case in VERSION_CASES]
    return run_headless(binary, sub, write_init(sub, "tmux"), lines)


def run_all(binary: Path, root: Path, tag: str) -> dict:
    return {
        "tmux_3.4": run_tmux(binary, root, tag, "3.4"),
        "tmux_3.1": run_tmux(binary, root, tag, "3.1"),
        "version": run_version(binary, root, tag),
        "osc52": run_osc52(binary, root, tag, b"from\nterminal"),
        "osc52_binary": run_osc52(binary, root, tag + "_binary", b"\xff\xfe"),
    }


def check(got: dict) -> list[str]:
    bad = []
    for version, copy_argv in (("3.4", "load-buffer -w -"), ("3.1", "load-buffer -")):
        t = got[f"tmux_{version}"]
        if not (t["name"] == "tmux" and copy_argv in t["argv"]):
            bad.append(f"tmux {version} provider/argv: {t}")
        if not (t["buffer"] == "hello\nworld\n" and t["paste"] == ["hello", "world"]):
            bad.append(f"tmux {version} copy/paste: {t}")
    o = got["osc52"]
    copy = "\x1b]52;c;" + base64.b64encode(b"hello\nworld\n").decode() + "\x1b\\"
    if not (o["name"] == "OSC 52" and o["osc52"] == [copy, "\x1b]52;c;?\x1b\\"]):
        bad.append(f"osc52 sequences: {o}")
    if o["paste"] != ["from", "terminal"]:
        bad.append(f"osc52 paste: {o['paste']}")
    return [f"rvim {b}" for b in bad]


def main() -> int:
    name = Path(__file__).stem
    rvim, nvim = binaries(name)
    with tempfile.TemporaryDirectory(prefix="clipboard-parity-") as td:
        root = Path(td).resolve()
        got = run_all(rvim, root, "rvim")
        ref = run_all(nvim, root, "nvim")
    return report(name, got, ref, extra_failures=check(got))


if __name__ == "__main__":
    raise SystemExit(main())
