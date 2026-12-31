#!/usr/bin/env python3
# mode: pure-python check of resolve_binary argv handling; launches no binary
"""`defaults_harness.resolve_binary` must use the binary each test is given.

Tests take the binary positionally (`test.py BIN`) or as `--bin BIN`. A caller that
passed `sys.argv[1:]` dropped a positional path and silently ran the default
`build/reovim/bin/nvim`, so a worker worktree could verify a stale binary.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from defaults_harness import resolve_binary  # noqa: E402

target = Path(sys.executable).resolve()
for argv in (["t.py", str(target)], ["t.py", "--bin", str(target)]):
    got = resolve_binary(argv)
    assert got == target, f"resolve_binary({argv[1:]}) -> {got}, expected {target}"

bad = sorted(
    p.name
    for p in HERE.glob("*.py")
    if re.search(r"resolve_binary\(sys\.argv\[1:\]\)", p.read_text(encoding="utf-8"))
)
assert not bad, f"callers drop the binary argument (use resolve_binary(sys.argv)): {bad}"
print("resolve_binary_argv_regression: ok (positional + --bin)")
