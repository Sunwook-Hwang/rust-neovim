#!/usr/bin/env python3
# mode: delegates to v032_size_trim_functional_parity.py which enforces _mode_harness
"""Regression: `v032_size_trim_functional_parity.py` must accept a relative --bin path.

`Makefile` `test:` may pass a relative `RVIM_BIN` (`build/reovim/bin/nvim`). Before
resolving `rvi_bin` to an absolute path at startup, changing `cwd` into a temp
directory inside `run_lua_probe` raised `FileNotFoundError`.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGET_SCRIPT = ROOT / "tests/v032_size_trim_functional_parity.py"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", dest="bin_flag", type=Path, default=None)
    parser.add_argument("bin_pos", nargs="?", type=Path, default=None)
    args = parser.parse_args()
    raw_bin = args.bin_flag or args.bin_pos or (ROOT / "build/reovim/bin/nvim")
    abs_bin = raw_bin.resolve()
    assert abs_bin.is_file(), f"missing binary: {abs_bin}"

    rel_bin = os.path.relpath(abs_bin, ROOT)
    assert not os.path.isabs(rel_bin), f"expected relative path, got: {rel_bin}"

    proc = subprocess.run(
        [sys.executable, str(TARGET_SCRIPT), "--bin", rel_bin],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    assert proc.returncode == 0, (
        f"v032_size_trim_functional_parity failed with relative --bin {rel_bin!r} "
        f"(rc={proc.returncode}):\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
    )
    print(f"v032_parity_relpath_regression: ok (relative --bin {rel_bin!r} passed)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
