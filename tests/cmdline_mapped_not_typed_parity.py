#!/usr/bin/env python3
"""A command line run by a mapping is not "typed": `@:` and `:` history keep the user's command.

after `%` (matchit maps it to `:<C-U>call matchit#Match_wrapper(...)<CR>`),
`@:` repeated the mapping instead of the user's last typed Ex command, and the mapped
line was added to `:` history. getcmdline treats a line as typed when the typeahead is
empty before a key; rvi read the typeahead length from the wrong address, so it always
saw 0. The editor runs in a real pty (scripted `normal!` does not take this path); state
is read through --listen with --remote-expr and must match nvim 0.12.6.

Usage: cmdline_mapped_not_typed_parity.py [rvi-binary]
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
PROBE = "[@:, histget(':', -1), get(g:, 'mapped', 0), line('.') . ':' . col('.')]"
# (keys, expression that must become 1 before the next step)
STEPS = [
    (b":let g:typed = 1\r", "get(g:, 'typed', 0)"),
    (b"Q", "get(g:, 'mapped', 0)"),
    (b"%", "col('.') == 3"),
]


def drain(fd: int) -> None:
    while select.select([fd], [], [], 0)[0]:
        try:
            if not os.read(fd, 65536):
                return
        except OSError:
            return


def remote(sock: Path, expr: str) -> str | None:
    proc = subprocess.run([str(CLIENT), "--server", str(sock), "--remote-expr", expr],
                          stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10)
    return proc.stdout.strip() if proc.returncode == 0 else None


def wait_for(fd: int, sock: Path, expr: str, want: str) -> bool:
    deadline = time.time() + 10
    while time.time() < deadline:
        drain(fd)
        if sock.exists() and remote(sock, expr) == want:
            return True
        time.sleep(0.05)
    return False


def run(binary: Path, runtime: Path | None) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        sock = Path(tmp) / "s"
        text = Path(tmp) / "probe.txt"
        text.write_text("(x)\n")
        env = dict(os.environ, TERM="xterm-256color", XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        env.pop("NVIM", None)
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "--listen", sock,
                             "--cmd", "nnoremap <silent> Q :let g:mapped = 1<CR>", text], env)
        fd = editor.fd
        try:
            if not wait_for(fd, sock, "mode(1)", "n"):
                return "startup timeout"
            for keys, ready in STEPS:
                os.write(fd, keys)
                if not wait_for(fd, sock, ready, "1"):
                    return f"timeout after {keys!r}"
            return str(remote(sock, f"string({PROBE})"))
        finally:
            editor.close()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("cmdline_mapped_not_typed_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    expected = "['let g:typed = 1', 'let g:typed = 1', 1, '1:3']"
    got = run(rvi, runtime)
    if got != expected:
        print(f"cmdline_mapped_not_typed_parity: FAIL\n  got  {got}\n  want {expected}")
        return 1
    note = "no v0.12.6 oracle"
    if ORACLE.is_file() and subprocess.run([str(ORACLE), "--version"], capture_output=True,
                                           text=True).stdout.startswith("NVIM v0.12.6"):
        want = run(ORACLE, None)
        if want != got:
            print(f"cmdline_mapped_not_typed_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
            return 1
        note = "matches nvim 0.12.6"
    print(f"cmdline_mapped_not_typed_parity: ok ({note})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
