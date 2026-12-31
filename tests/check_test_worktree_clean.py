#!/usr/bin/env python3
"""Verify tests do not leave untracked literal '~' directories in the worktree.

Specifically guards against unit tests calling `stdpaths_user_cache_subpath`
before `init_homedir()`, which previously expanded `XDG_CACHE_HOME` fallback
`~/.cache` into a literal relative `crates/core/~/` directory.
"""
from __future__ import annotations

import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def untracked_tilde_paths() -> list[str]:
    proc = subprocess.run(
        ["git", "status", "--porcelain", "--untracked-files=all"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    bad: list[str] = []
    for line in proc.stdout.splitlines():
        if not line.startswith("?? "):
            continue
        rel = line[3:].strip().strip('"')
        parts = pathlib.PurePosixPath(rel).parts
        if "~" in parts:
            bad.append(rel)
    return bad


def main() -> int:
    bad = untracked_tilde_paths()
    if bad:
        print(
            "check_test_worktree_clean: FAIL — untracked literal '~' path(s) in worktree:",
            file=sys.stderr,
        )
        for p in bad:
            print(f"  {p}", file=sys.stderr)
        return 1
    print("check_test_worktree_clean: ok (no untracked literal '~' paths)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
