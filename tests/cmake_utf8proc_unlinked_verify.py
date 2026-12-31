#!/usr/bin/env python3
# make-test: skip (retired: upstream/neovim C core removed in v0.4.3)
"""The CMake `nvim` build (REOVIM_RUST_CORE=ON) must not link utf8proc (ported to Rust, U1-U3).

1. `patches/rust-core.patch` keeps utf8proc headers only (include dir) under REOVIM_RUST_CORE and
   links `utf8proc` only in the non-Rust branch.
2. If `build/reovim/bin/nvim` exists, its dynamic dependencies (`otool -L` / `ldd`) and undefined
   symbols (`nm -u`) contain no utf8proc.
"""
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PATCH = ROOT / "patches/rust-core.patch"
BINARY = ROOT / "build/reovim/bin/nvim"

EXPECTED = """+  treesitter)
+if(REOVIM_RUST_CORE)
+  # utf8proc is ported to Rust (reovim_core); headers only, for GraphemeState and friends.
+  target_include_directories(main_lib SYSTEM BEFORE INTERFACE ${UTF8PROC_INCLUDE_DIR})
+  target_compile_definitions(main_lib INTERFACE UTF8PROC_STATIC)
+else()
+  find_package(Lpeg REQUIRED)
+  target_link_libraries(main_lib INTERFACE lpeg utf8proc)
+  target_link_libraries(nlua0 PUBLIC lpeg)
+endif()
"""


def main() -> None:
    patch = PATCH.read_text()
    assert EXPECTED in patch, "rust-core.patch must link utf8proc only when REOVIM_RUST_CORE is OFF"

    if not BINARY.is_file():
        print("cmake utf8proc unlinked: patch ok (no build/reovim/bin/nvim to inspect)")
        return
    deps_tool = ["otool", "-L"] if sys.platform == "darwin" else ["ldd"]
    checks = [deps_tool, ["nm", "-u"]]
    for cmd in checks:
        if shutil.which(cmd[0]) is None:
            continue
        out = subprocess.run([*cmd, str(BINARY)], capture_output=True, text=True, check=True).stdout
        hits = [line.strip() for line in out.splitlines() if "utf8proc" in line]
        assert not hits, f"{' '.join(cmd)} still shows utf8proc: {hits}"
    print("cmake utf8proc unlinked: patch ok, nvim has no utf8proc dependency or symbol")


if __name__ == "__main__":
    main()
