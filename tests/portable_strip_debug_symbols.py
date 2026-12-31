#!/usr/bin/env python3
# mode: no-binary (compiles a tiny C program; starts no editor)
"""Verify the portable release strips debug info and ships it as a separate archive.

Builds a `cc -g` program, runs `split_debug_symbols` from scripts/, and checks:
  (a) the stripped binary has no debug info,
  (b) the debug archive holds the split debug file (Linux `.debug`, macOS `.dSYM`),
  (c) the stripped binary still runs with the same output.
"""
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

PROGRAM = '#include <stdio.h>\nint main(void) { puts("strip-debug-ok"); return 0; }\n'


def run(*args: str) -> str:
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout


def debug_markers(binary: Path) -> list[str]:
    if sys.platform == "darwin":
        # macOS keeps DWARF in the object files; the binary holds a stab debug map to them.
        return [line for line in run("nm", "-ap", str(binary)).splitlines() if " OSO " in line]
    return [line for line in run("readelf", "-SW", str(binary)).splitlines() if ".debug_" in line]


def main() -> int:
    if sys.platform == "darwin":
        platform, tools = "macos-arm64", ("cc", "dsymutil", "dwarfdump", "strip", "nm", "codesign")
    elif sys.platform.startswith("linux"):
        platform, tools = "linux-x86_64", ("cc", "objcopy", "readelf")
    else:
        print(f"SKIP: unsupported host {sys.platform}")
        return 0
    missing = [tool for tool in tools if shutil.which(tool) is None]
    if missing:
        print(f"SKIP: missing tools {', '.join(missing)}")
        return 0

    from split_debug_symbols import split_debug_symbols

    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        source = tmp_path / "hello.c"
        source.write_text(PROGRAM)
        obj = tmp_path / "hello.o"
        binary = tmp_path / "nvim"
        run("cc", "-g", "-O0", "-c", str(source), "-o", str(obj))
        run("cc", "-g", str(obj), "-o", str(binary))
        expected = run(str(binary))
        assert debug_markers(binary), "fixture binary has no debug info to strip"

        archive = tmp_path / "artifacts" / "rust-neovim-debug.tar.gz"
        split_debug_symbols(platform, binary, archive)

        # (a) no debug info left in the shipped binary
        assert not debug_markers(binary), f"debug info left in stripped binary: {debug_markers(binary)}"
        # (b) a separate debug archive holds the split symbols
        assert archive.is_file(), f"missing debug archive {archive}"
        with tarfile.open(archive) as tar:
            names = tar.getnames()
            tar.extractall(tmp_path / "debug", filter="data")
        if platform.startswith("linux"):
            assert names == ["nvim.debug"], names
            debug_file = tmp_path / "debug/nvim.debug"
            assert ".debug_info" in run("readelf", "-SW", str(debug_file)), "nvim.debug lacks .debug_info"
            assert ".gnu_debuglink" in run("readelf", "-SW", str(binary)), "binary lacks .gnu_debuglink"
        else:
            assert names and names[0] == "nvim.dSYM", names
            dwarf = tmp_path / "debug/nvim.dSYM/Contents/Resources/DWARF/nvim"
            assert dwarf.is_file(), f"missing DWARF in dSYM: {names}"
            assert run("dwarfdump", "--uuid", str(dwarf)).split()[1] == run("dwarfdump", "--uuid", str(binary)).split()[1], (
                "dSYM UUID does not match the stripped binary"
            )
            subprocess.run(["codesign", "--verify", str(binary)], check=True)
        # (c) the stripped binary still runs the same way
        assert run(str(binary)) == expected, "stripped binary output changed"

    print(f"portable_strip_debug_symbols: ok ({platform})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
