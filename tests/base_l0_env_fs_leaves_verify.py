#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A2o: L0 environment/{identity,users} and filesystem/attributes move to reovim-base."""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    moved = [
        ("crates/core/src/environment/identity.rs", "crates/base/src/environment_identity.rs"),
        ("crates/core/src/environment/users.rs", "crates/base/src/environment_users.rs"),
        ("crates/core/src/filesystem/attributes.rs", "crates/base/src/filesystem_attributes.rs"),
    ]
    for old_rel, new_rel in moved:
        if not (ROOT / new_rel).is_file():
            fail(f"{new_rel} missing")
        if (ROOT / old_rel).exists():
            fail(f"{old_rel} should be moved to {new_rel}")

    base_lib = (ROOT / "crates/base/src/lib.rs").read_text()
    for mod in ("environment_identity", "environment_users", "filesystem_attributes"):
        if f"pub mod {mod};" not in base_lib:
            fail(f"crates/base/src/lib.rs must export pub mod {mod}")

    env_rs = (ROOT / "crates/core/src/environment.rs").read_text()
    if "use reovim_base::environment_identity as identity;" not in env_rs:
        fail("crates/core/src/environment.rs must re-export environment_identity")
    if "use reovim_base::environment_users as users;" not in env_rs:
        fail("crates/core/src/environment.rs must re-export environment_users")

    fs_rs = (ROOT / "crates/core/src/filesystem.rs").read_text()
    if "pub(crate) use reovim_base::filesystem_attributes as attributes;" not in fs_rs:
        fail("crates/core/src/filesystem.rs must re-export filesystem_attributes")

    print("base_l0_env_fs_leaves_verify: OK")


if __name__ == "__main__":
    main()
