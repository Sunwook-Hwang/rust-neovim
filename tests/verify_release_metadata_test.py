#!/usr/bin/env python3
"""Unit & integration tests for scripts/verify-release-metadata.py."""

from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts/verify-release-metadata.py"

spec = importlib.util.spec_from_file_location("verify_release_metadata", SCRIPT)
assert spec is not None and spec.loader is not None
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


def make_tarball(src_dir: Path, tar_path: Path, root_name: str = "rust-neovim-macos-arm64") -> None:
    with tarfile.open(tar_path, "w:gz") as tf:
        for item in sorted(src_dir.rglob("*")):
            rel = item.relative_to(src_dir).as_posix()
            tf.add(item, arcname=f"{root_name}/{rel}")


def init_git_repo(repo_dir: Path) -> tuple[str, int]:
    repo_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-q", str(repo_dir)], check=True)
    subprocess.run(
        [
            "git",
            "-C",
            str(repo_dir),
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "release fixture",
        ],
        check=True,
    )
    return mod.git_head_info(repo_dir)


def add_launchers(pkg: Path) -> None:
    (pkg / "rvim").symlink_to("usr/bin/nvim")
    (pkg / "rvi").symlink_to("rvim")


def valid_metadata(sha: str) -> dict:
    return {
        "tag": "v0.3.0",
        "version": "v0.3.0",
        "channel": "stable",
        "experimental": False,
        "package_revision": sha,
        "source_revision": sha,
        "platform": "macos-arm64",
        "features": ["rust-core"],
        "launcher": "rvim",
    }


