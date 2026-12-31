#!/usr/bin/env python3
"""The runtime of a package or an installed editor has every file it must have, and no other.

It must have the files of Neovim's runtime (third_party/neovim/UPSTREAM.toml) and the ones that a build adds:
the names for syntax/vim.vim, the help tags, LuaJIT's modules. It has the files of rvim itself as well: its help
and what is in lua/vim/rvim.

Usage: check_package_runtime.py <runtime directory>     (package-portable.py does it for each package)
"""
from fnmatch import fnmatch
from pathlib import Path
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
GENERATED = ("syntax/vim/generated.vim", "doc/tags", "pack/dist/opt/matchit/doc/tags", "pack/dist/opt/netrw/doc/tags",
             "lua/jit/bc.lua", "lua/jit/p.lua", "lua/jit/v.lua", "lua/jit/vmdef.lua", "lua/jit/zone.lua")
OWN = ("doc/rvim*.txt", "lua/vim/rvim/*.lua")
MAY_HAVE = ("lua/jit/*.lua",)  # LuaJIT has disassemblers for the systems it knows


def runtime_file_errors(runtime: Path) -> list[str]:
    source = ROOT / "runtime"
    own = {p.relative_to(source).as_posix() for pattern in OWN for p in source.glob(pattern)}
    must = {*own, *tomllib.loads((ROOT / "third_party/neovim/UPSTREAM.toml").read_text())["files"], *GENERATED}
    has = {p.relative_to(runtime).as_posix() for p in runtime.rglob("*") if p.is_file()}
    errors = [f"missing: {rel}" for rel in sorted(must - has)]
    errors += [f"empty: {rel}" for rel in GENERATED if rel in has and not (runtime / rel).stat().st_size]
    return errors + [f"not expected: {rel}" for rel in sorted(has - must) if not any(fnmatch(rel, p) for p in MAY_HAVE)]


if __name__ == "__main__":
    found = runtime_file_errors(Path(sys.argv[1]))
    print("\n".join(found) or "check_package_runtime: ok")
    sys.exit(bool(found))
