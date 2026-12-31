#!/usr/bin/env python3
"""Contract tests for scripts/crate_split.py and scripts/crate_split_manifest.json."""
# mode: static/fixture verification of the crate-split codemod, no editor launch

import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "crate_split.py"
MANIFEST = ROOT / "scripts" / "crate_split_manifest.json"


def run(cmd: list[str], cwd: Path, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=str(cwd), text=True, capture_output=True, check=check)


def test_repo_manifest_check_passes() -> None:
    assert SCRIPT.is_file(), f"Missing codemod script: {SCRIPT}"
    assert MANIFEST.is_file(), f"Missing manifest: {MANIFEST}"
    res = run([sys.executable, str(SCRIPT), "--check"], ROOT, check=False)
    assert res.returncode == 0, f"--check failed:\n{res.stdout}\n{res.stderr}"


def test_apply_is_idempotent_and_preserves_moved_bytes() -> None:
    with tempfile.TemporaryDirectory(prefix="crate-split-test-") as td:
        repo = Path(td)
        run(["git", "init", "-q"], repo)
        run(["git", "config", "user.email", "test@example.com"], repo)
        run(["git", "config", "user.name", "Test"], repo)

        (repo / "Cargo.toml").write_text(
            '[workspace]\nmembers = ["crates/core"]\ndefault-members = ["crates/core"]\nresolver = "3"\n'
        )
        (repo / "crates/core/src").mkdir(parents=True)
        (repo / "crates/core/Cargo.toml").write_text(
            '[package]\nname = "reovim-core"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n'
        )
        orig_content = "// untouched moved module\npub fn add(a: i32, b: i32) -> i32 { a + b }\n"
        (repo / "crates/core/src/demo.rs").write_text(orig_content)
        (repo / "crates/core/src/lib.rs").write_text("pub mod demo;\n")

        manifest = {
            "version": 1,
            "crates": [
                {
                    "id": "demo",
                    "layer": 0,
                    "name": "reovim-demo",
                    "dir": "crates/demo",
                    "track": "A",
                    "status": "planned",
                    "deps": [],
                    "reexport_aliases": [],
                    "pub_mods": ["demo"],
                    "modules": [
                        {
                            "src": "crates/core/src/demo.rs",
                            "dst": "crates/demo/src/demo.rs",
                            "moved": False,
                        }
                    ],
                }
            ],
        }
        (repo / "scripts").mkdir()
        mpath = repo / "scripts/crate_split_manifest.json"
        mpath.write_text(json.dumps(manifest, indent=2) + "\n")

        run(["git", "add", "."], repo)
        run(["git", "commit", "-q", "-m", "init"], repo)

        # First apply: moves file, creates crate skeleton, updates Cargo.toml
        res1 = run(
            [sys.executable, str(SCRIPT), "--root", str(repo), "apply", "demo"],
            repo,
            check=False,
        )
        assert res1.returncode == 0, f"apply failed:\n{res1.stdout}\n{res1.stderr}"

        dst = repo / "crates/demo/src/demo.rs"
        assert dst.is_file(), "moved file missing at dst"
        assert not (repo / "crates/core/src/demo.rs").exists(), "old file still at src"
        assert dst.read_text() == orig_content, "codemod edited moved file contents!"

        # Similarity check via git diff -M --cached
        diff_out = run(["git", "diff", "-M", "--cached", "--raw"], repo).stdout
        assert "R100" in diff_out, f"expected 100% rename similarity, got:\n{diff_out}"

        # Second apply: strictly idempotent
        snapshot_before = {
            p.relative_to(repo): p.read_bytes()
            for p in sorted(repo.rglob("*"))
            if p.is_file() and ".git" not in p.parts
        }
        res2 = run(
            [sys.executable, str(SCRIPT), "--root", str(repo), "apply", "demo"],
            repo,
            check=False,
        )
        assert res2.returncode == 0, f"second apply failed:\n{res2.stdout}\n{res2.stderr}"
        snapshot_after = {
            p.relative_to(repo): p.read_bytes()
            for p in sorted(repo.rglob("*"))
            if p.is_file() and ".git" not in p.parts
        }
        assert snapshot_before == snapshot_after, "second apply was not idempotent!"

        # --check passes on the resulting repo
        res_chk = run(
            [sys.executable, str(SCRIPT), "--root", str(repo), "--check"],
            repo,
            check=False,
        )
        assert res_chk.returncode == 0, f"--check failed after apply:\n{res_chk.stdout}\n{res_chk.stderr}"


def test_check_rejects_dag_cycle() -> None:
    with tempfile.TemporaryDirectory(prefix="crate-split-dag-") as td:
        repo = Path(td)
        (repo / "scripts").mkdir()
        bad_manifest = {
            "version": 1,
            "crates": [
                {
                    "id": "low",
                    "layer": 0,
                    "name": "reovim-low",
                    "dir": "crates/low",
                    "track": "A",
                    "status": "planned",
                    "deps": ["reovim-high"],
                    "reexport_aliases": [],
                    "pub_mods": [],
                    "modules": [],
                },
                {
                    "id": "high",
                    "layer": 1,
                    "name": "reovim-high",
                    "dir": "crates/high",
                    "track": "B",
                    "status": "planned",
                    "deps": [],
                    "reexport_aliases": [],
                    "pub_mods": [],
                    "modules": [],
                },
            ],
        }
        (repo / "scripts/crate_split_manifest.json").write_text(json.dumps(bad_manifest))
        res = run(
            [sys.executable, str(SCRIPT), "--root", str(repo), "--check"],
            repo,
            check=False,
        )
        assert res.returncode != 0, "expected --check to reject upward layer dependency"


def main() -> None:
    test_repo_manifest_check_passes()
    test_apply_is_idempotent_and_preserves_moved_bytes()
    test_check_rejects_dag_cycle()
    print("crate_split_lever_verify: OK")


if __name__ == "__main__":
    main()
