#!/usr/bin/env python3
# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""Verify scripts/setup.py historical patch reconciliation and worktree isolation."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SETUP_SCRIPT = ROOT / "scripts/setup.py"
sys.path.insert(0, str(ROOT / "scripts"))
import setup as setup_mod  # noqa: E402

PATCH_V1 = """\
diff --git a/src/foo.txt b/src/foo.txt
--- a/src/foo.txt
+++ b/src/foo.txt
@@ -1,3 +1,4 @@
 line1
+patch_v1
 line2
 line3
"""

PATCH_V2 = """\
diff --git a/src/foo.txt b/src/foo.txt
--- a/src/foo.txt
+++ b/src/foo.txt
@@ -1,3 +1,4 @@
 line1
+patch_v2
 line2
 line3
"""

UPSTREAM_FOO = "line1\nline2\nline3\n"


def _git(repo: Path, *args: str) -> str:
    return subprocess.check_output(["git", "-C", str(repo), *args], text=True).strip()


def _init_fixture_repo(repo: Path) -> None:
    repo.mkdir(parents=True)
    _git(repo, "init", "-q")
    _git(repo, "config", "user.name", "Test")
    _git(repo, "config", "user.email", "test@example.invalid")
    (repo / "scripts").mkdir()
    shutil.copy2(SETUP_SCRIPT, repo / "scripts/setup.py")
    (repo / "patches").mkdir()
    (repo / "patches/rust-core.patch").write_text(PATCH_V1)
    _git(repo, "add", "scripts/setup.py", "patches/rust-core.patch")
    _git(repo, "commit", "-qm", "v1 patch")


def _seed_upstream(repo: Path, content: str = UPSTREAM_FOO) -> Path:
    src = repo / "upstream/neovim"
    (src / "src").mkdir(parents=True, exist_ok=True)
    (src / ".upstream-revision").write_text(setup_mod.REVISION + "\n")
    (src / "src/foo.txt").write_text(content)
    return src


def _run_setup(repo: Path, expect_ok: bool = True) -> subprocess.CompletedProcess[str]:
    res = subprocess.run(
        [sys.executable, str(repo / "scripts/setup.py")],
        cwd=repo,
        capture_output=True,
        text=True,
    )
    if expect_ok:
        assert res.returncode == 0, f"setup.py failed: {res.stdout}\n{res.stderr}"
    else:
        assert res.returncode != 0, f"setup.py unexpectedly succeeded: {res.stdout}"
    return res


def test_clean_apply_and_idempotency() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-setup-clean-") as tmp:
        repo = Path(tmp) / "repo"
        _init_fixture_repo(repo)
        src = _seed_upstream(repo)

        r1 = _run_setup(repo)
        assert "src/foo.txt" in r1.stdout
        assert "patch_v1" in (src / "src/foo.txt").read_text()

        r2 = _run_setup(repo)
        assert "already has the Rust core patch" in r2.stdout


def test_reconcile_older_and_newer_patch_via_git_history() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-setup-hist-") as tmp:
        repo = Path(tmp) / "repo"
        _init_fixture_repo(repo)
        src = _seed_upstream(repo)
        _run_setup(repo)
        assert "patch_v1" in (src / "src/foo.txt").read_text()

        # Upgrade patch to v2 in git history; setup.py must revert v1 and apply v2.
        (repo / "patches/rust-core.patch").write_text(PATCH_V2)
        _git(repo, "add", "patches/rust-core.patch")
        _git(repo, "commit", "-qm", "v2 patch")
        r_up = _run_setup(repo)
        assert "Reverted previous Rust core patch revision" in r_up.stdout
        assert "patch_v2" in (src / "src/foo.txt").read_text()
        assert "patch_v1" not in (src / "src/foo.txt").read_text()

        # Create a side branch with v1; even if upstream has v2 (from another ref),
        # setup.py must find v2 via `git log --all`, revert it, and apply v1.
        _git(repo, "checkout", "-q", "-b", "old-branch", "HEAD~1")
        r_down = _run_setup(repo)
        assert "Reverted previous Rust core patch revision" in r_down.stdout
        assert "patch_v1" in (src / "src/foo.txt").read_text()
        assert "patch_v2" not in (src / "src/foo.txt").read_text()


def test_unknown_conflict_leaves_source_untouched() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-setup-conflict-") as tmp:
        repo = Path(tmp) / "repo"
        _init_fixture_repo(repo)
        corrupted = "line1\nunrelated_manual_edit\nline2\nline3\n"
        src = _seed_upstream(repo, content=corrupted)

        res = _run_setup(repo, expect_ok=False)
        assert "src/foo.txt" in res.stderr
        assert "historical revision" in res.stderr
        assert "make setup" in res.stderr
        assert (src / "src/foo.txt").read_text() == corrupted


def test_symlink_replaced_with_worktree_local_copy() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-setup-symlink-") as tmp:
        root = Path(tmp)
        main_repo = root / "main"
        wt_repo = root / "wt"
        _init_fixture_repo(main_repo)
        main_src = _seed_upstream(main_repo)
        _run_setup(main_repo)

        # Create a second repo with v2 patch whose upstream/neovim is a symlink to main's upstream.
        _init_fixture_repo(wt_repo)
        (wt_repo / "patches/rust-core.patch").write_text(PATCH_V2)
        _git(wt_repo, "add", "patches/rust-core.patch")
        _git(wt_repo, "commit", "-qm", "v2 patch")
        (wt_repo / "upstream").mkdir()
        (wt_repo / "upstream/neovim").symlink_to(main_src)

        r = _run_setup(wt_repo)
        assert "Replaced shared upstream/neovim symlink" in r.stdout
        assert not (wt_repo / "upstream/neovim").is_symlink()
        assert "patch_v2" in (wt_repo / "upstream/neovim/src/foo.txt").read_text()
        # Main repo's upstream/neovim MUST remain untouched at patch_v1.
        assert "patch_v1" in (main_src / "src/foo.txt").read_text()
        assert "patch_v2" not in (main_src / "src/foo.txt").read_text()


def test_linked_worktree_copies_isolated_upstream_without_network() -> None:
    with tempfile.TemporaryDirectory(prefix="rvi-setup-wt-") as tmp:
        root = Path(tmp)
        main_repo = root / "main"
        wt_repo = root / "wt"
        _init_fixture_repo(main_repo)
        main_src = _seed_upstream(main_repo)
        _run_setup(main_repo)

        _git(main_repo, "worktree", "add", "-q", "-b", "feat", str(wt_repo))
        (wt_repo / "patches/rust-core.patch").write_text(PATCH_V2)
        _git(wt_repo, "add", "patches/rust-core.patch")
        _git(wt_repo, "commit", "-qm", "v2 in worktree")

        r = _run_setup(wt_repo)
        assert "Copied pinned Neovim source from main worktree" in r.stdout
        assert not (wt_repo / "upstream/neovim").is_symlink()
        assert "patch_v2" in (wt_repo / "upstream/neovim/src/foo.txt").read_text()
        assert "patch_v1" in (main_src / "src/foo.txt").read_text()


def main() -> None:
    test_clean_apply_and_idempotency()
    test_reconcile_older_and_newer_patch_via_git_history()
    test_unknown_conflict_leaves_source_untouched()
    test_symlink_replaced_with_worktree_local_copy()
    test_linked_worktree_copies_isolated_upstream_without_network()
    print("setup_patch_sync_verify: ok")


if __name__ == "__main__":
    main()
