#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2k: L0 paths.rs, paths/directory.rs, and uv/registry.rs move into reovim-base."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/paths.rs", "crates/base/src/paths.rs"),
        ("crates/core/src/paths/directory.rs", "crates/base/src/paths/directory.rs"),
        ("crates/core/src/runtime_rs/uv/registry.rs", "crates/base/src/uv_registry.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    paths_mod = ROOT / "crates/core/src/paths/mod.rs"
    if not paths_mod.is_file() or "pub use reovim_base::paths::*;" not in paths_mod.read_text():
        fail("crates/core/src/paths/mod.rs must re-export reovim_base::paths::*")

    uv_mod = (ROOT / "crates/core/src/runtime_rs/uv/mod.rs").read_text()
    if "reovim_base::uv_registry" not in uv_mod:
        fail("crates/core/src/runtime_rs/uv/mod.rs must re-export uv_registry")

    print("base_l0_paths_uv_verify: OK")


if __name__ == "__main__":
    main()
