#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2p: L0 os_shell/argv.rs moves to reovim-base."""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    dst = ROOT / "crates/base/src/os_shell_argv.rs"
    old = ROOT / "crates/core/src/os_shell/argv.rs"
    if not dst.is_file():
        fail("crates/base/src/os_shell_argv.rs missing")
    if old.exists():
        fail("crates/core/src/os_shell/argv.rs should be moved to crates/base/src/os_shell_argv.rs")

    if "pub mod os_shell_argv;" not in (ROOT / "crates/base/src/lib.rs").read_text():
        fail("crates/base/src/lib.rs must export pub mod os_shell_argv")
    if not re.search(
        r"^pub(\(crate\))? use reovim_base::os_shell_argv as argv;$",
        (ROOT / "crates/core/src/os_shell.rs").read_text(),
        re.M,
    ):
        fail("crates/core/src/os_shell.rs must re-export reovim_base::os_shell_argv as argv")

    print("base_l0_os_shell_argv_verify: OK")


if __name__ == "__main__":
    main()
