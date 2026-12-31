#!/usr/bin/env python3
"""serverlist({peer=true}) does not use vim.startswith to filter socket names."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

from _editor_env import editor_env

PROBE = r"""
local calls = 0
local original = vim.startswith
vim.startswith = function(s, prefix)
  if s == 'test-unrelated.sock' and prefix == 'rvim.' then
    calls = calls + 1
  end
  return original(s, prefix)
end
local servers = vim.fn.serverlist({ peer = true })
vim.startswith = original
io.stdout:write(vim.json.encode({ vim.islist(servers), calls }))
"""

EXPECTED = [True, 0]


def run(binary: str, *, oracle: bool = False) -> list:
    env = editor_env(binary)
    if oracle:
        env.pop("VIMRUNTIME", None)
    # Keep the pathname below the Unix socket length limit, including on macOS.
    with tempfile.TemporaryDirectory(prefix="srv-peer-", dir="/tmp") as tmp:
        runtime = Path(tmp, "run")
        runtime.mkdir(mode=0o700)
        env["XDG_RUNTIME_DIR"] = str(runtime)
        probe = Path(tmp, "probe.lua")
        probe.write_text(PROBE)
        # serverlist scans the parent directory of stdpath('run').
        with socket.socket(socket.AF_UNIX) as peer:
            peer.bind(str(Path(tmp, "test-unrelated.sock")))
            result = subprocess.run(
                [binary, "--headless", "--clean", "-i", "NONE", "-n", "-l", str(probe)],
                env=env, cwd=tmp, stdin=subprocess.DEVNULL,
                capture_output=True, text=True, timeout=30,
            )
    if result.returncode:
        raise RuntimeError(f"{binary} exited {result.returncode}: {result.stderr}")
    return json.loads(result.stdout)


def check(binary: str, *, oracle: bool = False) -> None:
    got = run(binary, oracle=oracle)
    if got != EXPECTED:
        raise SystemExit(f"{binary}: expected {EXPECTED}, got {got}")
    print(f"[OK] {binary}: serverlist peer filter ignores a vim.startswith override")


if __name__ == "__main__":
    check(os.path.abspath(sys.argv[1]))
    if len(sys.argv) > 2:
        check(os.path.abspath(sys.argv[2]), oracle=True)
