#!/usr/bin/env python3
"""A typed key that is a prefix of a longer mapping times out like nvim 0.12.6.

the main state loop asks vpeekc() whether a key is ready. When the
typed key only partially matches a mapping ("a" with "ab" mapped, "g" with the
default gc/grn maps, "<C-W>" with "<C-W>d"), vpeekc() moves it into the typeahead
buffer and returns NUL, and nvim then sees typebuf.tb_len > 0 and calls vgetc(),
which waits 'timeoutlen', shows the partial keys with 'showcmd', and runs the
shorter mapping on timeout. rvi read typebuf.tb_len into a snapshot *before*
vpeekc(), saw 0, and blocked for the next key: the shorter mapping never ran and
'showcmd' stayed empty until another key arrived.

Each case arms a timer and types the keys one at a time; the timer records the
state from inside the editor (a --remote-expr poll is itself an event that would
wake the loop). Usage: mapping_prefix_timeout_parity.py [rvi-binary]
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
set timeoutlen=200 showcmd
let g:x = 'none'
nnoremap a <Cmd>let g:x = 'A'<CR>
nnoremap ab <Cmd>let g:x = 'AB'<CR>
xnoremap a <Cmd>let g:x = 'vA'<CR>
xnoremap ab <Cmd>let g:x = 'vAB'<CR>
inoremap ab XY
cnoremap ab XY
func Arm(expr) abort
  call timer_start(900, {-> writefile([eval(a:expr)], g:RES)})
endfunc
"""
# (name, keys typed one by one, expression the timer records 900 ms after arming)
CASES = [
    ("normal map prefix runs shorter map", [b"a"], "g:x"),
    ("visual map prefix runs shorter map", [b"v", b"a"], "g:x"),
    ("insert map prefix inserts the key", [b"i", b"a"], "getline(1)"),
    ("cmdline map prefix inserts the key", [b":", b"a"], "getcmdline()"),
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


def run_case(binary: Path, runtime: Path | None, keys: list[bytes], expr: str) -> str:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        sock = Path(tmp) / "s"
        res = Path(tmp) / "res"
        setup = Path(tmp) / "setup.vim"
        setup.write_text(SETUP + f"let g:RES = '{res}'\n")
        path = Path(tmp) / "probe.txt"
        path.write_text("foo\n")
        env = dict(os.environ, TERM="xterm-256color", XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "--listen", sock, "-S", setup, path], env)
        fd = editor.fd
        try:
            if not wait_for(fd, sock, "mode(1)", "n"):
                return "startup timeout"
            os.write(fd, f":call Arm(\"{expr}\")\r".encode())
            pause(fd, 0.2)
            for key in keys:
                os.write(fd, key)
                pause(fd, 0.05)
            deadline = time.time() + 30
            while not res.exists() and editor.proc.poll() is None and time.time() < deadline:
                pause(fd, 0.1)
            pause(fd, 0.1)
            if editor.proc.poll() is not None:
                return "editor died"
            return res.read_text().strip() if res.exists() else "timer never ran"
        finally:
            editor.close()


def run(binary: Path, runtime: Path | None) -> list[str]:
    return [f"{name}: {run_case(binary, runtime, keys, expr)!r}" for name, keys, expr in CASES]


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("mapping_prefix_timeout_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    expected = [
        "normal map prefix runs shorter map: 'A'",
        "visual map prefix runs shorter map: 'vA'",
        "insert map prefix inserts the key: 'afoo'",
        "cmdline map prefix inserts the key: 'a'",
    ]
    got = run(rvi, runtime)
    bad = [f"  got  {g}\n  want {w}" for g, w in zip(got, expected) if g != w]
    if bad:
        print("mapping_prefix_timeout_parity: FAIL\n" + "\n".join(bad))
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file() and subprocess.run([str(ORACLE), "--version"], capture_output=True,
                                           text=True).stdout.startswith("NVIM v0.12.6"):
        want = run(ORACLE, None)
        if want != got:
            print(f"mapping_prefix_timeout_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"mapping_prefix_timeout_parity: ok ({len(got)} cases, {note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
