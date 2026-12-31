#!/usr/bin/env python3
"""Parity test for RS-176 (cached getpwuid/gethostname for swapfile creation and hostname())."""

import json
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path


def run_probe(bin_path: str, tmp: str) -> dict:
    sdir = os.path.join(tmp, f"swp_{os.path.basename(bin_path)}_{os.getpid()}")
    os.makedirs(sdir, exist_ok=True)
    f1 = os.path.join(tmp, f"a_{os.path.basename(bin_path)}.txt")
    f2 = os.path.join(tmp, f"b_{os.path.basename(bin_path)}.txt")
    for p in (f1, f2):
        with open(p, "w", encoding="utf-8") as f:
            f.write("line 1\nline 2\nline 3\n")
    lua = (
        f"vim.o.directory = {json.dumps(sdir + '//')} "
        "vim.o.swapfile = true "
        "local h1 = vim.fn.hostname() "
        "local h2 = vim.fn.hostname() "
        f"vim.cmd('edit ' .. {json.dumps(f1)}) "
        "vim.cmd('normal! dd') "
        "local swp1 = vim.fn.swapname(0) "
        f"vim.cmd('edit ' .. {json.dumps(f2)}) "
        "vim.cmd('normal! dd') "
        "local swp2 = vim.fn.swapname(0) "
        "io.write('JSON:' .. vim.json.encode({ "
        "  h1 = h1, h_eq = (h1 == h2), has_swp1 = (swp1 ~= ''), has_swp2 = (swp2 ~= '') "
        "}) .. '\\n')"
    )
    cmd = [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-c", f"lua {lua}", "+qa!"]
    res = subprocess.run(cmd, env=editor_env(bin_path), capture_output=True, text=True, timeout=30)
    if res.returncode != 0:
        raise RuntimeError(f"{bin_path} exited {res.returncode}\n{res.stdout}\n{res.stderr}")
    for line in (res.stdout + "\n" + res.stderr).splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"Missing JSON output from {bin_path}: {res.stdout!r} {res.stderr!r}")


def main():
    args = [a for a in sys.argv[1:] if a != "--bin"]
    if not args:
        print(f"Usage: {sys.argv[0]} [--bin] <rvi-binary> [nvim-binary]", file=sys.stderr)
        sys.exit(2)
    rvi_bin = args[0]
    nvim_bin = args[1] if len(args) >= 2 else oracle_path()
    if not nvim_bin or not os.path.exists(nvim_bin):
        print("SKIP: official nvim not found", file=sys.stderr)
        sys.exit(1)

    with tempfile.TemporaryDirectory(prefix="rvi-rs176-") as tmp:
        rvi_res = run_probe(rvi_bin, tmp)
        nvim_res = run_probe(nvim_bin, tmp)
        assert rvi_res == nvim_res, f"RS-176 parity mismatch:\n  rvi:  {rvi_res}\n  nvim: {nvim_res}"
        assert rvi_res["h_eq"] and rvi_res["has_swp1"] and rvi_res["has_swp2"]
    print("  PASS swap_identity_cache_parity (RS-176)")
    print("ALL SWAP IDENTITY CACHE PARITY TESTS PASSED")


if __name__ == "__main__":
    main()