def main() -> int:
    with tempfile.TemporaryDirectory(prefix="verify-release-meta-test-") as td:
        base = Path(td).resolve()
        repo = base / "repo"
        sha, head_ts = init_git_repo(repo)
        old_sha = "9e1699b2dbfff559b21459f1a61753b6f90761e3"

        # 1. Valid directory and tarball pass
        pkg = base / "pkg_ok"
        pkg.mkdir()
        (pkg / "RELEASE.json").write_text(json.dumps(valid_metadata(sha)), encoding="utf-8")
        (pkg / "REVISION").write_text(f"{sha}\n", encoding="utf-8")
        add_launchers(pkg)
        os.utime(pkg / "RELEASE.json", (head_ts + 5, head_ts + 5))

        tar_ok = base / "rust-neovim-macos-arm64.tar.gz"
        make_tarball(pkg, tar_ok)

        for artifact in (pkg, tar_ok):
            res = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT),
                    "--artifact",
                    str(artifact),
                    "--repo",
                    str(repo),
                    "--expected-version",
                    "v0.3.0",
                    "--expected-channel",
                    "stable",
                    "--expected-experimental",
                    "false",
                    "--expected-feature",
                    "rust-core",
                    "--expected-platform",
                    "macos-arm64",
                ],
                capture_output=True,
                text=True,
            )
            assert res.returncode == 0, f"expected PASS for {artifact}: {res.stderr}"

        # 2. v0.2.1 regression: leaked experimental channel / flag / tag must fail
        for field, bad_val in (
            ("experimental", True),
            ("channel", "experimental"),
            ("tag", "v0.1.0-experimental.18"),
            ("approval", "Requested experimental release"),
        ):
            bad_dir = base / f"pkg_exp_{field}"
            bad_dir.mkdir()
            meta = valid_metadata(sha)
            meta[field] = bad_val
            (bad_dir / "RELEASE.json").write_text(json.dumps(meta), encoding="utf-8")
            os.utime(bad_dir / "RELEASE.json", (head_ts + 5, head_ts + 5))
            _, errs = mod.validate_metadata(
                bad_dir,
                expected_version="v0.3.0",
                expected_commit=sha,
                head_timestamp=head_ts,
                expected_experimental=False,
            )
            assert errs, f"expected failure for leaked {field}={bad_val!r}"

        # 3. Stale commit / source_revision / REVISION mismatch must fail
        stale_rev_dir = base / "pkg_stale_rev"
        stale_rev_dir.mkdir()
        meta = valid_metadata(sha)
        meta["source_revision"] = old_sha
        (stale_rev_dir / "RELEASE.json").write_text(json.dumps(meta), encoding="utf-8")
        (stale_rev_dir / "REVISION").write_text(f"{old_sha}\n", encoding="utf-8")
        os.utime(stale_rev_dir / "RELEASE.json", (head_ts + 5, head_ts + 5))
        _, errs = mod.validate_metadata(
            stale_rev_dir,
            expected_version="v0.3.0",
            expected_commit=sha,
            head_timestamp=head_ts,
        )
        assert any("source_revision" in e for e in errs), errs
        assert any("REVISION" in e for e in errs), errs

        # 4. Stale staging files (*.bak, RELEASE.json.old, duplicate RELEASE.json) must fail
        stale_files_dir = base / "pkg_stale_files"
        (stale_files_dir / "sub").mkdir(parents=True)
        (stale_files_dir / "RELEASE.json").write_text(
            json.dumps(valid_metadata(sha)), encoding="utf-8"
        )
        (stale_files_dir / "RELEASE.json.bak").write_text("old", encoding="utf-8")
        (stale_files_dir / "sub/RELEASE.json").write_text(
            json.dumps(valid_metadata(old_sha)), encoding="utf-8"
        )
        os.utime(stale_files_dir / "RELEASE.json", (head_ts + 5, head_ts + 5))
        tar_stale = base / "stale.tar.gz"
        make_tarball(stale_files_dir, tar_stale)
        _, errs = mod.validate_metadata(
            tar_stale,
            expected_version="v0.3.0",
            expected_commit=sha,
            head_timestamp=head_ts,
        )
        assert any("stale staging files" in e for e in errs), errs
        assert any("multiple RELEASE.json" in e for e in errs), errs

        # 5. Stale RELEASE.json mtime older than HEAD commit timestamp must fail
        old_mtime_dir = base / "pkg_old_mtime"
        old_mtime_dir.mkdir()
        (old_mtime_dir / "RELEASE.json").write_text(
            json.dumps(valid_metadata(sha)), encoding="utf-8"
        )
        os.utime(old_mtime_dir / "RELEASE.json", (head_ts - 3600, head_ts - 3600))
        _, errs = mod.validate_metadata(
            old_mtime_dir,
            expected_version="v0.3.0",
            expected_commit=sha,
            head_timestamp=head_ts,
        )
        assert any("older than HEAD" in e for e in errs), errs

        # 6. Missing expected feature must fail
        _, errs = mod.validate_metadata(
            pkg,
            expected_version="v0.3.0",
            expected_commit=sha,
            head_timestamp=head_ts,
            expected_features=["rust-core", "nonexistent-feature"],
        )
        assert any("missing expected features" in e for e in errs), errs

        # 7. PR #921 package-portable.py schema (channel=release, RELEASE_TAG env, no version/features)
        pkg_921 = base / "pkg_921"
        pkg_921.mkdir()
        meta_921 = {
            "channel": "release",
            "branch": "main",
            "source_revision": sha,
            "package_revision": sha,
            "upstream_revision": "5885a30e1e1225349079e7a1c4a3848aa8e43e42",
            "launcher": "rvim",
            "platform": "macos-arm64",
            "runtime": "macOS system libraries",
            "tag": "v0.3.0",
        }
        (pkg_921 / "RELEASE.json").write_text(json.dumps(meta_921), encoding="utf-8")
        add_launchers(pkg_921)
        os.utime(pkg_921 / "RELEASE.json", (head_ts + 5, head_ts + 5))
        res_921 = subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                "--artifact",
                str(pkg_921),
                "--repo",
                str(repo),
                "--expected-channel",
                "release",
                "--expected-platform",
                "macos-arm64",
            ],
            env=dict(os.environ, RELEASE_TAG="v0.3.0"),
            capture_output=True,
            text=True,
        )
        assert res_921.returncode == 0, f"expected PASS for #921 schema: {res_921.stderr}"

        # 8. Missing source_revision and stale legacy v0.1.0-experimental keys must fail
        pkg_legacy = base / "pkg_legacy"
        pkg_legacy.mkdir()
        meta_legacy = dict(meta_921)
        del meta_legacy["source_revision"]
        meta_legacy["reference_binary_sha256"] = "deadbeef"
        meta_legacy["previous_reference_binary_sha256"] = "cafebabe"
        meta_legacy["reference_platform"] = "macOS arm64"
        (pkg_legacy / "RELEASE.json").write_text(json.dumps(meta_legacy), encoding="utf-8")
        os.utime(pkg_legacy / "RELEASE.json", (head_ts + 5, head_ts + 5))
        _, errs = mod.validate_metadata(
            pkg_legacy,
            expected_version="v0.3.0",
            expected_commit=sha,
            head_timestamp=head_ts,
            expected_channel="release",
        )
        assert any("missing source_revision" in e for e in errs), errs
        assert any("stale legacy metadata keys" in e for e in errs), errs

    # 9. Linux ships the tar.gz only: no retired image asset, build step or
    #    reference may remain in the release pipeline files.
    #    A retired image artifact is no longer an inspectable release asset.
    with tempfile.TemporaryDirectory(prefix="verify-release-retired-") as td:
        retired = Path(td) / "rust-neovim-linux-x86_64.AppImage"
        retired.write_bytes(b"retired")
        try:
            mod.inspect_artifact(retired)
        except ValueError as exc:
            assert "unsupported artifact type" in str(exc), exc
        else:
            raise AssertionError("retired image artifact must be rejected")
    refs = mod.retired_asset_refs(ROOT)
    assert not refs, "release pipeline still references the retired Linux image:\n" + "\n".join(refs)

    print("verify_release_metadata_test: ok (9/9 test groups passed)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
