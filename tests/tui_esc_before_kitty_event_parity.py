#!/usr/bin/env python3
"""TUI: ESC before a kitty repeat/release event is a plain <Esc> (Neovim #41763).

Upstream v0.12.6 ff75740e3d, case from tui_spec.lua. With <M-Esc> mapped to
<Nop>, the bytes ESC + `CSI 27;1:3u` (ESC release) must act as one <Esc>
press. Before the fix the ESC was folded into the release event as Alt and the
<Esc> was lost. The editor runs in a real pty; the mode is read through
--listen with --remote-expr. The modes must match nvim 0.12.6.

Usage: tui_esc_before_kitty_event_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim
from _pty_process import PtyProcess

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
# (bytes to feed, mode to wait for) as in upstream's tui_spec.
STEPS = [
    (b"i\x0f", "niI"),
    (b"\x1b\x1b[27;1:3u", "i"),  # ESC, ESC release
    (b"\x0f", "niI"),
    (b"\x1b\x1b[27;1:2u\x1b[27;1:3u", "n"),  # ESC, ESC repeat, ESC release
]


def drain(fd: int) -> None:
    while select.select([fd], [], [], 0)[0]:
        try:
            if not os.read(fd, 65536):
                return
        except OSError:
            return


def remote_mode(sock: Path) -> str | None:
    proc = subprocess.run([str(ORACLE), "--server", str(sock), "--remote-expr", "mode(1)"],
                          stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10)
    return proc.stdout.strip() if proc.returncode == 0 else None


def run(binary: Path, runtime: Path | None) -> list[str]:
    modes: list[str] = []
    with tempfile.TemporaryDirectory() as tmp:
        sock = Path(tmp) / "s"
        env = editor_env(binary, TERM="xterm-256color")
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = PtyProcess([binary, "--clean", "--listen", sock, "--cmd", "noremap <M-Esc> <Nop>",
                             "--cmd", "noremap! <M-Esc> <Nop>"], env)
        fd = editor.fd
        try:
            deadline = time.time() + 20
            while time.time() < deadline and (not sock.exists() or remote_mode(sock) != "n"):
                drain(fd)
                time.sleep(0.1)
            for data, want in STEPS:
                os.write(fd, data)
                got = None
                deadline = time.time() + 5
                while time.time() < deadline:
                    drain(fd)
                    got = remote_mode(sock)
                    if got == want:
                        break
                    time.sleep(0.05)
                modes.append(str(got))
        finally:
            editor.close()
    return modes


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("tui_esc_before_kitty_event_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    if not ORACLE.is_file():
        raise SystemExit(f"Neovim 0.12.6 not found at {ORACLE}")
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    runtime = Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime"))
    expected = [want for _, want in STEPS]
    got = run(rvi, runtime)
    if got != expected:
        print(f"tui_esc_before_kitty_event_parity: FAIL: modes\n  got  {got}\n  want {expected}")
        return 1
    want = run(ORACLE, None)
    if want != got:
        print(f"tui_esc_before_kitty_event_parity: FAIL: nvim 0.12.6 {want} vs rvi {got}")
        return 1
    print("tui_esc_before_kitty_event_parity: ok (matches nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
