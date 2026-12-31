#!/usr/bin/env python3
# mode: runner (delegates to child parity scripts)
"""Run every rvim-vs-official-Neovim parity test in tests/parity/.

Discovers `tests/parity/*_parity_verify.py` and `tests/parity/*_parity_regression.py` and runs
each against the rvim binary (`argv[1]`, else `build/reovim/bin/nvim`, `target/release/rvi`,
`build/stable/bin/nvim`). Official Neovim comes from `$OFFICIAL_NVIM` (default
~/.local/opt/nvim-0.12.6/bin/nvim, the pinned 0.12.6 oracle); without it each test prints SKIP and passes.
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PARITY_TESTS = ROOT / "tests/parity"


def default_binary() -> Path:
    for cand in (
        ROOT / "build/reovim/bin/nvim",
        ROOT / "target/release/rvi",
        ROOT / "build/stable/bin/nvim",
    ):
        if cand.is_file():
            return cand
    raise SystemExit("run_parity_verifiers: no rvim binary found (pass its path as argv[1])")


def discover(tests_dir: Path = PARITY_TESTS) -> list[Path]:
    return sorted(tests_dir.glob("*_parity_verify.py")) + sorted(tests_dir.glob("*_parity_regression.py"))


def main() -> int:
    scripts = discover()
    if not scripts:
        sys.stderr.write("run_parity_verifiers: no *_parity_verify.py or *_parity_regression.py in tests/parity\n")
        return 1
    binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else default_binary()
    if not binary.is_file():
        sys.stderr.write(f"run_parity_verifiers: binary not found: {binary}\n")
        return 1

    failures: list[str] = []
    skipped = 0
    for script in scripts:
        rel = script.relative_to(ROOT).as_posix()
        res = subprocess.run([sys.executable, str(script), str(binary), *sys.argv[2:]],
                             text=True, stdout=subprocess.PIPE)
        sys.stdout.write(res.stdout)
        if res.returncode != 0:
            failures.append(f"{rel} (rc={res.returncode})")
        elif " SKIP " in res.stdout:
            skipped += 1

    total = len(scripts)
    if failures:
        sys.stderr.write(f"run_parity_verifiers: {len(failures)}/{total} failed: {', '.join(failures)}\n")
        return 1
    print(f"run_parity_verifiers: ok ({total - skipped}/{total} passed, {skipped} skipped)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
