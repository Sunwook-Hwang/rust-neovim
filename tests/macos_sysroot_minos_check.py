#!/usr/bin/env python3
"""Verify Mach-O binary and static archive (.a) objects obey macOS minos deployment cap.

Prevents Homebrew prebuilt Rust sysroot objects (e.g. minos 27.0) from leaking into
portable macOS 15.0 release binaries.

Usage:
  python3 tests/macos_sysroot_minos_check.py --max-minos 15.0 <path> [<path> ...]
  python3 tests/macos_sysroot_minos_check.py --self-test
"""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BUILD_SCRIPT = ROOT / "scripts/build-portable.sh"

MEMBER_RE = re.compile(r"^(.+?):$")
MINOS_RE = re.compile(r"^\s*(?:minos|version)\s+(\d+(?:\.\d+)*)\s*$")


def parse_version(raw: str) -> tuple[int, ...]:
    return tuple(int(part) for part in raw.split("."))


def parse_otool_minos(output: str) -> list[tuple[str, str]]:
    """Return `(object_label, minos_str)` pairs extracted from `otool -l` output."""
    results: list[tuple[str, str]] = []
    current_member = "<binary>"
    in_version_cmd = False
    for line in output.splitlines():
        m_member = MEMBER_RE.match(line)
        if m_member and not line.startswith(" "):
            current_member = m_member.group(1)
            in_version_cmd = False
            continue
        stripped = line.strip()
        if stripped.startswith("cmd "):
            in_version_cmd = stripped in ("cmd LC_BUILD_VERSION", "cmd LC_VERSION_MIN_MACOSX")
            continue
        if in_version_cmd:
            m_ver = MINOS_RE.match(line)
            if m_ver:
                results.append((current_member, m_ver.group(1)))
                in_version_cmd = False
    return results


def find_minos_violations(output: str, max_minos: str) -> list[tuple[str, str]]:
    cap = parse_version(max_minos)
    return [
        (member, ver)
        for member, ver in parse_otool_minos(output)
        if parse_version(ver) > cap
    ]


def check_artifact(path: Path, max_minos: str) -> list[str]:
    out = subprocess.check_output(["otool", "-l", str(path)], text=True)
    entries = parse_otool_minos(out)
    if not entries:
        return [f"{path}: no LC_BUILD_VERSION / LC_VERSION_MIN_MACOSX found"]
    violations = find_minos_violations(out, max_minos)
    return [
        f"{member}: minos {ver} exceeds max allowed {max_minos}"
        for member, ver in violations
    ]


def run_self_test() -> int:
    # 1. Parser accepts <= 15.0 (rustup official std defaults to 11.0, our crates 15.0)
    ok_sample = """
Archive : libreovim_core.a
libreovim_core.a(reovim_core.rcgu.o):
Load command 1
      cmd LC_BUILD_VERSION
    minos 15.0
      sdk 27.2
libreovim_core.a(std-abc.rcgu.o):
Load command 1
      cmd LC_BUILD_VERSION
    minos 11.0
      sdk 15.0
"""
    assert find_minos_violations(ok_sample, "15.0") == []

    # 2. Parser catches Homebrew prebuilt std object built for macOS 27.0
    bad_sample = """
Archive : libreovim_core.a
libreovim_core.a(reovim_core.rcgu.o):
      cmd LC_BUILD_VERSION
    minos 15.0
libreovim_core.a(std-b4661947.rcgu.o):
      cmd LC_BUILD_VERSION
    minos 27.0
"""
    bad = find_minos_violations(bad_sample, "15.0")
    assert bad == [("libreovim_core.a(std-b4661947.rcgu.o)", "27.0")], bad

    # 3. Verify scripts/build-portable.sh rejects Homebrew sysroot on macos-arm64
    script_text = BUILD_SCRIPT.read_text()
    assert "RVI_RUST_TOOLCHAIN" in script_text
    assert "/opt/homebrew/*" in script_text
    assert "macos_sysroot_minos_check.py" in script_text

    if sys.platform == "darwin":
        with tempfile.TemporaryDirectory(prefix="minos-guard-test-") as td:
            tools = Path(td) / "bin"
            tools.mkdir()
            fake_rustc = tools / "rustc"
            fake_rustc.write_text("#!/bin/sh\necho /opt/homebrew/Cellar/rust/1.90.0\n")
            fake_rustc.chmod(0o755)
            env = {
                "PATH": f"{tools}:/usr/bin:/bin",
                "RELEASE_TAG": "v0.3.0",
            }
            res = subprocess.run(
                ["sh", str(BUILD_SCRIPT), "macos-arm64"],
                cwd=ROOT,
                env=env,
                capture_output=True,
                text=True,
            )
            assert res.returncode != 0 and "Homebrew sysroot" in res.stderr, res.stderr

    print("macos_sysroot_minos_check: self-test ok")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--max-minos", default="15.0", help="Maximum allowed macOS minos version")
    ap.add_argument("--self-test", action="store_true", help="Run unit self-tests")
    ap.add_argument("paths", nargs="*", help="Mach-O binaries or .a archives to inspect")
    args = ap.parse_args()

    if args.self_test or not args.paths:
        return run_self_test()

    errors: list[str] = []
    for raw in args.paths:
        p = Path(raw)
        if not p.is_file():
            errors.append(f"missing artifact: {p}")
            continue
        errors.extend(check_artifact(p, args.max_minos))

    if errors:
        for e in errors[:20]:
            print(f"FAIL: {e}", file=sys.stderr)
        if len(errors) > 20:
            print(f"... and {len(errors) - 20} more violations", file=sys.stderr)
        return 1

    print(f"macos_sysroot_minos_check: ok ({len(args.paths)} artifact(s) <= macOS {args.max_minos})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
