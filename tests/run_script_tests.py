#!/usr/bin/env python3
"""Run the script-callback gate test (tests/native_callbacks.lua) against an rvi binary.

The binary must be built with the test hooks, e.g.
  cargo build --offline -p rvi --features reovim-core/selftest
Each script prints `PASS n/n` and exits 0, or `FAIL ...` and exits 1. A crash, a
signal, or output on stderr from a Rust panic fails the run.
"""
import argparse
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
TESTS = Path(__file__).resolve().parent


def run(binary: Path, script: Path) -> bool:
    env = lua_env()
    env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [str(binary), "--clean", "--headless", "-c", f"luafile {script}"],
        capture_output=True,
        text=True,
        timeout=120,
        env=env,
        cwd=ROOT,
    )
    out = proc.stdout + proc.stderr
    passed = proc.returncode == 0 and "PASS" in out and "panicked at" not in out
    status = "PASS" if passed else f"FAIL (rc={proc.returncode})"
    print(f"{status} {script.name}")
    if not passed or os.environ.get("VERBOSE"):
        print(out)
    return passed


def has_selftest(binary: Path) -> bool:
    env = lua_env()
    env["VIMRUNTIME"] = str(ROOT / "runtime")
    proc = subprocess.run(
        [
            str(binary),
            "--clean",
            "--headless",
            "-c",
            "lua io.write(vim._rvi_selftest and 'SELFTEST_OK' or 'NO_SELFTEST')",
            "+qa!",
        ],
        capture_output=True,
        text=True,
        timeout=30,
        env=env,
        cwd=ROOT,
    )
    return proc.returncode == 0 and "SELFTEST_OK" in (proc.stdout + proc.stderr)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=ROOT / "target/debug/rvi")
    parser.add_argument("scripts", nargs="*", type=Path)
    args = parser.parse_args()
    if not has_selftest(args.bin):
        print(
            f"SKIP: {args.bin} lacks vim._rvi_selftest "
            "(build with --features reovim-core/selftest)"
        )
        return 0
    scripts = args.scripts or [TESTS / "native_callbacks.lua"]
    results = [run(args.bin, s) for s in scripts]
    print(f"{sum(results)}/{len(results)} scripts passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
