#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2l: L0 garray + hashtab + retired shims move into reovim-base."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/garray.rs", "crates/base/src/garray.rs"),
        ("crates/core/src/foundations/garray_retired.rs", "crates/base/src/garray_retired.rs"),
        ("crates/core/src/hashtab.rs", "crates/base/src/hashtab.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    core_lib = (ROOT / "crates/core/src/state.rs" if (ROOT / "crates/core/src/state.rs").exists() else ROOT / "crates/core/src/lib.rs").read_text()
    for token in ("pub use reovim_base::garray;", "pub use reovim_base::hashtab;"):
        if token not in core_lib:
            fail(f"crates/core/src/lib.rs missing {token}")

    checks = (ROOT / "crates/core/src/upcall_checks.rs").read_text()
    for sym in (
        "reovim_base::upcalls::reovim_upcall_l0_compare_names",
        "reovim_base::upcalls::reovim_upcall_l0_array_warn",
        "reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes",
    ):
        if sym not in checks:
            fail(f"crates/core/src/upcall_checks.rs missing {sym}")

    print("base_l0_garray_hashtab_verify: OK")


if __name__ == "__main__":
    main()
