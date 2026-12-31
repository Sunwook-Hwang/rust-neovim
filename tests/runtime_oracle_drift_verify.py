#!/usr/bin/env python3
"""runtime/ equals the oracle Neovim's installed runtime outside the declared local edits.

`upstream_sync.py --check` compares runtime/ with hashes the same tool wrote. This
guard compares it with an independent copy, the oracle's installed runtime, and
requires the oracle to be the pinned tag. It fails when the oracle moves ahead of
the pin (#84/#85/#86 came from a v0.12.5 runtime judged against a v0.12.6 oracle)
or when a vendored file differs from upstream outside UPSTREAM.toml's
`local_modifications`.

Oracle: $NVIM_ORACLE, else ~/.local/opt/nvim-<pinned version>/bin/nvim.
"""
from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import tomllib
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "third_party/neovim/UPSTREAM.toml"
# Installed elsewhere under share/ by Neovim's CMake, not under share/nvim/runtime.
NOT_INSTALLED = {"nvim.appdata.xml", "nvim.desktop", "nvim.png"}


def build_generated(rel: str) -> bool:
    """Files Neovim's build writes into the installed runtime (rvim's build makes them too)."""
    return rel.endswith("doc/tags") or rel == "syntax/vim/generated.vim" or rel.startswith("lua/jit/")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    manifest = tomllib.loads(MANIFEST.read_text())
    tag = manifest["upstream"]["tag"]
    files: dict[str, str] = manifest["files"]
    local_mods: dict[str, dict] = manifest.get("local_modifications", {})

    oracle = Path(os.environ.get("NVIM_ORACLE") or Path.home() / f".local/opt/nvim-{tag.lstrip('v')}/bin/nvim")
    if not oracle.is_file():
        print(f"runtime_oracle_drift_verify: SKIP (no oracle at {oracle}; set NVIM_ORACLE)")
        return 0
    version = subprocess.run([str(oracle), "--version"], capture_output=True, text=True, check=True).stdout.split("\n")[0]
    if version != f"NVIM {tag}":
        print(f"runtime_oracle_drift_verify: FAIL: oracle {oracle} is {version!r}, runtime/ is pinned to {tag}; "
              f"run scripts/upstream_sync.py update to the oracle's tag")
        return 1
    env = editor_env(oracle)
    del env["VIMRUNTIME"]  # the oracle has to say which one it was built with
    oracle_runtime = Path(subprocess.run(
        [str(oracle), "--clean", "--headless", "-i", "NONE", "--cmd", "lua io.write(vim.env.VIMRUNTIME)", "+qa!"],
        capture_output=True, text=True, check=True, env=env,
    ).stdout.strip())

    oracle_files = {
        str(p.relative_to(oracle_runtime)): p for p in oracle_runtime.rglob("*") if p.is_file()
    }
    errors = []
    for rel, upstream_hash in sorted(files.items()):
        theirs = oracle_files.get(rel)
        if theirs is None:
            if rel not in NOT_INSTALLED:
                errors.append(f"vendored but not in the oracle runtime: {rel}")
            continue
        oracle_hash = sha256(theirs)
        if rel in local_mods:
            if local_mods[rel]["upstream"] != oracle_hash:
                errors.append(f"declared edit is based on a different upstream file than the oracle's: {rel}")
        elif sha256(ROOT / "runtime" / rel) != oracle_hash:
            errors.append(f"differs from the oracle {tag} runtime outside the declared edits: {rel}")
    for rel in sorted(oracle_files.keys() - files.keys()):
        if not build_generated(rel):
            errors.append(f"in the oracle runtime but not vendored: {rel}")
    if errors:
        print("runtime_oracle_drift_verify: FAIL\n  " + "\n  ".join(errors))
        return 1
    print(f"runtime_oracle_drift_verify: {len(files)} vendored files match oracle {tag} "
          f"({len(local_mods)} declared edits)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
