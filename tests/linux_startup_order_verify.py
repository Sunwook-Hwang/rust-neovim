#!/usr/bin/env python3
# mode: no-binary (pure startup-order logic + build-portable.sh wiring with mock tools)
"""Check scripts/linux_startup_order.py ordering and its build-portable.sh call."""
from __future__ import annotations

import importlib.util
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("order", ROOT / "scripts/linux_startup_order.py")
order = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(order)

BIN = "/pkg/usr/bin/nvim"
MAPS = f"""\
00400000-00401000 r--p 00000000 00:2a 7 {BIN}
00401000-00405000 r-xp 00001000 00:2a 7 {BIN}
00405000-00406000 rw-p 00005000 00:2a 7 {BIN}
7f0000000000-7f0000002000 r-xp 00000000 00:2a 9 /usr/lib64/libc.so.6
7f0000003000-7f0000004000 r-xp 00000000 00:2a 7 {BIN}.old
"""
NM = """\
0000000000401000 0000000000000010 T first_fn
0000000000401010 0000000000000020 t second_fn
0000000000402000 0000000000001800 T spans_into_page_3
0000000000403800 0000000000000040 W weak_fn
0000000000403900 0000000000000000 T zero_size
0000000000404000 0000000000000100 T never_touched
0000000000404100 0000000000000008 D data_symbol
0000000000402000 0000000000000010 t first_fn
"""


def check_page_set() -> None:
    assert order.text_ranges(MAPS, BIN) == [(0x401000, 0x405000)]
    present, absent = struct.pack("<Q", 1 << 63 | 123), struct.pack("<Q", 0)
    pages = order.present_pages(0x401000, present + absent + present + absent)
    assert pages == {0x401000, 0x403000}, pages


def check_order() -> None:
    symbols = order.text_symbols(NM)
    assert [s[2] for s in symbols] == [
        "first_fn", "second_fn", "first_fn", "spans_into_page_3", "weak_fn", "never_touched",
    ], symbols
    client = {0x403000}
    server = {0x401000, 0x403000}
    # Client pages first, then server-only pages, address order in each; a page
    # reached by a symbol's tail counts; each name once; unsized, data and
    # untouched symbols drop.
    assert order.startup_order(symbols, client, server) == [
        "spans_into_page_3", "weak_fn", "first_fn", "second_fn",
    ]


def check_link_command() -> None:
    ninja = ": && /usr/bin/c++ -O2 a.o -o bin/nvim -Wl,--gc-sections lib.a && :"
    linked = order.lld_link_command(ninja, "/w/out nvim", "-fuse-ld=lld")
    assert linked == ": && /usr/bin/c++ -O2 a.o -o '/w/out nvim' -fuse-ld=lld -Wl,--gc-sections lib.a && :"
    for broken in (": && c++ a.o -o bin/nvim.tmp", "c++ -o bin/nvim x -o bin/nvim y"):
        try:
            order.lld_link_command(broken, "/out", "")
        except order.Skip:
            continue
        raise AssertionError(f"accepted {broken!r}")


TOOL = """#!/bin/sh
echo "$(basename "$0") $*" >> calls.log
case "$(basename "$0"):$1:$2" in
  uname:-m:) echo "$TEST_ARCH" ;;
  getconf:GNU_LIBC_VERSION:) echo "glibc 2.28" ;;
  rustc:--print:sysroot) echo /mock/rustup ;;
  python3:scripts/package-portable.py:*) exit 77 ;;
esac
exit 0
"""


def build_calls(platform: str) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="startup-order-wiring-") as directory:
        root = Path(directory).resolve()
        (root / "tool").write_text(TOOL, encoding="utf-8")
        (root / "tool").chmod(0o755)
        for name in ("uname", "getconf", "rustc", "cmake", "cargo", "install", "python3"):
            (root / name).symlink_to(root / "tool")
        linux = platform == "linux-x86_64"
        env = {"PATH": f"{root}:/usr/bin:/bin", "RELEASE_TAG": "v0.0.0-test",
               "REOVIM_USE_PGO": "0", "TEST_ARCH": "x86_64" if linux else "arm64"}
        result = subprocess.run(["/bin/sh", ROOT / "scripts/build-portable.sh", platform],
                                cwd=root, env=env, capture_output=True, text=True, timeout=10)
        assert result.returncode == 77, result.stderr
        return (root / "calls.log").read_text().replace(str(root), "ROOT").splitlines()


def check_build_wiring() -> None:
    calls = build_calls("linux-x86_64")
    install = calls.index(
        "install -m 755 ROOT/build/reovim/bin/nvim ROOT/build/rust-neovim-linux-x86_64/usr/bin/nvim"
    )
    ordering = ("python3 scripts/linux_startup_order.py --build-dir ROOT/build/reovim "
                "--binary ROOT/build/rust-neovim-linux-x86_64/usr/bin/nvim --runtime ROOT/runtime")
    assert calls[install + 1] == ordering, calls[install:]
    assert calls[install + 2].startswith("python3 scripts/package-portable.py"), calls[install:]
    assert not any("linux_startup_order" in c for c in build_calls("macos-arm64"))


if __name__ == "__main__":
    check_page_set()
    check_order()
    check_link_command()
    check_build_wiring()
    print("linux_startup_order_verify: ok")
