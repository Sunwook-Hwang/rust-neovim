#!/usr/bin/env python3
"""RS-180: `:w` with 'swapfile' and 'fsync' does one full fsync (the target), not two or three.

The swap preserve before the write now orders the swap writes with an APFS barrier
(`F_BARRIERFSYNC`), and the target's own full fsync makes both durable. Counts
`nvim__stats().fsync` across two `:w` of a modified 60k-line buffer (macOS only: elsewhere
the barrier falls back to a full fsync), and checks the written file matches nvim.

usage: swap_write_fsync_count_regression.py [--bin BIN | BIN]
"""
from __future__ import annotations

import argparse
import hashlib
import os
import platform
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

# mode: Lua startup (NVIM_APPNAME=nvim); the probe uses `lua` and nvim__stats().
LUA = (
    "local c = {} "
    "for i = 1, 2 do "
    "  vim.api.nvim_buf_set_lines(0, 0, 1, false, {'-- edit ' .. i}) "
    "  local a = vim.api.nvim__stats().fsync vim.cmd('silent write') "
    "  c[#c + 1] = vim.api.nvim__stats().fsync - a "
    "end "
    "local f = assert(io.open(os.getenv('OUT'), 'w')) f:write(table.concat(c, ' ')) f:close()"
)


def run(binary: str, td: Path, tag: str) -> tuple[list[int], str]:
    src = td / f"{tag}.txt"
    src.write_bytes(b"".join(f"line {i}\n".encode() for i in range(60000)))
    sdir = td / f"swp-{tag}"
    sdir.mkdir()
    out = td / f"{tag}.out"
    env = editor_env(binary, NVIM_APPNAME="nvim", OUT=str(out))
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-i", "NONE",
         "--cmd", f"set directory={sdir}// swapfile fsync", str(src),
         "-c", "lua " + LUA, "-c", "qa!"],
        env=env, cwd=td, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60,
    )
    if not out.is_file():
        raise SystemExit(f"FAIL: {tag} wrote no result (rc={proc.returncode})\n{proc.stderr}")
    counts = [int(x) for x in out.read_text().split()]
    return counts, hashlib.sha256(src.read_bytes()).hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("binary", nargs="?")
    ap.add_argument("--bin")
    a = ap.parse_args()
    rvi = a.bin or a.binary or os.environ.get("RVIM_BIN") or "build/reovim/bin/nvim"
    ref = oracle_path()
    if not ref:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="rs180-") as d:
        td = Path(d)
        got, got_sha = run(str(Path(rvi).resolve()), td, "rvi")
        want, want_sha = run(ref, td, "nvim")
    if got_sha != want_sha:
        print("FAIL: written file differs from nvim", file=sys.stderr)
        return 1
    if platform.system() == "Darwin" and any(c != 1 for c in got):
        print(f"FAIL: fsync calls per :w = {got} (want 1 each; nvim {want})", file=sys.stderr)
        return 1
    print(f"PASS: swap_write_fsync_count_regression fsync per :w rvi={got} nvim={want}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
