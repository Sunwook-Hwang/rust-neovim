#!/usr/bin/env python3
"""Verify self-contained codegen specs, C dependency build definitions, and runtime files."""
from __future__ import annotations

from pathlib import Path
import sys

REQUIRED_FILES = (
    "spec/ex_cmds.lua",
    "spec/options.lua",
    "spec/eval.lua",
    "spec/auevents.lua",
    "spec/keycodes.lua",
    "spec/version.txt",
    "spec/option_defs.h",
    "spec/option_vars.h",
    "spec/globals.h",
    "spec/ascii_defs.h",
    "spec/buffer_defs.h",
    "spec/api/keysets_defs.h",
    "spec/api/signatures.json",
    "spec/api/ui.h",
    "spec/api/ui_events.in.h",
    "spec/api/dispatch_deprecated.lua",
    "deps/CMakeLists.txt",
    "deps/deps.txt",
)

REQUIRED_DIRS = (
    "spec/api",
    "deps/cmake",
    "runtime/lua/vim",
    "runtime/doc",
)


def verify_workspace(repo_root: Path) -> None:
    missing: list[str] = []
    for rel in REQUIRED_DIRS:
        if not (repo_root / rel).is_dir():
            missing.append(f"{rel}/ (directory)")
    for rel in REQUIRED_FILES:
        if not (repo_root / rel).is_file():
            missing.append(rel)
    if missing:
        detail = "\n  - ".join(missing)
        raise SystemExit(
            f"Workspace self-check failed in {repo_root}; missing required paths:\n  - {detail}"
        )


def main(root: Path | None = None) -> None:
    repo_root = (root or Path(__file__).resolve().parents[1]).resolve()
    verify_workspace(repo_root)
    print("Workspace verified: spec/, deps/, and runtime/ are ready.")


if __name__ == "__main__":
    main()
