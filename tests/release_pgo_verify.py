#!/usr/bin/env python3
"""Verify opt-in PGO wiring across promote.py, Makefile, build_pgo.py, and build-portable.sh."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROMOTE = ROOT / "scripts/promote.py"
BUILD_PGO = ROOT / "scripts/build_pgo.py"
BUILD_PORTABLE = ROOT / "scripts/build-portable.sh"
MAKEFILE = ROOT / "Makefile"


def verify_static_contracts() -> None:
    mk = MAKEFILE.read_text()
    assert "release-pgo: build-pgo" in mk
    assert "python3 scripts/promote.py --pgo" in mk

    env_clean = {k: v for k, v in os.environ.items() if k != "REOVIM_USE_PGO"}
    # Development `make promote` defaults to non-PGO; REOVIM_USE_PGO=1 opts in.
    promote_def = subprocess.check_output(["make", "-n", "promote"], cwd=ROOT, env=env_clean, text=True)
    assert "scripts/promote.py" in promote_def and "--pgo" not in promote_def, promote_def
    promote_pgo = subprocess.check_output(
        ["make", "-n", "promote", "REOVIM_USE_PGO=1"], cwd=ROOT, env=env_clean, text=True
    )
    assert "scripts/promote.py --pgo" in promote_pgo, promote_pgo

    # Release `make release` defaults to PGO; REOVIM_USE_PGO=0 disables it.
    release_def = subprocess.check_output(["make", "-n", "release"], cwd=ROOT, env=env_clean, text=True)
    assert "build-pgo" in release_def and "scripts/promote.py --pgo" in release_def, release_def
    release_off = subprocess.check_output(
        ["make", "-n", "release", "REOVIM_USE_PGO=0"], cwd=ROOT, env=env_clean, text=True
    )
    assert "scripts/promote.py" in release_off and "--pgo" not in release_off, release_off

    sh = BUILD_PORTABLE.read_text()
    assert "default_pgo=0" in sh and "default_pgo=1" in sh
    assert "use_pgo=${REOVIM_USE_PGO:-$default_pgo}" in sh, (
        "build-portable.sh must default REOVIM_USE_PGO per platform (macos=1, linux=0)"
    )
    assert "python3 scripts/build_pgo.py" in sh
    assert 'extra_linker_flags="-Wl,--enable-new-dtags -Wl,-rpath,\\$ORIGIN/../lib"' in sh, (
        "Linux PGO path in build-portable.sh must forward -Wl,--enable-new-dtags and $ORIGIN/../lib RUNPATH"
    )
    assert '--extra-linker-flags "$extra_linker_flags"' in sh, (
        "Linux PGO path in build-portable.sh must pass extra_linker_flags to build_pgo.py"
    )

    for abi_test in (ROOT / "tests/render_core_layout.py", ROOT / "tests/historical_blob_equal_abi.py"):
        text = abi_test.read_text()
        assert "REOVIM_BUILD_DIR" in text and "--build-dir" in text, f"{abi_test} must accept REOVIM_BUILD_DIR/--build-dir"

    help_out = subprocess.check_output([sys.executable, str(BUILD_PGO), "--help"], text=True)
    for flag in ("--prefix-path", "--install-prefix", "--install-libdir", "--extra-linker-flags", "--cmake-arg", "--pty-timeout"):
        assert flag in help_out, f"missing {flag} in build_pgo.py --help"

    workflow = (ROOT / ".github/workflows/portable-release.yml").read_text()
    assert "workflow_dispatch:" in workflow and "pull_request" not in workflow, "a release starts by hand only"
    assert "rustc -vV" in workflow and "llvm@${llvm_major}" in workflow
    assert 'LLVM_PROFDATA="$(brew --prefix llvm)/bin/llvm-profdata"' not in workflow, (
        "portable-release.yml must not hard-pin unversioned Homebrew llvm into LLVM_PROFDATA"
    )

    smoke = (ROOT / "tests/portable_smoke.lua").read_text()
    assert "vim.env.ARGV0 == nil" in smoke
    assert "LD_LIBRARY_PATH" in smoke
    assert "pty = true" in smoke


def _make_fake_build(build_dir: Path, marker: str) -> None:
    (build_dir / "bin").mkdir(parents=True)
    (build_dir / "lib").mkdir(parents=True)
    (build_dir / "runtime/doc").mkdir(parents=True)
    nvim = build_dir / "bin/nvim"
    nvim.write_text(f"#!/bin/sh\necho {marker}\n")
    nvim.chmod(0o755)
    (build_dir / "runtime/doc/tags").write_text("tags\n")
    jit = build_dir / "runtime/lua/jit"
    jit.mkdir(parents=True)
    for name in ("bc.lua", "p.lua", "v.lua", "vmdef.lua"):
        (jit / name).write_text("-- LuaJIT fixture\n")


def verify_promote_selection() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-promote-pgo-") as tmp:
        repo = Path(tmp) / "repo"
        (repo / "scripts").mkdir(parents=True)
        (repo / "runtime/lua").mkdir(parents=True)
        (repo / "runtime/syntax").mkdir(parents=True)
        (repo / "runtime/syntax/syntax.vim").write_text("")
        shutil.copy2(PROMOTE, repo / "scripts/promote.py")
        # The fake nvim cannot run :helptags; install_rvim_help.py has its own test.
        (repo / "scripts/install_rvim_help.py").write_text("import sys\nsys.exit(0)\n")
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        subprocess.run(
            [
                "git",
                "-C",
                str(repo),
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--allow-empty",
                "-qm",
                "fixture",
            ],
            check=True,
        )

        _make_fake_build(repo / "build/reovim", "STANDARD")

        # 1. Default promote picks build/reovim.
        env_off = {k: v for k, v in os.environ.items() if k != "REOVIM_USE_PGO"}
        subprocess.run([sys.executable, str(repo / "scripts/promote.py")], cwd=repo, env=env_off, check=True)
        assert "STANDARD" in (repo / "build/stable/bin/nvim").read_text()
        assert not (repo / "build/stable/BUILD_MODE").exists()

        # 2. --pgo fails cleanly when build/reovim-pgo is missing.
        fail = subprocess.run(
            [sys.executable, str(repo / "scripts/promote.py"), "--pgo"],
            cwd=repo,
            env=env_off,
            capture_output=True,
            text=True,
        )
        assert fail.returncode != 0 and "reovim-pgo" in fail.stderr, fail.stderr

        # 3. --pgo promotes build/reovim-pgo when present.
        _make_fake_build(repo / "build/reovim-pgo", "PGO")
        subprocess.run(
            [sys.executable, str(repo / "scripts/promote.py"), "--pgo"],
            cwd=repo,
            env=env_off,
            check=True,
        )
        assert "PGO" in (repo / "build/stable/bin/nvim").read_text()
        assert (repo / "build/stable/BUILD_MODE").read_text().strip() == "pgo"

        # 4. REOVIM_USE_PGO=1 also promotes build/reovim-pgo.
        subprocess.run(
            [sys.executable, str(repo / "scripts/promote.py")],
            cwd=repo,
            env=env_off | {"REOVIM_USE_PGO": "1"},
            check=True,
        )
        assert "PGO" in (repo / "build/stable/bin/nvim").read_text()


def main() -> None:
    verify_static_contracts()
    verify_promote_selection()
    print("release_pgo_verify: ok")


if __name__ == "__main__":
    main()
