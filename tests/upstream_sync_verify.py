#!/usr/bin/env python3
"""scripts/upstream_sync.py: --check catches drift, update does a 3-way merge.

Runs offline on small synthetic trees under a temp dir, then runs --check on
the real repo.
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SYNC = ROOT / "scripts/upstream_sync.py"


def sync(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run([sys.executable, str(SYNC), *args], text=True, capture_output=True)


def write_tree(base: Path, files: dict[str, str]) -> Path:
    for rel, text in files.items():
        path = base / "runtime" / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return base / "runtime"


def expect(cond: bool, what: str, proc: subprocess.CompletedProcess[str] | None = None) -> None:
    if not cond:
        detail = f"\n{proc.stdout}{proc.stderr}" if proc else ""
        raise SystemExit(f"upstream_sync_verify: FAIL: {what}{detail}")


def main() -> int:
    with tempfile.TemporaryDirectory() as tmp_raw:
        tmp = Path(tmp_raw)
        base = write_tree(tmp / "base", {
            "plugin/a.vim": "a1\na2\na3\n",
            "lua/b.lua": "b1\nb2\nb3\nb4\n",
            "doc/c.txt": "c\n",
            "CMakeLists.txt": "build glue\n",
        })
        new = write_tree(tmp / "new", {
            "plugin/a.vim": "a1\na2 new\na3\n",
            "lua/b.lua": "b1\nb2\nb3\nb4 new\n",
            "doc/d.txt": "d\n",
            "CMakeLists.txt": "build glue 2\n",
        })
        repo = tmp / "repo"
        write_tree(repo, {"doc/rvim.txt": "repo owned\n"})

        proc = sync("--root", str(repo), "generate", "--source", str(base), "--rev", "base0", "--tag", "t0")
        expect(proc.returncode == 0, "generate from base", proc)
        expect(not (repo / "runtime/CMakeLists.txt").exists(), "excluded file not copied")
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 0, "clean tree passes --check", proc)

        lua = repo / "runtime/lua/b.lua"
        lua.write_text("b1 local\nb2\nb3\nb4\n")
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 1 and "lua/b.lua" in proc.stdout, "--check fails on an undeclared edit", proc)

        proc = sync("--root", str(repo), "record", "lua/b.lua", "--reason", "test change")
        expect(proc.returncode == 0, "record a local modification", proc)
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 0, "declared local modification passes --check", proc)

        lua.write_text("b1 local again\nb2\nb3\nb4\n")
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 1, "--check fails when a declared local file changes again", proc)
        lua.write_text("b1 local\nb2\nb3\nb4\n")

        (repo / "runtime/doc/extra.txt").write_text("x\n")
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 1 and "doc/extra.txt" in proc.stdout, "--check fails on an extra file", proc)
        (repo / "runtime/doc/extra.txt").unlink()

        proc = sync("--root", str(repo), "update", "--rev", "new0", "--base-dir", str(base), "--new-dir", str(new))
        expect(proc.returncode == 0, "3-way update", proc)
        rt = repo / "runtime"
        expect((rt / "plugin/a.vim").read_text() == "a1\na2 new\na3\n", "unmodified file takes upstream")
        expect(lua.read_text() == "b1 local\nb2\nb3\nb4 new\n", "local modification merged with upstream change")
        expect(not (rt / "doc/c.txt").exists(), "file deleted upstream is removed")
        expect((rt / "doc/d.txt").read_text() == "d\n", "file added upstream is added")
        expect((rt / "doc/rvim.txt").read_text() == "repo owned\n", "repo-owned rvim help untouched")
        manifest = tomllib.loads((repo / "third_party/neovim/UPSTREAM.toml").read_text())
        expect(manifest["upstream"]["revision"] == "new0", "manifest revision moves to the new rev")
        expect(list(manifest["local_modifications"]) == ["lua/b.lua"], "local modification still declared")
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 0, "--check passes after update", proc)

        conflict_new = write_tree(tmp / "conflict", {
            "plugin/a.vim": "a1\na2 new\na3\n",
            "lua/b.lua": "b1 upstream\nb2\nb3\nb4 new\n",
            "doc/d.txt": "d\n",
        })
        before = lua.read_text()
        proc = sync("--root", str(repo), "update", "--rev", "c0", "--base-dir", str(new), "--new-dir", str(conflict_new))
        expect(proc.returncode == 1 and "conflict" in proc.stdout and "lua/b.lua" in proc.stdout,
               "overlapping edits report a conflict", proc)
        expect("<<<<<<<" in lua.read_text() and lua.read_text() != before, "conflict markers written")
        manifest = tomllib.loads((repo / "third_party/neovim/UPSTREAM.toml").read_text())
        expect(manifest["upstream"]["revision"] == "c0", "manifest moves to the new rev")
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 1 and "unresolved" in proc.stdout, "--check fails while a conflict is open", proc)
        lua.write_text("b1 local and upstream\nb2\nb3\nb4 new\n")
        proc = sync("--root", str(repo), "record", "lua/b.lua", "--reason", "test change")
        expect(proc.returncode == 0, "record the resolved file", proc)
        proc = sync("--root", str(repo), "--check")
        expect(proc.returncode == 0, "--check passes once the conflict is recorded", proc)

    proc = sync("--check")
    expect(proc.returncode == 0, "repo runtime/ matches third_party/neovim/UPSTREAM.toml", proc)
    print("upstream_sync_verify: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
