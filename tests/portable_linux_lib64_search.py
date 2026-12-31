#!/usr/bin/env python3
"""Check the portable build's dependency paths without a release build."""

import os
from pathlib import Path
import subprocess
import tempfile

SCRIPT = Path(__file__).resolve().parents[1] / "scripts/build-portable.sh"
TOOL = """#!/bin/sh
case "$0:$1:$2" in
  */uname:-m:) echo "$TEST_ARCH" ;;
  */getconf:GNU_LIBC_VERSION:) echo "glibc 2.28" ;;
  */rustc:--print:sysroot) echo /mock/rustup ;;
  */cmake:--build:build/portable-deps) mkdir -p build/portable-deps/usr/lib64 ;;
  */cargo:test:*) stage=cargo ;;
  */cargo:build:*) stage=build ;;
  */python3:scripts/build_pgo.py:*) stage=build ;;
esac
if [ -n "$stage" ]; then
  printf '%s\\n' "$LIBRARY_PATH" "$LD_LIBRARY_PATH" > "$stage.paths"
  [ "$stage" != build ] || exit 77
fi
"""


def check(platform: str, pgo: str) -> None:
    with tempfile.TemporaryDirectory(prefix="portable-lib-search-") as directory:
        root = Path(directory).resolve()
        tool = root / "tool"
        tool.write_text(TOOL, encoding="utf-8")
        tool.chmod(0o755)
        for name in ("uname", "getconf", "rustc", "cmake", "cargo", "python3"):
            (root / name).symlink_to(tool)
        linux = platform == "linux-x86_64"
        env = {
            "PATH": f"{root}:/usr/bin:/bin",
            "RELEASE_TAG": "v0.0.0-test",
            "REOVIM_USE_PGO": pgo,
            "TEST_ARCH": "x86_64" if linux else "arm64",
            "LIBRARY_PATH": "/caller/link",
            "LD_LIBRARY_PATH": "/caller/load",
        }
        result = subprocess.run(
            ["/bin/sh", SCRIPT, platform],
            cwd=root, env=env, capture_output=True, text=True, timeout=10,
        )
        assert result.returncode == 77, result.stderr
        lib = root / "build/portable-deps/usr/lib"
        lib64 = lib.with_name("lib64")
        expected_link = f"{lib64}:/caller/link" if linux else "/caller/link"
        expected_load = f"{lib64}:/caller/load" if linux else "/caller/load"
        for phase, load in (("cargo", f"{lib}:{expected_load}"), ("build", expected_load)):
            actual = (root / f"{phase}.paths").read_text(encoding="utf-8").splitlines()
            expected = [expected_link, load]
            assert actual == expected, f"{platform} PGO={pgo} {phase}: {actual} != {expected}"


if __name__ == "__main__":
    check("linux-x86_64", "0")
    check("linux-x86_64", "1")
    check("macos-arm64", "0")
    print("portable_linux_lib64_search: OK")
