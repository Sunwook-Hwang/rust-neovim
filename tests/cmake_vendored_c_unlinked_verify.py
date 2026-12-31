#!/usr/bin/env python3
# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""The CMake `nvim` build (REOVIM_RUST_CORE=ON) compiles none of the vendored C that reovim_core ports.

libvterm (vterm/*.c), termkey (tui/termkey/*.c), xdiff, libmpack and cjson are Rust in
reovim_core, and the two unit-test fixtures need that C, so the build drops all of them.

1. `patches/rust-core.patch` filters those sources out under REOVIM_RUST_CORE and skips the fixtures.
   It also skips `find_package(Unibilium)`: terminfo is read in Rust (crates/core/src/terminfo).
2. If `build/reovim/build.ninja` exists, neither `nvim_bin` nor `libnvim` has a C compile edge,
   and `bin/nvim` does not link unibilium.
3. If `build/reovim/bin/nvim` exists, it defines no symbol of the vendored C, and the unix
   `reovim_pty_proc_init` (now a plain Rust fn) is no longer exported.
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PATCH = ROOT / "patches/rust-core.patch"
NINJA = ROOT / "build/reovim/build.ninja"
BINARY = ROOT / "build/reovim/bin/nvim"

EXPECTED_PATCH = [
    '+elseif(REOVIM_RUST_CORE)\n+  message(STATUS "Rust core: unit test fixtures need the retired vendored C, skipping")\n',
    '+  list(FILTER NVIM_SOURCES EXCLUDE REGEX "/(vterm|tui/termkey)/[^/]+\\\\.c$")\n',
    '+  list(FILTER EXTERNAL_SOURCES EXCLUDE REGEX "/(xdiff|mpack|cjson)/[^/]+\\\\.c$")\n',
    "+  set_target_properties(nvim_bin libnvim PROPERTIES LINKER_LANGUAGE C)\n",
    "+if(ENABLE_UNIBILIUM AND NOT REOVIM_RUST_CORE)\n",
]

# Symbols only the vendored C defined. reovim_core's msgpack packer keeps its own `mpack_*`
# names (mpack_object, mpack_str, ...), so libmpack is matched by its own families only.
VENDORED_SYMBOL = re.compile(
    r"^(?:vterm_|xdl_|termkey_|fpconv_|strbuf_|lua_cjson_|luaopen_cjson|luaopen_mpack$"
    r"|mpack_(?:pack_|unpack_|rpc_|parse|unparse|tokbuf_|read$|write$|rtoken$|parser_))"
)
# Generated keyset lookup for vim.diff() options (keysets.h `xdl_diff`), not xdiff code.
KEYSET_SYMBOLS = {"xdl_diff_hash", "xdl_diff_table"}
UNEXPORTED = {"reovim_pty_proc_init"} if sys.platform != "win32" else set()


def defined_globals(binary: Path) -> set[str]:
    cmd = ["nm", "-gU", str(binary)] if sys.platform == "darwin" else ["nm", "-g", "--defined-only", str(binary)]
    out = subprocess.run(cmd, capture_output=True, text=True, check=True).stdout
    names = {line.split()[-1] for line in out.splitlines() if line.strip()}
    return {n[1:] for n in names} if sys.platform == "darwin" else names


def main() -> None:
    patch = PATCH.read_text()
    for line in EXPECTED_PATCH:
        assert line in patch, f"rust-core.patch lost: {line.strip()}"
    checked = ["patch"]

    if NINJA.is_file():
        edges = re.findall(r"^build (\S+\.c\.o): C_COMPILER__(?:nvim_bin|libnvim)_", NINJA.read_text(), re.M)
        assert not edges, f"nvim_bin/libnvim still compile C: {edges}"
        link = re.search(r"^build bin/nvim: .*?(?=^build )", NINJA.read_text(), re.M | re.S)
        assert link and "unibilium" not in link.group(0), "bin/nvim still links unibilium"
        checked.append("build.ninja has 0 nvim_bin/libnvim C objects and no unibilium link")

    if BINARY.is_file():
        names = defined_globals(BINARY)
        vendored = sorted(n for n in names - KEYSET_SYMBOLS if VENDORED_SYMBOL.match(n))
        assert not vendored, f"nvim still defines vendored C symbols: {vendored[:20]}"
        exported = sorted(UNEXPORTED & names)
        assert not exported, f"nvim still exports: {exported}"
        checked.append(f"nvim defines no vendored C symbol ({len(names)} globals scanned)")

    print("cmake vendored C unlinked: " + "; ".join(checked))


if __name__ == "__main__":
    main()
