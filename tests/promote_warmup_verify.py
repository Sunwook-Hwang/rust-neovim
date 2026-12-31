#!/usr/bin/env python3
"""Verify scripts/promote.py warms the published binary without VIMRUNTIME, output leaks, or failure propagation."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROMOTE = ROOT / "scripts/promote.py"


def _init_fixture_repo(repo: Path) -> None:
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


def _make_fake_build(build_dir: Path, script_body: str) -> None:
    (build_dir / "bin").mkdir(parents=True, exist_ok=True)
    (build_dir / "lib").mkdir(parents=True, exist_ok=True)
    (build_dir / "runtime/doc").mkdir(parents=True, exist_ok=True)
    nvim = build_dir / "bin/nvim"
    nvim.write_text(script_body)
    nvim.chmod(0o755)
    (build_dir / "runtime/doc/tags").write_text("tags\n")
    jit = build_dir / "runtime/lua/jit"
    jit.mkdir(parents=True, exist_ok=True)
    for name in ("bc.lua", "p.lua", "v.lua", "vmdef.lua"):
        (jit / name).write_text("-- LuaJIT fixture\n")
    helper = build_dir / "bin/rvim-pty-helper"
    helper.write_text("#!/bin/sh\n")
    helper.chmod(0o755)


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-promote-warmup-") as tmp:
        repo = Path(tmp) / "repo"
        log_file = Path(tmp) / "warmup.log"
        _init_fixture_repo(repo)

        # 1. Warmup runs the published stable binary, strips VIMRUNTIME, and hides stdout/stderr.
        empty_cfg = Path(tmp) / "empty_cfg"
        empty_cfg.mkdir()
        _make_fake_build(
            repo / "build/reovim",
            f"#!/bin/sh\n"
            f'printf "%s\\t%s\\t%s\\n" "$0" "$*" "${{VIMRUNTIME:-UNSET}}" >> "{log_file}"\n'
            f'echo "NOISY_STDOUT"\n'
            f'echo "NOISY_STDERR" >&2\n',
        )
        env = {k: v for k, v in os.environ.items() if k not in ("REOVIM_USE_PGO", "NVIM_APPNAME")}
        env["VIMRUNTIME"] = "/should/not/leak"
        env["XDG_CONFIG_HOME"] = str(empty_cfg)
        proc = subprocess.run(
            [sys.executable, str(repo / "scripts/promote.py")],
            cwd=repo,
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        assert "NOISY_STDOUT" not in proc.stdout, proc.stdout
        assert "NOISY_STDERR" not in proc.stderr, proc.stderr
        assert "Verified development snapshot published to rvim." in proc.stdout

        rows = [line.split("\t") for line in log_file.read_text().splitlines()]
        assert len(rows) == 1, rows
        assert rows[0][0].endswith("build/stable/bin/nvim"), rows[0][0]
        assert rows[0][1] == "--clean -u NONE -i NONE --headless +qa", rows[0][1]
        assert rows[0][2] == "UNSET", f"VIMRUNTIME leaked into warmup: {rows[0][2]}"
        # The release packages have the terminal helper beside the editor; so has the promoted build.
        assert os.access(repo / "build/stable/bin/rvim-pty-helper", os.X_OK)

        # 2. Warmup failure (non-zero exit) must not fail promote.py.
        _make_fake_build(
            repo / "build/reovim",
            "#!/bin/sh\necho FAIL_OUT\necho FAIL_ERR >&2\nexit 42\n",
        )
        proc2 = subprocess.run(
            [sys.executable, str(repo / "scripts/promote.py")],
            cwd=repo,
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        assert "FAIL_OUT" not in proc2.stdout, proc2.stdout
        assert "FAIL_ERR" not in proc2.stderr, proc2.stderr
        assert "Verified development snapshot published to rvim." in proc2.stdout

    print("promote_warmup_verify: ok")


if __name__ == "__main__":
    main()
