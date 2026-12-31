#!/usr/bin/env python3
"""Fail loudly when a configured build links a third-party dependency outside the pinned prefix.

`make build` must link the versions Neovim 0.12.6 pins (`make deps`, #122/#124). An inherited
CMAKE_PREFIX_PATH/DEPS_PREFIX or an old CMakeCache.txt could still point at Homebrew's copies.
Usage: check_pinned_deps.py BUILD_DIR PINNED_PREFIX
"""
import sys
from pathlib import Path

KEYS = ("DEPS_PREFIX", "LUA_PRG", "LUAJIT_LIBRARY", "LUAJIT_INCLUDE_DIR", "LIBUV_LIBRARY",
        "LIBUV_INCLUDE_DIR", "TREESITTER_LIBRARY", "TREESITTER_INCLUDE_DIR")


def main() -> int:
    build, prefix = Path(sys.argv[1]), Path(sys.argv[2]).resolve()
    cache = {}
    for line in (build / "CMakeCache.txt").read_text().splitlines():
        name, sep, value = line.partition("=")
        if sep and ":" in name:
            cache[name.split(":", 1)[0]] = value
    bad = [f"{k}={cache.get(k, '<unset>')}" for k in KEYS
           if not cache.get(k) or not Path(cache[k]).resolve().is_relative_to(prefix)]
    if bad:
        print(f"check_pinned_deps: {build} does not use the Neovim 0.12.6 pins in {prefix}:", file=sys.stderr)
        for item in bad:
            print(f"  {item}", file=sys.stderr)
        return 1
    print(f"check_pinned_deps: {build} links the pinned third-party deps ({prefix})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
