#!/usr/bin/env python3
"""Compare the C and Rust luv surfaces and real editor callback behavior."""

import argparse
import difflib
import os
from pathlib import Path
import subprocess
import tempfile

FIXTURES = (
    "surface_oracle.lua",
    "core_oracle.lua",
    "d_subsystems_oracle.lua",
    "network_oracle.lua",
    "request_lifetime_oracle.lua",
    "worker_oracle.lua",
)


def run(binary: Path, runtime: Path, fixture: str, workdir: Path) -> str:
    env = os.environ | {
        "LC_ALL": "C",
        "UV_THREADPOOL_SIZE": "1",
        "VIMRUNTIME": str(runtime.resolve()),
    }
    for kind in ("CONFIG", "DATA", "STATE", "CACHE"):
        env[f"XDG_{kind}_HOME"] = str(workdir / kind.lower())
    script = Path(__file__).resolve().with_name(fixture)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "-u", "NONE", "-i", "NONE", "-l", str(script)],
        cwd=workdir,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    if result.returncode != 0 or result.stderr:
        raise SystemExit(
            f"{binary} failed {fixture} ({result.returncode})\n{result.stdout}{result.stderr}"
        )
    return result.stdout


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--runtime", required=True, type=Path)
    args = parser.parse_args()
    failed = False
    with tempfile.TemporaryDirectory(prefix="rvi-luv-verification-") as temp:
        reference_dir = Path(temp) / "reference"
        candidate_dir = Path(temp) / "candidate"
        reference_dir.mkdir()
        candidate_dir.mkdir()
        for fixture in FIXTURES:
            expected = run(args.reference, args.runtime, fixture, reference_dir)
            actual = run(args.candidate, args.runtime, fixture, candidate_dir)
            if actual != expected:
                failed = True
                print("".join(difflib.unified_diff(
                    expected.splitlines(keepends=True),
                    actual.splitlines(keepends=True),
                    fromfile=f"C luv {fixture}",
                    tofile=f"Rust luv {fixture}",
                )), end="")
            else:
                print(f"{fixture}: {len(actual.splitlines())} matching rows", flush=True)
    if failed:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
