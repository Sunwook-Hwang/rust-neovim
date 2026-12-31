# Launch command renamed from `rvi` to `rvim`

Users now start the editor with `rvim`. `rvi` still works for one release as a
symlink to `rvim`. The next release removes it.

## What ships to users

Two launch paths exist, and both are symlinks to the same binary. Neither one is a
script.

| Where | Before | After |
| --- | --- | --- |
| Portable tarball root (`rust-neovim-<platform>/`) | `rvi -> usr/bin/nvim` | `rvim -> usr/bin/nvim`, `rvi -> rvim` |
| Repository root (tracked, created by `make promote`) | `rvi -> build/stable/bin/nvim` | `rvim -> build/stable/bin/nvim`, `rvi -> rvim` |
| `RELEASE.json` `launcher` | `"rvi"` | `"rvim"` |
| Package `README.txt` | `Run ./rvi` | `Run ./rvim`, plus a line that `./rvi` is deprecated |
| Intro screen (`:intro`, empty start) | `rvi v0.3.x` | `rvim v0.3.x` |

The binary reads `argv[0]` only to print its name in startup error messages and to
resolve its own path with `realpath`. Both launch names behave the same. The
two-hop link `rvi -> rvim -> usr/bin/nvim` still finds `<prefix>/share/nvim/runtime`.
Vim enters restricted mode when it is started as `rvim`. Neovim and this port have
no such rule.

## Renamed

- Packaging: `scripts/package-portable.py` creates the two links, writes
  `"launcher": "rvim"`, and updates `README.txt`. `scripts/build-portable.sh` smoke
  tests `$package/rvim`. `scripts/replace-linux-package.sh` requires `rvim` in the
  new archive and runs `rvim` for the Steel cache warmup.
- Repository launcher: `scripts/promote.py` creates `rvim` and the `rvi` alias. The
  tracked `rvim` and `rvi` links match what it creates. `make run` uses `./rvim`.
- Release gate: `scripts/verify-release-metadata.py` reads the symlinks at the
  package root, for a package directory and for a tarball. It fails unless
  `launcher` is `rvim`, `rvim` points to `usr/bin/nvim`, and `rvi` points to `rvim`.
  The workflow already runs this script on both platforms.
- Workflows: `portable-release.yml` and `portable-config.yml` start
  `.../rvim`.
- Docs that describe the product today: `README.md`, `docs/building.md`,
  `docs/project.md`, `docs/portable-release-notes.md` (with the deprecation
  section), the `runtime/doc` help pages, and the flash benchmark README.
  `third_party/neovim/UPSTREAM.toml` records the new hashes of the four vendored help
  pages through `upstream_sync.py record`.
- Intro screen: the version row (`crates/core/src/version/retired.rs`) and its
  highlight test (`crates/core/src/version/display.rs` matches the `rvim ` prefix).
- Tests that start or inspect the launcher: the packaging, promote, stable
  launcher, and harness tests, plus the default binary in `perf_v3.py` and the
  `port_*` verifiers.

## Not renamed, on purpose

- Cargo package `crates/rvi`, its binary `target/<profile>/rvi`, `make rvi-bin`,
  `make rvi-test`, and `build_pgo.py`'s training copy. No shipped path depends on
  them. The tarball ships `usr/bin/nvim`, which CMake builds.
- `reovim_*` symbols, the `RVI_*` build variables (`RVI_VERSION`,
  `RVI_RUST_TOOLCHAIN`), Rust module names, thread names (`rvi-uv-worker`), Lua
  chunk names (`=rvi.on_key`), and temp-dir prefixes in tests. These are
  internal identifiers.
- `has('nvim')`, `v:version`, `:version` (`NVIM v0.12.5`), and the API version.
  Plugins read these values.
- The config directory. `NVIM_APPNAME` defaults to `rvim` (`~/.config/rvim`)
  already.
- Historical records: `docs/benchmarks`, `docs/fixes`, `docs/performance` and
  `docs/performance-history.md`. They describe what ran at the time.
- Benchmark data keys and verdicts (`"rvi"`, `rvi better`) and `--rvi` options in
  the benchmark scripts. Changing them would break comparisons with recorded JSON.

## Deprecation and removal

`rvi` ships as a symlink to `rvim` for one release. The release notes,
`README.md`, `docs/building.md`, and the package `README.txt` say that it is
deprecated. To remove it, delete the `("rvi", "rvim")` entry in
`scripts/package-portable.py` and `scripts/promote.py`, remove it from
`LAUNCHER_LINKS` in `scripts/verify-release-metadata.py`, and delete the tracked
`rvi` link. `tests/launch_command_rvim_verify.py` then fails until its alias checks
are removed too.

## Verification

`tests/launch_command_rvim_verify.py` is registered in `make test`. It fails on
`6723db36`, the base of this change. It checks the following:

- A dry run of `scripts/package-portable.py` with stub `otool` and `codesign` writes
  the two links. Running `./rvim` and `./rvi` runs the packaged editor.
  `RELEASE.json` names `rvim`, and `README.txt` names `./rvim` and the deprecated
  `./rvi`.
- `verify-release-metadata.py` passes that package as a directory and as a tarball.
  It rejects the old layout (`rvi -> usr/bin/nvim`, `"launcher": "rvi"`).
- The repository tracks `rvim -> build/stable/bin/nvim` and `rvi -> rvim`.
- No current-facing file (scripts, workflows, `Makefile`, `README.md`, current
  docs, `runtime/doc`, release verifiers) uses `rvi` as the command. The check
  skips cargo paths (`target/**/rvi`, `-p rvi`, `crates/rvi`) and lines that say
  "deprecated".

## Diff size

Most lines are a mechanical word rename across docs and tests, a few lines per
file. New logic is the launcher check in `verify-release-metadata.py` and the
new test.
