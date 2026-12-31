#!/usr/bin/env python3
# mode: no Lua/Steel startup dependency (--clean -u NONE, swap recovery parity)
"""RS-084: a memfile cache hit must not delete and re-insert the block in the hash map.

1. Pattern: `MemFile::get` and `fetch` never call `remove(` on the hit path.
2. Behaviour: rvi edits scattered lines of a 60k-line file (many block-cache hits),
   runs :preserve and is killed. Both official nvim and rvi recover the same text
   from that swap file, equal to the expected edited text.

usage: memfile_get_hit_parity.py <rvi-binary>
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
MEMFILE = ROOT / "crates" / "base" / "src" / "memfile.rs"
N = 60000
EDITS = [(i * 7919) % N + 1 for i in range(1, 400)]

PROBE = r"""
local edits = vim.json.decode(vim.env.PROBE_EDITS)
vim.o.directory = vim.env.PROBE_SWAPDIR .. '//'
vim.cmd('edit ' .. vim.fn.fnameescape(vim.env.PROBE_FILE))
local n = vim.api.nvim_buf_line_count(0)
local sum = 0
for pass = 1, 3 do
  for _, l in ipairs(edits) do
    sum = sum + #vim.fn.getline(l) + #vim.fn.getline(n - l + 1)
  end
end
for _, l in ipairs(edits) do
  vim.fn.setline(l, 'edited ' .. l)
end
vim.cmd('preserve')
local f = assert(io.open(vim.env.PROBE_SWAPNAME, 'w'))
f:write(vim.fn.swapname('%'))
f:close()
vim.uv.kill(vim.uv.os_getpid(), 'sigkill')
"""


def pattern_gone() -> bool:
    src = MEMFILE.read_text(encoding="utf-8")
    for head in ("pub fn get", "pub fn fetch"):
        m = re.search(rf"\n    {re.escape(head)}\((.*?)\n    }}\n", src, re.S)
        assert m, f"MemFile: {head} not found"
        if "remove(" in m.group(1):
            print(f"FAIL: MemFile: {head} deletes and re-inserts the block on a cache hit")
            return False
    return True


def recover(binary: str, swap: str, out: Path, env: dict[str, str]) -> list[str]:
    subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-n", "-r", swap,
         "-c", f"w! {out}", "-c", "qa!"],
        env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else []


def main() -> int:
    rvi = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("RVI_BIN", "target/release/rvi")
    nvim = oracle_path()
    if not nvim:
        print("FAIL: official nvim not found in PATH")
        return 1
    ok = pattern_gone()
    with tempfile.TemporaryDirectory(prefix="rs084-") as td:
        tdp = Path(td)
        src = tdp / "big.txt"
        lines = [f"line {i:06d} " + "x" * (i % 70) for i in range(1, N + 1)]
        src.write_text("\n".join(lines) + "\n", encoding="utf-8")
        expected = list(lines)
        for l in EDITS:
            expected[l - 1] = f"edited {l}"
        swapdir = tdp / "swap"
        swapdir.mkdir()
        probe = tdp / "probe.lua"
        probe.write_text(PROBE, encoding="utf-8")
        env = editor_env(rvi)
        env.update(
            PROBE_EDITS="[" + ",".join(map(str, EDITS)) + "]",
            PROBE_SWAPDIR=str(swapdir),
            PROBE_FILE=str(src),
            PROBE_SWAPNAME=str(tdp / "swapname"),
        )
        subprocess.run(
            [rvi, "--clean", "--headless", "-u", "NONE", "-S", str(probe)],
            env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=120,
        )
        swap = (tdp / "swapname").read_text().strip() if (tdp / "swapname").exists() else ""
        if not swap or not Path(swap).exists():
            print("FAIL: rvi did not leave a preserved swap file")
            return 1
        for label, binary in (("nvim", nvim), ("rvi", rvi)):
            got = recover(binary, swap, tdp / f"rec_{label}.txt", env)
            if got != expected:
                bad = next((i for i, (a, b) in enumerate(zip(got, expected)) if a != b), min(len(got), len(expected)))
                print(f"FAIL: {label} recovery differs (lines {len(got)} vs {len(expected)}, first diff at {bad + 1})")
                ok = False
    if ok:
        print(f"PASS memfile_get_hit_parity: pattern gone; nvim and rvi recover {N} lines with {len(EDITS)} edits identically")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
