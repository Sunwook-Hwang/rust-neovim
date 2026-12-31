# Download, build and run

## Download and run

Get a package from the [Releases page](https://github.com/Sunwook-Hwang/rust-neovim/releases).

| Platform | Package | Needs |
| --- | --- | --- |
| Apple Silicon | `rust-neovim-macos-arm64.tar.gz` | macOS 15 or later |
| Linux x86_64 | `rust-neovim-linux-x86_64.tar.gz` | glibc 2.28 or later |

```sh
tar -xzf rust-neovim-linux-x86_64.tar.gz
./rust-neovim-linux-x86_64/rvim --clean      # without your configuration
./rust-neovim-linux-x86_64/rvim
```

The package includes the runtime, the bundled parsers and all libraries that are not part of the
system. You do not need Rust, build tools, Homebrew or Neovim to run it. Keep the extracted directory
intact. Your plugins, language servers and tools stay separate. On Linux, native modules and extra
parsers must be built for x86_64 and the glibc of the host.

`SHA256SUMS` on the release page has the checksums. The [release notes](portable-release-notes.md) list
the known differences from Neovim.

The old command `rvi` is deprecated. It is still a symlink to `rvim` and will be removed in a later release.

### Linux server compatibility

Linux packages are built in `manylinux_2_28_x86_64` and tested in AlmaLinux 8 (glibc 2.28). A package that
needs symbols newer than `GLIBC_2.28` is rejected. The host provides glibc and its loader.

To replace an installed package, put `replace-linux-package.sh` and the new tarball beside the old
directory and run `sh replace-linux-package.sh`.

## Building from source

### Prerequisites

- **macOS 15 or later (Apple Silicon):** Xcode Command Line Tools (`xcode-select --install`) and
  `brew install cmake ninja rust python3` (a current stable Rust, Python 3.12 or later).
- **Linux x86_64 (glibc 2.28 or later):** `cmake` (`>=3.16,<4`), `ninja`, `gcc`/`g++` with the system
  headers, `rustup` (a current stable Rust; releases use 1.100), `python3` 3.12 or later, `git`, `curl`, GNU `make`.

libuv, LuaJIT, Tree-sitter and its parsers are not taken from Homebrew or the system. The build
downloads the versions in `deps/deps.txt` and compiles them into `build/deps`.

### Clone, build and run

```sh
git clone --branch main https://github.com/Sunwook-Hwang/rust-neovim.git
cd rust-neovim
cargo fetch --locked
make build
make promote
./rvim --version
```

- **`cargo fetch --locked`** downloads the Rust crates. The build itself runs with `--offline`.
- **`make build`** compiles the C libraries the first time, then the editor, and puts it into
  `build/reovim`. No C file of Neovim's core is compiled.
- **`make promote`** copies `build/reovim`, the runtime and the parsers to `build/stable` in one step, so
  that a new build does not disturb editors that are running. `./rvim` starts the copy in `build/stable`.
- **`make release`** builds with profile-guided optimization (PGO), then does the same as `make promote`.
  PGO needs an `llvm-profdata` that fits your Rust; with `rustup`, run `rustup component add llvm-tools`.

### Running locally

```sh
./rvim                        # your configuration in ~/.config/rvim
./rvim README.md              # open a file
./rvim -u "$HOME/.config/nvim/init.lua"
./rvim --clean                # no user configuration
```

`./rvim` is a symlink to `build/stable/bin/nvim`, which finds its runtime from its own path. Keep the
repository and `build/stable` together.

To run `rvim` from any directory, add this to `~/.zshrc` or `~/.bashrc`. `rvim-update` pulls, builds and
publishes the newest version:

```sh
export PATH="/path/to/rust-neovim:$PATH"

rvim-update() (
  cd /path/to/rust-neovim &&
  git pull --ff-only &&
  cargo fetch --locked &&
  CARGO_BUILD_JOBS=4 make build &&
  make promote
)
```

| In `build/stable` | Location |
| --- | --- |
| Executable | `bin/nvim` |
| Runtime | `runtime` |
| Tree-sitter parsers | `lib/nvim/parser` |
| Revision | `REVISION` |

### Tests and audits

```sh
make test                          # Rust tests, fmt, clippy and the comparison with Neovim
make rvi-bin && make rvi-test      # smoke test and parity specs only
python3 scripts/boundary_audit.py --check-baseline docs/boundary-baseline.json
```

`make test` compares the editor with Neovim 0.12.6. Install that version first; the tests expect it at
`~/.local/opt/nvim-0.12.6/bin/nvim`. For another place, use `make test ORACLE_NVIM=/path/to/nvim`.
`make verify CONFIG="$HOME/.config/nvim/init.lua"` and `make verify-render` run more comparisons, see the
[Makefile](../Makefile).

### Building portable packages

A portable build compiles all bundled dependencies from `deps/`, runs the Rust tests and tries the finished
package. `RELEASE_TAG` names the version and must be set.

- **macOS (Apple Silicon, native):**
  ```sh
  RELEASE_TAG=v0.5.1 sh scripts/build-portable.sh macos-arm64
  # Output: build/artifacts/rust-neovim-macos-arm64.tar.gz
  ```
  This needs a `rustup` toolchain. With Homebrew's Rust, set `RVI_ALLOW_HOMEBREW_RUST=1` for a build that
  is not a release. The build uses PGO; `REOVIM_USE_PGO=0` turns it off.
- **Linux x86_64 (`glibc 2.28`, Docker):**
  Build in a directory inside the container (`/tmp/work`) with `cmake>=3.26,<3.30`, and copy only
  `build/artifacts/*` back to the host. This is faster than building over a bind mount, and it avoids
  crashes of `cmake 3.31` on `virtiofs` in Docker VMs on macOS:
  ```sh
  mkdir -p build/artifacts
  docker run --rm --privileged --platform linux/amd64 -e RELEASE_TAG=v0.5.1 \
    -v "$PWD:/src:ro" -v "$PWD/build/artifacts:/out" \
    quay.io/pypa/manylinux_2_28_x86_64 bash -ec '
      test "$(getconf GNU_LIBC_VERSION)" = "glibc 2.28"
      export PATH="/opt/python/cp313-cp313/bin:$PATH"
      python3 -m pip install "cmake>=3.26,<3.30" ninja
      curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup-init.sh
      sh /tmp/rustup-init.sh -y --profile minimal
      export PATH="/root/.cargo/bin:$PATH"
      git config --global --add safe.directory "*"
      mkdir -p /tmp/work
      tar -C /src --exclude=./build --exclude=./target --exclude=./upstream -cf - . | tar -C /tmp/work -xf -
      cd /tmp/work
      sh scripts/build-portable.sh linux-x86_64
      cp -a build/artifacts/* /out/
    '
  # Outputs in build/artifacts/: rust-neovim-linux-x86_64.tar.gz,
  # replace-linux-package.sh
  ```
  - **`--privileged`:** the build records which pages the editor reads at startup and relinks `bin/nvim` in
    that order ([notes](notes/linux-startup-order.md)). For this, `scripts/linux_startup_order.py` has to set
    `fault_around_bytes` in the VM's kernel. Without `--privileged`, the build prints a warning and ships the
    binary without that order, which uses about 4 MB more RSS at startup.
  - **Apple Silicon hosts (`colima` + Rosetta):** start Colima with `colima start --vm-type vz --vz-rosetta --cpu 4 --memory 8 --disk 60` so `linux/amd64` runs under Rosetta instead of slow QEMU emulation.

### Troubleshooting

- **The build takes the whole machine:** `CARGO_BUILD_JOBS=4 nice -n 10 make build`.
- **`./rvim: No such file or directory`:** `./rvim` points to `build/stable/bin/nvim`. Run
  `make build && make promote`.
- **Cargo says that a crate is missing:** run `cargo fetch --locked`.
- **No Tree-sitter highlighting:** check that `build/deps/usr/lib/nvim/parser` and
  `build/stable/lib/nvim/parser` have the parsers.
- **Errors with your configuration:** compare with `./rvim --clean`, and check your plugins and language
  servers.

When you report a problem, include `./rvim --version`, `build/stable/REVISION`, your OS and CPU, the
steps to reproduce it, and whether it also happens with `--clean`.
