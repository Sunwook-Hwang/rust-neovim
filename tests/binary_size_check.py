#!/usr/bin/env python3
"""Verify release binary __TEXT / executable segment sizes stay within budget.

Checks whichever release binaries exist (Option B: opt-level=3, fat LTO, strip=debuginfo):
  - build/reovim/bin/nvim (CMake staticlib build): <= 15.375 MiB __TEXT
  - target/release/rvi    (Cargo fat-LTO build):  <= 6.625 MiB __TEXT

Both binaries must also carry no trace of the removed Steel engine.

Passes cleanly (skipping) on platforms without `size` or when no release
binary has been built yet, unless `--require` is passed.
"""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
MIB = 1024 * 1024

TARGETS = [
    ("build/reovim/bin/nvim", 15.375),
    ("target/release/rvi", 6.625),
]

# Steel left the tree; any of these byte strings means its code or API linked back in.
# (Plain "steel" would match the SteelBlue colour names, so markers are specific.)
STEEL_MARKERS = (
    b"crates/steel/",
    b"reovim_steel",
    b"steel_loader",
    b"steel_hooks",
    b"nvim_exec_steel",
    b"REOVIM_STEEL",
)


def check_steel_leaks(binary: Path) -> list[str]:
    data = binary.read_bytes()
    return [m.decode() for m in STEEL_MARKERS if m in data]


def measure_text_bytes(binary: Path) -> int | None:
    if sys.platform == "darwin":
        if not shutil.which("size"):
            return None
        out = subprocess.check_output(["size", "-m", str(binary)], text=True)
        m = re.search(r"^Segment __TEXT:\s+(\d+)", out, re.MULTILINE)
        if not m:
            raise RuntimeError(f"Could not parse Segment __TEXT from `size -m {binary}`")
        return int(m.group(1))
    if sys.platform.startswith("linux"):
        if shutil.which("readelf"):
            out = subprocess.check_output(["readelf", "-lW", str(binary)], text=True)
            total = 0
            for line in out.splitlines():
                parts = line.split()
                if len(parts) >= 7 and parts[0] == "LOAD" and "E" in parts[6]:
                    total += int(parts[5], 16)
            return total if total > 0 else None
        if shutil.which("size"):
            out = subprocess.check_output(["size", str(binary)], text=True)
            lines = out.strip().splitlines()
            if len(lines) >= 2:
                return int(lines[1].split()[0])
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--require",
        action="store_true",
        help="Fail if none of the release binaries exist yet.",
    )
    args = parser.parse_args()

    checked = 0
    failed = False
    for rel, max_mib in TARGETS:
        path = ROOT / rel
        if not path.is_file():
            continue
        text_bytes = measure_text_bytes(path)
        if text_bytes is None:
            print(f"[skip] {rel}: unsupported platform or missing size/readelf tool")
            continue
        checked += 1
        actual_mib = text_bytes / MIB
        limit_bytes = int(max_mib * MIB)
        status = "OK" if text_bytes <= limit_bytes else "FAIL"
        print(f"[{status}] {rel}: __TEXT = {actual_mib:.2f} MiB ({text_bytes} B) <= {max_mib:.3f} MiB")
        if text_bytes > limit_bytes:
            failed = True
        leaked = check_steel_leaks(path)
        if leaked:
            print(f"[FAIL] {rel}: Steel code linked into the binary: {', '.join(leaked)}")
            failed = True
        else:
            print(f"[OK] {rel}: 0 Steel markers")

    if checked == 0:
        if args.require:
            print("[FAIL] no release binaries found to check", file=sys.stderr)
            return 1
        print("[skip] binary_size_check: no release binaries built yet")
        return 0

    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
