#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2m: L0 keycodes.rs + keycodes_retired.rs (2,143 LOC) move into reovim-base."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/keycodes.rs", "crates/base/src/keycodes.rs"),
        ("crates/core/src/keycodes_retired.rs", "crates/base/src/keycodes_retired.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    core_lib = (ROOT / "crates/core/src/state.rs" if (ROOT / "crates/core/src/state.rs").exists() else ROOT / "crates/core/src/lib.rs").read_text()
    if "pub use reovim_base::keycodes;" not in core_lib:
        fail("crates/core/src/lib.rs must re-export keycodes from reovim_base")

    checks = (ROOT / "crates/core/src/upcall_checks.rs").read_text()
    for sym in (
        "reovim_base::upcalls::vim_isprintc",
    ):
        if sym not in checks:
            fail(f"crates/core/src/upcall_checks.rs missing {sym}")

    print("base_l0_keycodes_verify: OK")


if __name__ == "__main__":
    main()
