#!/usr/bin/env python3
"""`sort()` asks its function about the same pairs in the same order as nvim 0.12.6.

nvim sorts with the `qsort` of the C library, and a script sees which pairs it compares. rvim has its own
port of the `qsort` of each platform (crates/base/src/c_sort.rs). 4583 lists of 0 to 16384 items: ordered,
with equal items, with functions that contradict themselves, one that makes a quicksort slow (Apple's then
goes on with a heapsort), a sort inside of a comparison, and a function that fails in the middle.

Usage: sort_sequence_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / "tests/sort_sequence_probe.lua"


def sorts(binary: str, home: Path) -> list[str]:
    home.mkdir()
    out = home / "sorts.txt"
    command = [binary, "--clean", "-i", "NONE", "-l", str(PROBE), str(out)]
    done = subprocess.run(command, env=editor_env(binary, home), cwd=home, capture_output=True, text=True, timeout=120)
    if done.returncode or not out.is_file():
        raise SystemExit(f"FAIL: {binary} ended with {done.returncode}: {done.stderr[-800:]}")
    return out.read_text().splitlines()


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve())
    with tempfile.TemporaryDirectory(prefix="sort-sequence-") as temp, ThreadPoolExecutor(2) as pool:
        homes = [Path(temp).resolve() / name for name in ("nvim", "rvim")]
        wanted, got = pool.map(sorts, [pinned_nvim(), binary], homes)
    assert len(wanted) > 4500, len(wanted)
    different = [(a, b) for a, b in zip(wanted, got) if a != b]
    for a, b in different[:5]:
        print(f"nvim {a[:300]}\nrvim {b[:300]}")
    if different or len(wanted) != len(got):
        print(f"FAIL: {len(different)} of {len(wanted)} sorts differ")
        return 1
    print(f"PASS: {len(wanted)} sorts ask about the same pairs as nvim's")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
