#!/usr/bin/env python3
"""Run the unchanged LPeg 1.1.0 suite and compare deterministic Neovim goldens."""

from __future__ import annotations

import argparse
import hashlib
import os
import subprocess
import tempfile
from pathlib import Path

OFFICIAL_TEST_SHA256 = (
    "909b007e8b65ac3e59c6aee77afef48c08e6a39219d82504b963ac61651c419a"
)
EDITOR_CASES = Path(__file__).resolve().with_name("editor_cases.lua")
GOLDEN = EDITOR_CASES.with_suffix(".golden.json")


def run(
    binary: Path,
    runtime: Path | None,
    script: Path,
    directory: Path,
    official_test: Path,
    *,
    editor_messages: bool = False,
) -> bytes:
    env = os.environ.copy()
    env["LC_ALL"] = "C"
    env["RVI_LPEG_OFFICIAL_TEST"] = str(official_test.resolve())
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime.resolve())
    for kind in ("CONFIG", "CACHE", "DATA", "STATE"):
        env[f"XDG_{kind}_HOME"] = str(directory / kind.lower())
    result = subprocess.run(
        [
            str(binary.resolve()),
            "--headless",
            "-u",
            "NONE",
            "-i",
            "NONE",
            "-l",
            str(script),
        ],
        cwd=directory,
        env=env,
        capture_output=True,
        timeout=90,
        check=False,
    )
    if result.returncode or (result.stderr and not editor_messages):
        message = (result.stdout + result.stderr).decode("utf-8", errors="replace")
        raise SystemExit(
            f"{binary} failed {script.name} ({result.returncode})\n{message}"
        )
    return result.stdout + result.stderr if editor_messages else result.stdout


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--reference", type=Path, required=True, help="rvi linked to C LPeg"
    )
    parser.add_argument(
        "--candidate", type=Path, required=True, help="rvi linked to Rust LPeg"
    )
    parser.add_argument("--reference-runtime", type=Path)
    parser.add_argument("--candidate-runtime", type=Path)
    parser.add_argument(
        "--official-test", type=Path, required=True, help="LPeg 1.1.0 test.lua"
    )
    args = parser.parse_args()
    if (
        hashlib.sha256(args.official_test.read_bytes()).hexdigest()
        != OFFICIAL_TEST_SHA256
    ):
        parser.error(
            "expected the unchanged LPeg 1.1.0 test.lua from Neovim's pinned archive"
        )

    with tempfile.TemporaryDirectory(prefix="rvi-lpeg-verification-") as temp:
        directory = Path(temp)
        # Neovim exports the distribution's re implementation as vim.re.
        official = directory / "official.lua"
        official.write_text(
            "package.preload.re = function() return vim.re end\n"
            "assert(loadfile(vim.env.RVI_LPEG_OFFICIAL_TEST))()\n"
        )
        generations = [
            ("reference", args.reference, args.reference_runtime),
            ("candidate", args.candidate, args.candidate_runtime),
        ]
        outputs = []
        for label, binary, runtime in generations:
            home = directory / label
            home.mkdir()
            if run(
                binary,
                runtime,
                official,
                home,
                args.official_test,
                editor_messages=True,
            ).strip().splitlines()[-1:] != [b"OK"]:
                raise SystemExit(f"{label} did not finish the official LPeg suite")
            print(f"{label}: official LPeg 1.1.0 test.lua PASS", flush=True)
            outputs.append(run(binary, runtime, EDITOR_CASES, home, args.official_test))
        expected = GOLDEN.read_bytes()
        for (label, _, _), output in zip(generations, outputs):
            if expected != output:
                raise SystemExit(
                    f"{label}: LPeg editor golden differs\n"
                    f"expected: {expected!r}\nactual: {output!r}"
                )
        print("vim.re, vim.glob and LSP watcher outputs match byte for byte")


if __name__ == "__main__":
    main()
