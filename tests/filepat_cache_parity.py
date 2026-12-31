#!/usr/bin/env python3
"""Parity test for RS-217 (compiled wildignore/backupskip pattern cache)."""

import json
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path


def probe(bin_path: str, root: str) -> dict:
    work = os.path.join(root, os.path.basename(bin_path))
    os.makedirs(os.path.join(work, "sub"), exist_ok=True)
    bdir = os.path.join(work, "bak")
    os.makedirs(bdir, exist_ok=True)
    for name in ("a.c", "b.o", "c.tmp", "d.txt", "sub/e.o", "sub/f.rs", "skip.log", "keep.md"):
        with open(os.path.join(work, name), "w", encoding="utf-8") as f:
            f.write("x\n")
    lua = (
        f"vim.cmd('cd ' .. {json.dumps(work)}) "
        "vim.o.wildignore = '*.o,*.tmp,sub/*.rs' "
        "local g1 = vim.fn.glob('**/*', false, true) table.sort(g1) "
        "vim.o.wildignore = '*.c' "
        "local g2 = vim.fn.glob('*', false, true) table.sort(g2) "
        "vim.o.wildignore = '' "
        "local g3 = vim.fn.glob('*', false, true) table.sort(g3) "
        "vim.o.backup = true vim.o.writebackup = true "
        f"vim.o.backupdir = {json.dumps(bdir + '//')} "
        "vim.o.backupskip = '*.log' "
        "for _, n in ipairs({'skip.log', 'keep.md'}) do "
        "  vim.cmd('edit ' .. n) vim.api.nvim_buf_set_lines(0, 0, -1, false, {'y'}) vim.cmd('silent write') "
        "end "
        f"local baks = vim.fn.readdir({json.dumps(bdir)}) "
        "local kinds = {} for _, b in ipairs(baks) do "
        "  kinds[#kinds+1] = b:find('keep') and 'keep' or (b:find('skip') and 'skip' or 'other') end "
        "table.sort(kinds) "
        "io.write('JSON:' .. vim.json.encode({ g1 = g1, g2 = g2, g3 = g3, baks = kinds }) .. '\\n')"
    )
    env = editor_env(bin_path)
    res = subprocess.run(
        [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "-c", f"lua {lua}", "+qa!"],
        capture_output=True, text=True, env=env, timeout=30,
    )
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
    with tempfile.TemporaryDirectory(prefix="rvi-rs217-") as tmp:
        got = probe(rvi_bin, os.path.join(tmp, "r"))
        exp = probe(nvim_bin, os.path.join(tmp, "n"))
    assert got == exp, f"RS-217 mismatch:\n  rvi:  {got}\n  nvim: {exp}"
    print("  PASS filepat_cache_parity (wildignore changes + backupskip)")
    print("ALL FILEPAT CACHE PARITY TESTS PASSED")


if __name__ == "__main__":
    main()
