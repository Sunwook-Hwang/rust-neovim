#!/bin/sh
set -eu
platform=$1
test -n "${RELEASE_TAG:-}" || { echo "Error: RELEASE_TAG must be set (e.g. RELEASE_TAG=v0.3.0)" >&2; exit 1; }
root=$(pwd)
deps_cmake_extra_args=""
case "$platform" in
  linux-x86_64)
    test "$(uname -m)" = x86_64
    test "$(getconf GNU_LIBC_VERSION)" = "glibc 2.28"
    export RUSTFLAGS="-C target-cpu=x86-64"
    # GCC defines legacy unix=1, which conflicts with native host field names.
    # Rust allocates before main(), where the editor turns off mimalloc's reservation of 1 GiB.
    export CFLAGS="${CFLAGS:-} -Uunix -DMI_DEFAULT_ARENA_RESERVE=0"
    extra_linker_flags="-Wl,--enable-new-dtags -Wl,-rpath,\$ORIGIN/../lib"
    cargo_extra_rustflags="-C link-arg=-Wl,--enable-new-dtags -C link-arg=-Wl,-rpath,\$ORIGIN/../lib"
    default_pgo=0
    ;;
  macos-arm64)
    test "$(uname -m)" = arm64
    if [ -n "${RVI_RUST_TOOLCHAIN:-}" ]; then
      if [ -d "$RVI_RUST_TOOLCHAIN/bin" ]; then
        export PATH="$RVI_RUST_TOOLCHAIN/bin:$PATH"
      else
        export PATH="$RVI_RUST_TOOLCHAIN:$PATH"
      fi
    fi
    rust_sysroot=$(rustc --print sysroot)
    case "$rust_sysroot" in
      /opt/homebrew/*|/usr/local/Cellar/*)
        if [ "${RVI_ALLOW_HOMEBREW_RUST:-0}" != 1 ]; then
          echo "Error: macOS portable release builds require an official rustup toolchain (got Homebrew sysroot: $rust_sysroot)." >&2
          echo "Install rustup isolated (--no-modify-path) and pass RVI_RUST_TOOLCHAIN=\$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin (or set RVI_ALLOW_HOMEBREW_RUST=1 for local non-release rehearsals)." >&2
          exit 1
        fi
        ;;
    esac
    export MACOSX_DEPLOYMENT_TARGET=15.0
    extra_linker_flags=""
    cargo_extra_rustflags=""
    deps_cmake_extra_args="-DCMAKE_OSX_DEPLOYMENT_TARGET=15.0"
    default_pgo=1
    ;;
  *) echo "Unsupported platform: $platform" >&2; exit 1 ;;
esac
python3 scripts/setup.py
cargo fetch --locked
cmake -S deps -B build/portable-deps -G Ninja \
  -DCMAKE_BUILD_TYPE=Release \
  -DLUAJIT_ROOT=/rvim/portable-deps/usr \
  $deps_cmake_extra_args
cmake --build build/portable-deps --parallel 2
deps_prefix="$root/build/portable-deps/usr"
if [ "$platform" = linux-x86_64 ]; then
  deps_lib64="$deps_prefix/lib64"
  export LIBRARY_PATH="$deps_lib64${LIBRARY_PATH:+:$LIBRARY_PATH}"
  export LD_LIBRARY_PATH="$deps_lib64${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
REOVIM_DEPS_PREFIX="$deps_prefix" \
DEPS_PREFIX="$deps_prefix" \
LD_LIBRARY_PATH="$deps_prefix/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
  cargo test --offline --locked
use_pgo=${REOVIM_USE_PGO:-$default_pgo}
if [ "$use_pgo" = 1 ]; then
  build_dir="$root/build/reovim-pgo"
  if [ "$platform" = linux-x86_64 ]; then
    python3 scripts/build_pgo.py \
      --prefix-path "$deps_prefix" \
      --build-dir "$build_dir" \
      --extra-linker-flags "$extra_linker_flags"
  else
    python3 scripts/build_pgo.py \
      --prefix-path "$deps_prefix" \
      --build-dir "$build_dir"
  fi
else
  build_dir="$root/build/reovim"
  REOVIM_DEPS_PREFIX="$deps_prefix" \
  PREFIX_PATH="$deps_prefix" \
  RUSTFLAGS="${RUSTFLAGS:-} $cargo_extra_rustflags" \
    cargo build --offline --locked --release -p rvi -p rvim-pty-helper
  mkdir -p "$build_dir/bin"
  install -m 755 "$root/target/release/rvi" "$build_dir/bin/nvim"
  install -m 755 "$root/target/release/rvim-pty-helper" "$build_dir/bin/rvim-pty-helper"
fi
package="$root/build/rust-neovim-$platform"
rm -rf "$package"
mkdir -p "$package/usr/bin" "$package/usr/lib/nvim/parser" "$package/usr/share/nvim/runtime"
install -m 755 "$build_dir/bin/nvim" "$package/usr/bin/nvim"
if [ -f "$build_dir/bin/rvim-pty-helper" ]; then
  install -m 755 "$build_dir/bin/rvim-pty-helper" "$package/usr/bin/rvim-pty-helper"
fi
if [ -d "$deps_prefix/lib/nvim/parser" ]; then
  cp -R "$deps_prefix/lib/nvim/parser/." "$package/usr/lib/nvim/parser/"
fi
if [ "$platform" = linux-x86_64 ]; then
  # Pack startup code so fault-around maps fewer text pages (needs --privileged).
  python3 scripts/linux_startup_order.py \
    --build-dir "$build_dir" --binary "$package/usr/bin/nvim" --runtime "$root/runtime"
fi
rm -f "build/artifacts/rust-neovim-$platform-debug.tar.gz"
python3 scripts/package-portable.py "$platform" "$package"
if [ "$platform" = macos-arm64 ] && [ "${RVI_ALLOW_HOMEBREW_RUST:-0}" != 1 ]; then
  python3 tests/macos_sysroot_minos_check.py --max-minos 15.0 \
    "$package/usr/bin/nvim" "$package/usr/bin/rvim-pty-helper"
fi
test -f "$package/usr/share/nvim/runtime/doc/rvim.txt"
grep -q "^rvim	rvim.txt	" "$package/usr/share/nvim/runtime/doc/tags"
# LuaJIT modules resolve from the package alone, including the bytecode dumper.
env -i HOME="$HOME" PATH=/usr/bin:/bin LUA_PATH='./?.lua' LUA_CPATH='./?.so' "$package/rvim" \
  --clean --headless -c "lua assert(require('jit.bc').dump); require('jit.p'); require('jit.v'); print('jit-ok')" -c 'qa!' 2>&1 |
  grep -qx 'jit-ok'
python3 - "$package/rvim" <<'PY_SMOKE'
import json, os, pathlib, subprocess, sys
subprocess.run([sys.argv[1], "--clean", "--headless", "-l", "tests/portable_smoke.lua"], check=True, timeout=30)
report = pathlib.Path("build/portable-printf.json").resolve()
subprocess.run([sys.argv[1], "--clean", "--headless", "-l", "docs/benchmarks/historical-e558546-format-types-native.lua"], env=os.environ | {"REOVIM_REPORT": str(report)}, check=True, timeout=30)
expected = json.loads(pathlib.Path("docs/benchmarks/historical-e558546-format-types-native.json").read_text())["records"]["C"]
actual = json.loads(report.read_text())
assert actual == expected, "Packaged printf records differ from original C"
print(f"Packaged printf: {len(actual)} records match original C")
PY_SMOKE
mkdir -p build/artifacts
tar -czf "build/artifacts/rust-neovim-$platform.tar.gz" -C build "rust-neovim-$platform"
test -s "build/artifacts/rust-neovim-$platform-debug.tar.gz"
if [ "$platform" = linux-x86_64 ]; then
  cp scripts/replace-linux-package.sh build/artifacts/replace-linux-package.sh
fi
