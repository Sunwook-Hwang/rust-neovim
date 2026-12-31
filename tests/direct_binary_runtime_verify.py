#!/usr/bin/env python3
"""Verify that `<prefix>/bin/nvim` auto-discovers sibling `<prefix>/runtime` without VIMRUNTIME."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
RUNTIME_RS = ROOT / "crates/core/src/environment/runtime.rs"
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"


def verify_source_contract() -> None:
    src = RUNTIME_RS.read_text()
    assert "vim_runtime_dir_bytes(prefix_bytes)" in src, (
        "expected <prefix>/runtime fallback in installed_path()"
    )
    assert "is_complete_runtime_dir(&fallback)" in src, (
        "expected complete-runtime guard on <prefix>/runtime fallback"
    )
    for name, target in (("rvim", "build/stable/bin/nvim"), ("rvi", "rvim")):
        launcher = ROOT / name
        assert launcher.is_symlink(), f"expected {launcher} to be a symlink"
        assert os.readlink(launcher) == target, os.readlink(launcher)


def verify_direct_binary_discovery() -> None:
    if not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        return
    with tempfile.TemporaryDirectory(prefix="rvi-direct-rt-") as tmp:
        stage = Path(tmp) / "stage"
        (stage / "bin").mkdir(parents=True)
        staged_bin = stage / "bin" / "nvim"
        shutil.copy2(NVIM_BIN, staged_bin)
        (stage / "runtime").symlink_to(RUNTIME_DIR)
        sym = Path(tmp) / "rvi-direct-link"
        sym.symlink_to(staged_bin)
        alias = Path(tmp) / "rvi-alias-link"
        alias.symlink_to(sym)

        env = editor_env(NVIM_BIN)
        del env["VIMRUNTIME"]  # the editor has to find it
        expected = str((stage / "runtime").resolve())
        for exe in (staged_bin, sym, alias):
            proc = subprocess.run(
                [
                    str(exe),
                    "--headless",
                    "-u",
                    "NONE",
                    "-i",
                    "NONE",
                    "-n",
                    "-c",
                    'lua io.stdout:write(vim.uv.fs_realpath(vim.env.VIMRUNTIME) or ""); vim.cmd("qa!")',
                ],
                env=env,
                capture_output=True,
                text=True,
                timeout=20,
            )
            if proc.returncode != 0 or proc.stdout.strip() != expected:
                sys.stderr.write(f"exe={exe} rc={proc.returncode} out={proc.stdout!r} err={proc.stderr!r}\n")
                raise SystemExit(f"expected VIMRUNTIME={expected!r}, got {proc.stdout.strip()!r}")

        # A partial CMake build runtime (doc/ + syntax/vim/generated.vim, no syntax/syntax.vim or lua/)
        # must NOT be accepted by the <prefix>/runtime fallback.
        partial = Path(tmp) / "partial"
        (partial / "bin").mkdir(parents=True)
        (partial / "runtime/doc").mkdir(parents=True)
        (partial / "runtime/doc/help.txt").write_text("*help*\n")
        (partial / "runtime/syntax/vim").mkdir(parents=True)
        (partial / "runtime/syntax/vim/generated.vim").write_text("")
        partial_bin = partial / "bin" / "nvim"
        shutil.copy2(NVIM_BIN, partial_bin)
        partial_rt = str((partial / "runtime").resolve())
        proc = subprocess.run(
            [
                str(partial_bin),
                "--headless",
                "-u",
                "NONE",
                "-i",
                "NONE",
                "-n",
                "-c",
                'lua io.stdout:write(vim.uv.fs_realpath(vim.env.VIMRUNTIME or "") or (vim.env.VIMRUNTIME or "")); vim.cmd("qa!")',
            ],
            env=env,
            capture_output=True,
            text=True,
            timeout=20,
        )
        if proc.returncode != 0 or proc.stdout.strip() == partial_rt:
            sys.stderr.write(f"partial rc={proc.returncode} out={proc.stdout!r} err={proc.stderr!r}\n")
            raise SystemExit(f"partial runtime {partial_rt!r} must not be selected")


def main() -> None:
    verify_source_contract()
    verify_direct_binary_discovery()
    print("direct_binary_runtime_verify: ok")


if __name__ == "__main__":
    main()
