#!/usr/bin/env python3
"""The launch command is `rvim`; `rvi` survives one release as a symlink to it.

Checks the layout `scripts/package-portable.py` produces (dry run with stub tools), the
release metadata gate on that package as a directory and as a tarball, the repo-root
development launchers, and that no current-facing file still invokes `rvi` as the command.
See docs/fixes/launch-command-rvim.md.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from portable_package_launcher import _setup_fixture  # noqa: E402

# Files a user or release reads or runs today. Historical records (docs/benchmarks,
# docs/fixes, docs/performance, ...) keep `rvi` as written.
CURRENT_FACING = [
    "Makefile",
    "README.md",
    "docs/building.md",
    "docs/project.md",
    "docs/portable-release-notes.md",
    "scripts/build-portable.sh",
    "scripts/package-portable.py",
    "scripts/promote.py",
    "scripts/replace-linux-package.sh",
    "scripts/verify-release-metadata.py",
    "tests/portable_config_verify.py",
    "tests/benchmarks/flash-release/README.md",
    *sorted(p.relative_to(ROOT).as_posix() for p in (ROOT / ".github/workflows").glob("*.yml")),
    *sorted(p.relative_to(ROOT).as_posix() for p in (ROOT / "runtime/doc").glob("*.txt")),
]
# Internal cargo names stay `rvi`: the `crates/rvi` package and its `target/**/rvi` binary.
INTERNAL = re.compile(r"target/[\w./$()-]*|-p rvi\b|crates/rvi")
OLD_COMMAND = re.compile(r"(?<![\w-])rvi(?![\w-])")


def fail(msg: str) -> None:
    print(f"FAIL: {msg}", file=sys.stderr)
    raise SystemExit(1)


def check_package_layout(base: Path) -> Path:
    """Run package-portable.py on a stub package; `./rvim` and `./rvi` must both run its editor."""
    tools = base / "tools"
    tools.mkdir()
    (tools / "otool").write_text("#!/bin/sh\necho 'bin:'\necho '  /usr/lib/libSystem.B.dylib (compat)'\n")
    (tools / "codesign").write_text("#!/bin/sh\nexit 0\n")
    for tool in tools.iterdir():
        tool.chmod(0o755)
    project = base / "project"
    package = _setup_fixture(project)
    (package / "usr/share/nvim/runtime").mkdir(parents=True)
    (package / "rvi").symlink_to("usr/bin/nvim")  # the pre-rename layout is replaced
    env = os.environ | {"PATH": f"{tools}{os.pathsep}{os.environ['PATH']}", "RELEASE_TAG": "v0.3.5"}
    for _ in range(2):  # re-packaging the same directory converges
        subprocess.run([sys.executable, "scripts/package-portable.py", "macos-arm64", str(package)],
                       cwd=project, env=env, check=True)
    for name, target in (("rvim", "usr/bin/nvim"), ("rvi", "rvim")):
        if not (package / name).is_symlink() or os.readlink(package / name) != target:
            fail(f"package {name} is not a symlink to {target}")
    editor = package / "usr/bin/nvim"
    editor.write_text("#!/bin/sh\necho editor-ran\n")
    editor.chmod(0o755)
    for name in ("rvim", "rvi"):
        out = subprocess.run([str(package / name)], capture_output=True, text=True, check=True).stdout
        if out.strip() != "editor-ran":
            fail(f"./{name} did not run the editor: {out!r}")
    meta = json.loads((package / "RELEASE.json").read_text())
    if meta.get("launcher") != "rvim":
        fail(f"RELEASE.json launcher is {meta.get('launcher')!r}, want 'rvim'")
    readme = (package / "README.txt").read_text()
    if "./rvim" not in readme or "deprecated" not in readme:
        fail(f"package README.txt does not name ./rvim and the deprecated ./rvi:\n{readme}")
    return package


def verify_metadata(artifact: Path, commit: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(ROOT / "scripts/verify-release-metadata.py"), "--artifact", str(artifact),
         "--expected-commit", commit, "--allow-older-than-head"],
        capture_output=True, text=True,
    )


def check_release_gate(package: Path) -> None:
    meta = json.loads((package / "RELEASE.json").read_text())
    tarball = package.parent / "pkg.tar.gz"
    with tarfile.open(tarball, "w:gz") as tf:
        tf.add(package, arcname=package.name)
    for artifact in (package, tarball):
        res = verify_metadata(artifact, meta["commit"])
        if res.returncode != 0:
            fail(f"release gate rejected the rvim layout ({artifact.name}): {res.stderr}")

    # The pre-rename layout must not pass: `rvi` as the launcher, no `rvim`.
    (package / "rvim").unlink()
    (package / "rvi").unlink()
    (package / "rvi").symlink_to("usr/bin/nvim")
    (package / "RELEASE.json").write_text(json.dumps(meta | {"launcher": "rvi"}))
    res = verify_metadata(package, meta["commit"])
    if res.returncode == 0 or "rvim" not in res.stderr:
        fail(f"release gate accepted the old rvi layout: rc={res.returncode} {res.stderr}")


def check_repo_launchers() -> None:
    want = {"rvim": "build/stable/bin/nvim", "rvi": "rvim"}
    for name, target in want.items():
        out = subprocess.run(["git", "-C", str(ROOT), "ls-files", "-s", "--", name],
                             capture_output=True, text=True, check=True).stdout.split()
        if not out or out[0] != "120000":
            fail(f"repo-root {name} is not a tracked symlink: {out}")
        blob = subprocess.run(["git", "-C", str(ROOT), "cat-file", "-p", out[1]],
                              capture_output=True, text=True, check=True).stdout
        if blob != target:
            fail(f"repo-root {name} -> {blob!r}, want {target!r}")


def check_no_old_command() -> None:
    hits = []
    for rel in CURRENT_FACING:
        for lineno, line in enumerate((ROOT / rel).read_text(encoding="utf-8").splitlines(), 1):
            if re.search("deprecat", line, re.IGNORECASE):
                continue  # the one-release deprecation notice names `rvi` on purpose
            if OLD_COMMAND.search(INTERNAL.sub("", line)):
                hits.append(f"{rel}:{lineno}: {line.strip()}")
    if hits:
        fail("current-facing files still use `rvi` as the command:\n  " + "\n  ".join(hits))


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="launch-command-rvim-") as td:
        package = check_package_layout(Path(td).resolve())
        check_release_gate(package)
    check_repo_launchers()
    check_no_old_command()
    print("OK: rvim launcher (package + repo root), rvi -> rvim alias, release gate, no current-facing rvi command")


if __name__ == "__main__":
    main()
