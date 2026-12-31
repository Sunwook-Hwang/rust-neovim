#!/usr/bin/env python3
"""TextChangedT fires in Terminal mode when the terminal buffer changes, like nvim 0.12.6.

terminal_check() compares b_last_changedtick_i with the buffer's
changedtick and fires TextChangedT when they differ. rvi's mode host reads the tick as
an i64 at offsetof(buf_T, changedtick_di.di_tv) (BUFFER_TICK_VALUE = 216), which is the
typval header (v_type/v_lock), not vval.v_number (224). The value never changes, the
comparison is always equal, and TextChangedT never fires. Leaving Terminal mode also
wrote that header into b_last_changedtick, so a spurious TextChanged fired right after
TermLeave although nothing changed.

Each case opens `:terminal cat`, enters Terminal mode and types at human speed; the
echoed text changes the buffer, so TextChangedT must fire at least once, and leaving
with CTRL-\\ CTRL-N must not fire TextChanged.
Usage: terminal_textchangedt_parity.py [rvi-binary]
"""
from __future__ import annotations
from _pty_process import PtyProcess

import os
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
CLIENT = ORACLE if ORACLE.is_file() else Path("nvim")
SETUP = r"""
let g:n = 0
let g:after_leave = -1
autocmd TextChangedT * let g:n += 1
autocmd TermLeave * let g:after_leave = 0
autocmd TextChanged * if g:after_leave >= 0 | let g:after_leave += 1 | endif
"""
FIRED = "g:n > 0 ? 'fired' : 'never fired'"
QUIET = "g:after_leave == 0 ? 'quiet' : 'TextChanged x' .. g:after_leave"
# (name, startup keys, keys typed one by one inside Terminal mode, expression, nvim result)
CASES = [
    ("typed chars echo", [b":terminal cat\r", b"i"], [b"a", b"b", b"c"], FIRED, "fired"),
    ("typed line", [b":terminal cat\r", b"i"], [b"h", b"i", b"\r"], FIRED, "fired"),
    ("startinsert from TermOpen", [b":autocmd TermOpen * startinsert\r", b":terminal cat\r"],
     [b"x", b"y"], FIRED, "fired"),
    ("no TextChanged after TermLeave", [b":terminal cat\r", b"i"],
     [b"a", b"\x1c\x0e"], QUIET, "quiet"),
]


def drain(fd: int) -> None:
    while select.select([fd], [], [], 0)[0]:
        try:
            if not os.read(fd, 65536):
                return
        except OSError:
            return


def pause(fd: int, secs: float) -> None:
    end = time.time() + secs
    while time.time() < end:
        drain(fd)
        time.sleep(0.02)


def remote(sock: Path, expr: str) -> str | None:
    try:
        proc = subprocess.run([str(CLIENT), "--server", str(sock), "--remote-expr", expr],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True,
                              timeout=10)
    except subprocess.TimeoutExpired:
        return None
    return proc.stdout.strip() if proc.returncode == 0 else None


def wait_for(fd: int, sock: Path, expr: str, want: str) -> bool:
    deadline = time.time() + 10
    while time.time() < deadline:
        drain(fd)
        if sock.exists() and remote(sock, expr) == want:
            return True
        time.sleep(0.05)
    return False


def run_case(binary: Path, runtime: Path | None, start: list[bytes], typed: list[bytes],
             expr: str) -> str:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        sock = Path(tmp) / "s"
        setup = Path(tmp) / "setup.vim"
        setup.write_text(SETUP)
        env = dict(os.environ, TERM="xterm-256color", XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "--listen", sock, "-S", setup], env)
        fd = editor.fd
        try:
            if not wait_for(fd, sock, "mode(1)", "n"):
                return "startup timeout"
            for key in start:
                os.write(fd, key)
                pause(fd, 0.5)
            if not wait_for(fd, sock, "mode(1)", "t"):
                return "never reached Terminal mode"
            for key in typed:
                os.write(fd, key)
                pause(fd, 0.15)
            pause(fd, 0.8)
            got = remote(sock, expr)
            return got if got is not None else "no answer"
        finally:
            editor.close()


def run(binary: Path, runtime: Path | None) -> list[str]:
    return [f"{name}: {run_case(binary, runtime, start, typed, expr)}"
            for name, start, typed, expr, _ in CASES]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("terminal_textchangedt_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    expected = [f"{name}: {want}" for name, _, _, _, want in CASES]
    got = run(rvi, runtime)
    bad = [f"  got  {g}\n  want {w}" for g, w in zip(got, expected) if g != w]
    if bad:
        print("terminal_textchangedt_parity: FAIL\n" + "\n".join(bad))
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file() and subprocess.run([str(ORACLE), "--version"], capture_output=True,
                                           text=True).stdout.startswith("NVIM v0.12.6"):
        want = run(ORACLE, None)
        if want != got:
            print(f"terminal_textchangedt_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"terminal_textchangedt_parity: ok ({len(got)} cases, {note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
