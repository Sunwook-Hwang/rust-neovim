#!/usr/bin/env python3
# mode: rust
"""Verify Track A PR A4h: L2 filesystem/descriptors.rs move into reovim-storage."""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    errors: list[str] = []
    old_rel = "crates/core/src/filesystem/descriptors.rs"
    new_rel = "crates/storage/src/filesystem_descriptors.rs"

    if (ROOT / old_rel).exists():
        errors.append(f"{old_rel} must be moved into crates/storage")
    if not (ROOT / new_rel).exists():
        errors.append(f"{new_rel} missing")

    storage_lib = (ROOT / "crates/storage/src/lib.rs").read_text(encoding="utf-8")
    if "pub mod filesystem_descriptors;" not in storage_lib:
        errors.append("crates/storage/src/lib.rs must expose pub mod filesystem_descriptors;")

    fs_mod = (ROOT / "crates/core/src/filesystem.rs").read_text(encoding="utf-8")
    if "pub use reovim_storage::filesystem_descriptors as descriptors;" not in fs_mod:
        errors.append(
            "crates/core/src/filesystem.rs must re-export reovim_storage::filesystem_descriptors as descriptors"
        )

    manifest = json.loads(
        (ROOT / "scripts/crate_split_manifest.json").read_text(encoding="utf-8")
    )
    storage_entry = next(
        c for c in manifest["crates"] if c.get("name") == "reovim-storage"
    )
    moved = {m["dst"] for m in storage_entry["modules"] if m.get("moved")}
    if new_rel not in moved:
        errors.append(f"manifest reovim-storage.modules missing moved {new_rel}")

    if errors:
        for err in errors:
            print(f"FAIL: {err}", file=sys.stderr)
        return 1

    print("storage_l2_fs_descriptors_verify: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
