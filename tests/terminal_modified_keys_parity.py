#!/usr/bin/env python3
"""Modified special keys reach a :terminal job as nvim 0.12.6 sends them.

Neovim 5eb59f083b (#42080): terminal key conversion now undoes simplify_key()
through the modifier key table, so <S-Del>, <S-Insert> and the other modified
keys are sent with their modifier instead of being dropped. Each key is typed in
Terminal mode; the job writes the bytes it reads as hex. The expected values are
0.12.6's (oracle 0.12.5 drops <S-Del>/<S-Insert>).

Usage: terminal_modified_keys_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
KEYS = ["<S-Del>", "<S-Insert>", "<Del>", "<Insert>", "<S-Tab>", "<S-Up>", "<S-Left>", "<C-Left>",
        "<C-Right>", "<S-Home>", "<C-End>", "<S-F1>", "<S-F12>", "<C-Home>", "<M-Up>", "<S-PageUp>"]
JOB = r"""
import os, sys, termios, tty
tty.setraw(0)
# Setting the terminal up throws away what was typed before.
open(sys.argv[1] + ".ready", "w").close()
out = open(sys.argv[1], "a")
while True:
    data = os.read(0, 64)
    out.write(data.hex() + "\n"); out.flush()
"""
PROBE = r"""
let g:job = termopen(['python3', $JOB, $LOG])
"""
CLIENT = pinned_nvim()


def run(binary: Path, runtime: Path | None) -> list[str]:
    """Type each key into Terminal mode through nvim_input (`--remote-send`)."""
    with tempfile.TemporaryDirectory() as tmp:
        t = Path(tmp)
        (t / "job.py").write_text(JOB)
        (t / "probe.vim").write_text(PROBE)
        log = t / "log"
        log.write_text("")
        sock = str(t / "sock")
        env = editor_env(binary, JOB=str(t / "job.py"), LOG=str(log))
        if runtime is not None:
            env["VIMRUNTIME"] = str(runtime)
        editor = subprocess.Popen([str(binary), "--clean", "--headless", "--listen", sock, "-S", str(t / "probe.vim")],
                                  env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            def remote(*args: str) -> None:
                subprocess.run([str(CLIENT), "--clean", "--headless", "--server", sock, *args],
                               capture_output=True, timeout=10)
            for _ in range(200):
                if Path(sock).exists() and Path(f"{log}.ready").exists():
                    break
                time.sleep(0.1)
            time.sleep(0.3)
            remote("--remote-send", "i")
            time.sleep(0.3)
            for key in KEYS:
                remote("--remote-send", key)
                time.sleep(0.15)
            remote("--remote-expr", "execute('qa!')")
        finally:
            try:
                editor.wait(timeout=10)
            except subprocess.TimeoutExpired:
                editor.kill()
        return log.read_text().split()


def default_binary() -> Path:
    for cand in (ROOT / "target/release/rvi", ROOT / "build/reovim/bin/nvim"):
        if cand.is_file():
            return cand
    raise SystemExit("terminal_modified_keys_parity: no rvi binary (pass one as argv[1])")


def main() -> int:
    rvi = Path(sys.argv[1]) if len(sys.argv) > 1 else default_binary()
    oracle = CLIENT
    if not oracle.is_file():
        print("terminal_modified_keys_parity: FAIL: needs nvim v0.12.6 as $NVIM_0126 for the expected bytes")
        return 1
    got = run(rvi, Path(os.environ.get("VIMRUNTIME_RVI", ROOT / "runtime")))
    want = run(oracle, None)
    if got != want or len(want) < len(KEYS):
        print(f"terminal_modified_keys_parity: FAIL\n  nvim 0.12.6 {want}\n  rvi         {got}")
        return 1
    print(f"terminal_modified_keys_parity: ok ({len(KEYS)} keys, bytes match nvim 0.12.6)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
