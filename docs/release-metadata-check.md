# Pre-Release Portable Package Metadata & Stale-Staging Check

Prevents stale staging files or legacy `experimental` metadata from leaking into portable release tarballs (regression guard for the v0.2.1 incident where stale staging files carried over old `experimental` values).

## Script

`scripts/verify-release-metadata.py` inspects a staged package directory or `.tar.gz`/`.tar.xz` tarball and checks:

1. **Commit alignment**: `RELEASE.json` requires both `source_revision` and `package_revision` (or `commit`) to be present and satisfy `source_revision == package_revision == HEAD` (or `--expected-commit`), and any optional `REVISION` file to match.
2. **Version / tag alignment**: `tag` (and `version` if present) matches `--expected-tag` / `--expected-version` (defaulting to `RELEASE_TAG` env var when set) and do not conflict with each other.
3. **Channel & `experimental` guard**: `channel` matches `--expected-channel` (e.g. `release`), `experimental` matches `--expected-experimental` (default `false`), and when `false` rejects any stale `experimental` marker in `channel`, `tag`, `version`, `approval`, `import_scope`, or `release_origin`.
4. **Stale legacy metadata keys**: rejects historical `v0.1.0-experimental.*` keys (`previous_reference_binary_sha256`, `reference_binary_sha256`, `reference_platform`).
5. **Features & platform**: verifies `--expected-feature` entries (repeatable, optional `--exact-features`) and `--expected-platform`.
6. **Stale staging files & timestamps**:
   - Fails if `RELEASE.json` is missing or duplicated inside the package.
   - Fails if stale staging/backup files (`*.bak`, `*.orig`, `*.tmp`, `*.old`, `*.swp`, `*~`, `.DS_Store`, `RELEASE.json.*`, `RELEASE.*.json`) are present.
   - Fails if `RELEASE.json` mtime is older than the `HEAD` commit timestamp (unless `--allow-older-than-head`), or exceeds `--max-age-seconds`.

7. **No retired Linux image** (`retired_asset_refs()`): Linux ships `rust-neovim-linux-x86_64.tar.gz` (plus `replace-linux-package.sh`) only. The AppImage was dropped after v0.3.4; a `.AppImage` artifact is an unsupported type, and `tests/verify_release_metadata_test.py` fails if any AppImage, `AppRun`, squashfs or type2-runtime reference returns to the release workflows, `scripts/build-portable.sh`, `scripts/package-portable.py`, `scripts/replace-linux-package.sh`, this verifier, or `tests/portable_config_verify.py`.

## Usage

```sh
python3 scripts/verify-release-metadata.py \
  --artifact build/artifacts/rust-neovim-macos-arm64.tar.gz \
  --expected-version v0.3.0 \
  --expected-channel stable \
  --expected-experimental false \
  --expected-feature rust-core \
  --expected-platform macos-arm64
```

## Verification

- `python3 tests/verify_release_metadata_test.py` (wired into `make test`): covers directory and tarball inspection, leaked `experimental` fields, stale `source_revision`/`REVISION`, duplicate/backup staging files, `RELEASE.json` mtime older than `HEAD`, missing features, and the retired Linux AppImage (item 7).
