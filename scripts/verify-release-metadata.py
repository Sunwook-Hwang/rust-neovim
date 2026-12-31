#!/usr/bin/env python3
"""Pre-release metadata & stale-staging verifier for portable packages.

Inspects a portable release directory or `.tar.gz`/`.tgz`/`.tar.xz` tarball
and verifies that its bundled `RELEASE.json` matches the
current `HEAD` commit and intended release metadata (`version`/`tag`, `commit`/
`package_revision`/`source_revision`, `features`, `channel`/`experimental`,
`platform`), while rejecting stale staging files (e.g. leaked `experimental`
values from prior builds, duplicate/backup files, mismatched `REVISION`, or
`RELEASE.json` older than the `HEAD` commit timestamp).

Usage examples:
  python3 scripts/verify-release-metadata.py \
    --artifact build/artifacts/rust-neovim-macos-arm64.tar.gz \
    --expected-version v0.3.0 \
    --expected-channel stable \
    --expected-experimental false \
    --expected-feature rust-core \
    --expected-platform macos-arm64
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
from typing import Any

ROOT = Path(__file__).resolve().parents[1]

STALE_BASENAME_PATTERNS = (
    "*.bak",
    "*.orig",
    "*.tmp",
    "*.old",
    "*.swp",
    "*.swo",
    "*~",
    ".DS_Store",
    "RELEASE.json.*",
    "RELEASE.*.json",
)

# Legacy v0.1.0-experimental.* fields from historical docs/release.json that must not
# leak into fresh v0.3.0+ portable packages.
STALE_METADATA_KEYS = (
    "previous_reference_binary_sha256",
    "reference_binary_sha256",
    "reference_platform",
)


# Package-root symlinks: `rvim` runs the editor.
LAUNCHER = "rvim"
LAUNCHER_LINKS = {"rvim": "usr/bin/nvim", "rvi": "rvim"}  # rvi: deprecated alias, one release


# Linux ships the tar.gz (plus replace-linux-package.sh) only. The retired
# single-file image format must not come back through any release pipeline file.
# The pattern is spelled with character classes so this file does not match itself.
RETIRED_ASSET_PATTERN = re.compile(r"app[i]mage|app[r]un|squash[f]s|type2-[r]untime", re.IGNORECASE)
RELEASE_PIPELINE_FILES = (
    ".github/workflows/portable-release.yml",
    "scripts/build-portable.sh",
    "scripts/package-portable.py",
    "scripts/split_debug_symbols.py",
    "scripts/replace-linux-package.sh",
    "scripts/verify-release-metadata.py",
    "tests/portable_config_verify.py",
)


def retired_asset_refs(root: Path = ROOT) -> list[str]:
    """Return `path:line: text` for every retired-asset reference in the release pipeline."""
    hits: list[str] = []
    for rel in RELEASE_PIPELINE_FILES:
        path = root / rel
        if not path.is_file():
            continue
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if RETIRED_ASSET_PATTERN.search(line):
                hits.append(f"{rel}:{lineno}: {line.strip()}")
    return hits


def parse_bool(raw: str) -> bool:
    val = raw.strip().lower()
    if val in ("1", "true", "yes", "on"):
        return True
    if val in ("0", "false", "no", "off"):
        return False
    raise argparse.ArgumentTypeError(f"expected boolean (true/false), got {raw!r}")


def git_head_info(repo: Path) -> tuple[str, int]:
    sha = subprocess.check_output(
        ["git", "-C", str(repo), "rev-parse", "HEAD"], text=True
    ).strip()
    ts_raw = subprocess.check_output(
        ["git", "-C", str(repo), "show", "-s", "--format=%ct", "HEAD"], text=True
    ).strip()
    return sha, int(ts_raw)


def is_stale_basename(name: str) -> bool:
    return any(fnmatch.fnmatch(name, pat) for pat in STALE_BASENAME_PATTERNS)


def inspect_directory(
    pkg_dir: Path,
) -> tuple[list[tuple[str, bytes, float]], dict[str, bytes], list[str], dict[str, str]]:
    """Return (release_jsons, aux_files, stale_paths, root_links) from a staged directory."""
    release_jsons: list[tuple[str, bytes, float]] = []
    aux_files: dict[str, bytes] = {}
    stale_paths: list[str] = []
    root_links: dict[str, str] = {}

    for path in sorted(pkg_dir.rglob("*")):
        rel = path.relative_to(pkg_dir).as_posix()
        if is_stale_basename(path.name):
            stale_paths.append(rel)
            continue
        if path.is_symlink() and path.parent == pkg_dir:
            root_links[path.name] = os.readlink(path)
        if not path.is_file() or path.is_symlink():
            continue
        if path.name == "RELEASE.json":
            st = path.stat()
            release_jsons.append((rel, path.read_bytes(), st.st_mtime))
        elif rel == "REVISION":
            aux_files["REVISION"] = path.read_bytes()

    return release_jsons, aux_files, stale_paths, root_links


def inspect_tarball(
    archive: Path,
) -> tuple[list[tuple[str, bytes, float]], dict[str, bytes], list[str], dict[str, str]]:
    """Return (release_jsons, aux_files, stale_paths, root_links) from a tar archive."""
    release_jsons: list[tuple[str, bytes, float]] = []
    aux_files: dict[str, bytes] = {}
    stale_paths: list[str] = []
    root_links: dict[str, str] = {}

    with tarfile.open(archive, "r:*") as tf:
        for member in tf.getmembers():
            norm = member.name.lstrip("./")
            if not norm:
                continue
            parts = norm.split("/")
            base = parts[-1]
            if is_stale_basename(base):
                stale_paths.append(norm)
                continue
            if member.issym() and len(parts) == 2:
                root_links[base] = member.linkname
            if not member.isfile():
                continue
            if base == "RELEASE.json":
                fh = tf.extractfile(member)
                if fh is not None:
                    release_jsons.append((norm, fh.read(), float(member.mtime)))
            elif base == "REVISION" and len(parts) <= 2:
                fh = tf.extractfile(member)
                if fh is not None:
                    aux_files["REVISION"] = fh.read()

    return release_jsons, aux_files, stale_paths, root_links


def inspect_artifact(
    artifact: Path,
) -> tuple[list[tuple[str, bytes, float]], dict[str, bytes], list[str], dict[str, str]]:
    if artifact.is_dir():
        return inspect_directory(artifact)
    if not artifact.is_file():
        raise FileNotFoundError(f"artifact not found: {artifact}")
    lower = artifact.name.lower()
    if lower.endswith((".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar")):
        return inspect_tarball(artifact)
    raise ValueError(f"unsupported artifact type: {artifact}")


def normalize_features(raw: Any) -> set[str]:
    if raw is None:
        return set()
    if isinstance(raw, list):
        return {str(item).strip() for item in raw if str(item).strip()}
    if isinstance(raw, dict):
        return {str(k).strip() for k, v in raw.items() if v}
    if isinstance(raw, str):
        return {part.strip() for part in raw.split(",") if part.strip()}
    return set()


def validate_metadata(
    artifact: Path,
    *,
    expected_version: str | None = None,
    expected_commit: str | None = None,
    head_timestamp: int | None = None,
    expected_channel: str | None = None,
    expected_experimental: bool | None = False,
    expected_features: list[str] | None = None,
    exact_features: bool = False,
    expected_platform: str | None = None,
    check_source_revision: bool = True,
    reject_older_than_head: bool = True,
    max_age_seconds: float | None = None,
    now_timestamp: float | None = None,
    check_launcher: bool = False,
) -> tuple[dict[str, Any] | None, list[str]]:
    """Inspect `artifact` and return `(metadata, errors)`."""
    errors: list[str] = []
    try:
        release_jsons, aux_files, stale_paths, root_links = inspect_artifact(artifact)
    except Exception as exc:  # noqa: BLE001
        return None, [f"inspect failed: {exc}"]

    if stale_paths:
        errors.append(f"stale staging files present in artifact: {', '.join(stale_paths)}")

    if not release_jsons:
        return None, errors + ["RELEASE.json not found in artifact"]
    if len(release_jsons) > 1:
        names = [r[0] for r in release_jsons]
        errors.append(f"multiple RELEASE.json files found (stale staging?): {', '.join(names)}")

    rel_path, raw_bytes, mtime = release_jsons[0]
    try:
        metadata = json.loads(raw_bytes.decode("utf-8"))
    except Exception as exc:  # noqa: BLE001
        return None, errors + [f"{rel_path}: invalid JSON: {exc}"]

    if not isinstance(metadata, dict):
        return None, errors + [f"{rel_path}: expected JSON object, got {type(metadata).__name__}"]

    # Timestamp freshness checks (catch stale staging dir reused across commits)
    if reject_older_than_head and head_timestamp is not None and mtime > 0:
        # Allow 2s clock/filesystem granularity slack
        if mtime + 2 < head_timestamp:
            errors.append(
                f"{rel_path} mtime ({int(mtime)}) is older than HEAD commit timestamp "
                f"({head_timestamp}) — stale staging file"
            )
    if max_age_seconds is not None and mtime > 0:
        now = now_timestamp if now_timestamp is not None else __import__("time").time()
        age = now - mtime
        if age > max_age_seconds:
            errors.append(
                f"{rel_path} is {age:.1f}s old (exceeds --max-age-seconds={max_age_seconds})"
            )

    # Version / tag check
    actual_tag = metadata.get("tag")
    actual_version = metadata.get("version")
    if expected_version is not None:
        matched_ver = (actual_tag == expected_version) or (actual_version == expected_version)
        if not matched_ver:
            errors.append(
                f"version/tag mismatch: expected {expected_version!r}, "
                f"got tag={actual_tag!r} version={actual_version!r}"
            )
        if actual_tag is not None and actual_version is not None and actual_tag != actual_version:
            errors.append(
                f"conflicting tag ({actual_tag!r}) and version ({actual_version!r}) in RELEASE.json"
            )

    # Stale legacy metadata keys check
    stale_keys = [k for k in STALE_METADATA_KEYS if k in metadata]
    if stale_keys:
        errors.append(
            f"stale legacy metadata keys present in RELEASE.json: {', '.join(stale_keys)}"
        )

    # Commit / revision checks: require source_revision == package_revision == expected_commit
    actual_pkg_rev = metadata.get("package_revision") or metadata.get("commit")
    actual_src_rev = metadata.get("source_revision")
    if expected_commit is not None:
        if not actual_pkg_rev:
            errors.append("missing package_revision/commit in RELEASE.json")
        elif actual_pkg_rev != expected_commit:
            errors.append(
                f"package_revision mismatch: expected {expected_commit!r}, got {actual_pkg_rev!r}"
            )
        if check_source_revision:
            if not actual_src_rev:
                errors.append("missing source_revision in RELEASE.json")
            elif actual_src_rev != expected_commit:
                errors.append(
                    f"source_revision mismatch: expected {expected_commit!r}, got {actual_src_rev!r}"
                )
            elif actual_pkg_rev and actual_src_rev != actual_pkg_rev:
                errors.append(
                    f"source_revision ({actual_src_rev!r}) != package_revision ({actual_pkg_rev!r})"
                )

    if "REVISION" in aux_files and actual_pkg_rev:
        rev_text = aux_files["REVISION"].decode("utf-8", errors="replace").strip()
        if rev_text and rev_text != actual_pkg_rev:
            errors.append(
                f"stale REVISION file ({rev_text!r}) disagrees with RELEASE.json ({actual_pkg_rev!r})"
            )

    # Channel & experimental checks (prevent v0.2.1 stale-experimental leak)
    actual_channel = metadata.get("channel")
    actual_experimental = metadata.get("experimental")
    if expected_channel is not None and actual_channel != expected_channel:
        errors.append(
            f"channel mismatch: expected {expected_channel!r}, got {actual_channel!r}"
        )

    if expected_experimental is not None:
        if actual_experimental is not None and bool(actual_experimental) != expected_experimental:
            errors.append(
                f"experimental mismatch: expected {expected_experimental!r}, "
                f"got {actual_experimental!r}"
            )
        if not expected_experimental:
            if isinstance(actual_channel, str) and "experimental" in actual_channel.lower():
                errors.append(
                    f"stale experimental channel leaked into non-experimental release: {actual_channel!r}"
                )
            for field in ("tag", "version", "approval", "import_scope", "release_origin"):
                val = metadata.get(field)
                if isinstance(val, str) and "experimental" in val.lower():
                    errors.append(
                        f"stale 'experimental' marker leaked in RELEASE.json.{field}: {val!r}"
                    )

    # Features check
    if expected_features:
        want_feats = {f.strip() for f in expected_features if f.strip()}
        actual_feats = normalize_features(metadata.get("features"))
        missing = sorted(want_feats - actual_feats)
        extra = sorted(actual_feats - want_feats) if exact_features else []
        if missing:
            errors.append(
                f"missing expected features in RELEASE.json: {missing} (actual={sorted(actual_feats)})"
            )
        if extra:
            errors.append(
                f"unexpected extra features in RELEASE.json: {extra} (expected={sorted(want_feats)})"
            )

    # Platform check
    if expected_platform is not None:
        actual_platform = metadata.get("platform")
        if actual_platform != expected_platform:
            errors.append(
                f"platform mismatch: expected {expected_platform!r}, got {actual_platform!r}"
            )

    if check_launcher:
        if metadata.get("launcher") != LAUNCHER:
            errors.append(f"launcher mismatch: expected {LAUNCHER!r}, got {metadata.get('launcher')!r}")
        for name, target in LAUNCHER_LINKS.items():
            if root_links.get(name) != target:
                errors.append(f"{name} must be a symlink to {target}, found {root_links.get(name)!r}")

    return metadata, errors


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--artifact",
        type=Path,
        required=True,
        help="Path to staged package directory or .tar.gz/.tar.xz tarball",
    )
    ap.add_argument(
        "--repo",
        type=Path,
        default=ROOT,
        help="Git repository root for resolving HEAD commit/timestamp (default: repo root)",
    )
    ap.add_argument(
        "--expected-version",
        "--expected-tag",
        dest="expected_version",
        default=os.environ.get("RELEASE_TAG") or None,
        help="Expected release version/tag (defaults to RELEASE_TAG env var if set)",
    )
    ap.add_argument(
        "--expected-commit",
        help="Expected 40-char commit SHA (defaults to git rev-parse HEAD of --repo)",
    )
    ap.add_argument("--expected-channel", help="Expected channel (e.g. stable, experimental)")
    ap.add_argument(
        "--expected-experimental",
        type=parse_bool,
        default=False,
        help="Expected experimental flag (default: false; rejects stale experimental values)",
    )
    ap.add_argument(
        "--expected-feature",
        action="append",
        default=[],
        help="Feature required in RELEASE.json features (repeatable, e.g. --expected-feature rust-core)",
    )
    ap.add_argument(
        "--exact-features",
        action="store_true",
        help="Require RELEASE.json features to match --expected-feature set exactly",
    )
    ap.add_argument(
        "--expected-platform",
        help="Expected platform string (e.g. macos-arm64, linux-x86_64)",
    )
    ap.add_argument(
        "--allow-different-source-revision",
        action="store_true",
        help="Do not require RELEASE.json source_revision to equal expected commit",
    )
    ap.add_argument(
        "--allow-older-than-head",
        action="store_true",
        help="Do not fail when RELEASE.json mtime is older than HEAD commit timestamp",
    )
    ap.add_argument(
        "--max-age-seconds",
        type=float,
        default=None,
        help="Optional maximum age in seconds for RELEASE.json mtime",
    )
    ap.add_argument("--json", action="store_true", help="Emit machine-readable JSON result")
    return ap


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    expected_commit = args.expected_commit
    head_ts: int | None = None
    if expected_commit is None or not args.allow_older_than_head:
        try:
            head_sha, head_ts = git_head_info(args.repo)
            if expected_commit is None:
                expected_commit = head_sha
        except subprocess.CalledProcessError as exc:
            sys.stderr.write(f"verify-release-metadata: failed to read git HEAD from {args.repo}: {exc}\n")
            return 2

    metadata, errors = validate_metadata(
        args.artifact,
        expected_version=args.expected_version,
        expected_commit=expected_commit,
        head_timestamp=None if args.allow_older_than_head else head_ts,
        expected_channel=args.expected_channel,
        expected_experimental=args.expected_experimental,
        expected_features=args.expected_feature,
        exact_features=args.exact_features,
        expected_platform=args.expected_platform,
        check_source_revision=not args.allow_different_source_revision,
        reject_older_than_head=not args.allow_older_than_head,
        max_age_seconds=args.max_age_seconds,
        check_launcher=True,
    )

    if args.json:
        print(
            json.dumps(
                {
                    "ok": not errors,
                    "artifact": str(args.artifact),
                    "errors": errors,
                    "metadata": metadata,
                },
                indent=2,
            )
        )
    elif errors:
        sys.stderr.write(f"verify-release-metadata: FAILED ({args.artifact}):\n")
        for err in errors:
            sys.stderr.write(f"  - {err}\n")
    else:
        print(
            f"verify-release-metadata: ok ({args.artifact}; "
            f"tag={metadata.get('tag')!r}, commit={str(expected_commit)[:8]}, "
            f"channel={metadata.get('channel')!r}, experimental={metadata.get('experimental')!r})"
        )

    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
