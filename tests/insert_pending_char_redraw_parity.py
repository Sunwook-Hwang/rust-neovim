#!/usr/bin/env python3
"""Insert-mode CTRL-V / CTRL-K / CTRL-R typed at human speed insert like nvim 0.12.6 (no crash).

while CTRL-V / CTRL-K waits for its next key, insert mode draws a
'^' / '?' / '"' placeholder at the cursor (edit_putchar) and restores the saved cell after
(edit_unputchar). Both go through grid_line_start(), which takes the window's
GridView (w_grid). The edit side passed w_grid_alloc (the ScreenGrid) instead, so the
grid code read the grid handle as the GridView target pointer (0x2) and aborted.
Only a real pty with a pause after the pending key draws the placeholder; keys that
arrive in one burst skip it. Text is read through --listen with --remote-expr.

Usage: insert_pending_char_redraw_parity.py [rvi-binary]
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
LEFT = b"\x1b[D"
# (name, start text, keys sent one by one with a redraw pause between them)
CASES = [
    ("ctrl-k digraph", "foo", [b"i", b"\x0b", b"a", b":", b"\x1b"]),
    ("ctrl-k special key", "foo", [b"i", b"\x0b", LEFT, b"x", b"\x1b"]),
    ("ctrl-k esc", "foo", [b"i", b"\x0b", b"\x1b", b"\x1b"]),
    ("ctrl-v decimal", "foo", [b"i", b"\x16", b"0", b"6", b"5", b"\x1b"]),
    ("ctrl-v special key", "foo", [b"i", b"\x16", LEFT, b"\x1b"]),
    ("ctrl-v on wide char", "日本", [b"i", b"\x16", b"A", b"\x1b"]),
    ("ctrl-k at eol", "foo", [b"A", b"\x0b", b"e", b"'", b"\x1b"]),
    ("replace ctrl-v", "foo", [b"R", b"\x16", b"u", b"0", b"0", b"e", b"9", b"\x1b"]),
    ("ctrl-r register", "foo", [b"yiw", b"i", b"\x12", b"\"", b"\x1b"]),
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


def run_case(binary: Path, runtime: Path | None, text: str, keys: list[bytes]) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        sock = Path(tmp) / "s"
        path = Path(tmp) / "probe.txt"
        path.write_text(text + "\n")
        env = dict(os.environ, TERM="xterm-256color", XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "--listen", sock, path], env)
        fd = editor.fd
        try:
            if not wait_for(fd, sock, "mode(1)", "n"):
                return "startup timeout"
            for key in keys:
                os.write(fd, key)
                pause(fd, 0.3)
                if editor.proc.poll() is not None:
                    return f"editor died after {key!r}"
            if not wait_for(fd, sock, "mode(1)", "n"):
                return "no return to Normal mode"
            return str(remote(sock, "string(getline(1, '$'))"))
        finally:
            editor.close()


def run(binary: Path, runtime: Path | None) -> list[str]:
    return [f"{name}: {run_case(binary, runtime, text, keys)}" for name, text, keys in CASES]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("insert_pending_char_redraw_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    expected = [
        "ctrl-k digraph: ['äfoo']",
        "ctrl-k special key: ['<Left>xfoo']",
        "ctrl-k esc: ['foo']",
        "ctrl-v decimal: ['Afoo']",
        "ctrl-v special key: ['<Left>foo']",
        "ctrl-v on wide char: ['A日本']",
        "ctrl-k at eol: ['fooé']",
        "replace ctrl-v: ['éoo']",
        "ctrl-r register: ['foofoo']",
    ]
    got = run(rvi, runtime)
    bad = [f"  got  {g}\n  want {w}" for g, w in zip(got, expected) if g != w]
    if bad:
        print("insert_pending_char_redraw_parity: FAIL\n" + "\n".join(bad))
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file() and subprocess.run([str(ORACLE), "--version"], capture_output=True,
                                           text=True).stdout.startswith("NVIM v0.12.6"):
        want = run(ORACLE, None)
        if want != got:
            print(f"insert_pending_char_redraw_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"insert_pending_char_redraw_parity: ok ({len(got)} cases, {note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
