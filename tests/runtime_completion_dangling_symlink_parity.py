#!/usr/bin/env python3
"""#110: runtime-directory completion keeps nvim 0.12.6's file-existence rule.

The empty-prefix read_dir fast path (#1039) listed dangling symlinks; nvim's glob only keeps names
that exist (following symlinks), while directories, links to existing targets and unreadable files
are kept. Covered for 'runtimepath' and pack dirs, colorscheme/compiler/filetype completion, with
and without a prefix. Usage: runtime_completion_dangling_symlink_parity.py RVIM [NVIM_ORACLE]
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

CASE = r"""
local root = vim.uv.cwd()
vim.o.runtimepath = root
vim.o.packpath = root
local out = {}
for _, c in ipairs({ { '', 'color' }, { 'L', 'color' }, { 'B', 'color' }, { 'P', 'color' },
                     { '', 'compiler' }, { 'B', 'compiler' }, { 'Ft', 'filetype' } }) do
  out[#out + 1] = { c[1] .. '|' .. c[2], vim.fn.getcompletion(c[1], c[2]) }
end
io.stdout:write(vim.json.encode(out))
"""

EXPECTED = json.loads(r"""[["|color", ["DirCol", "Good", "LinkDir", "LinkGood", "LuaCol", "NoRead", "PGood", "POpt"]], ["L|color", ["LinkDir", "LinkGood", "LuaCol"]], ["B|color", []], ["P|color", ["PGood", "POpt"]], ["|compiler", ["Comp"]], ["B|compiler", []], ["Ft|filetype", ["FtGood"]]]""")


def fixture(root: Path) -> Path:
    colors = root / "colors"
    (colors / "DirCol.vim").mkdir(parents=True)
    (colors / "sub").mkdir()
    (colors / "Good.vim").write_text('" x\n')
    (colors / "LuaCol.lua").write_text("-- x\n")
    (colors / "Broken.vim").symlink_to("missing.vim")
    (colors / "BrokenLua.lua").symlink_to("missing.lua")
    (colors / "LinkGood.vim").symlink_to("Good.vim")
    (colors / "LinkDir.vim").symlink_to("sub")
    (colors / "Loop.vim").symlink_to("Loop.vim")
    (colors / ".Hidden.vim").write_text('" x\n')
    noread = colors / "NoRead.vim"
    noread.write_text('" x\n')
    noread.chmod(0)
    pack = root / "pack/p/start/q/colors"
    pack.mkdir(parents=True)
    (pack / "PGood.lua").write_text("-- x\n")
    (pack / "PBroken.lua").symlink_to("nope.lua")
    opt = root / "pack/p/opt/o/colors"
    opt.mkdir(parents=True)
    (opt / "POpt.vim").write_text('" x\n')
    (opt / "POptBroken.vim").symlink_to("nope.vim")
    compiler = root / "compiler"
    compiler.mkdir()
    (compiler / "Comp.vim").write_text('" x\n')
    (compiler / "BrokenComp.vim").symlink_to("nope.vim")
    syntax = root / "syntax"
    syntax.mkdir()
    (syntax / "FtGood.vim").write_text('" x\n')
    (syntax / "FtBroken.vim").symlink_to("nope.vim")
    return noread


def run(binary: str):
    with tempfile.TemporaryDirectory(prefix="rtcomp-") as tmp:
        root = Path(os.path.realpath(tmp))
        noread = fixture(root)
        (root / "case.lua").write_text(CASE)
        try:
            r = subprocess.run([binary, "--clean", "--headless", "-i", "NONE", "-n", "-l", "case.lua"],
                               env=editor_env(binary), cwd=root, capture_output=True, text=True, timeout=30, stdin=subprocess.DEVNULL)
        finally:
            noread.chmod(0o600)
        try:
            return json.loads(r.stdout)
        except ValueError:
            return f"<no json rc={r.returncode} out={r.stdout[:300]!r} err={r.stderr[:300]!r}>"


def main() -> int:
    rvim = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim")
    got = run(rvim)
    ok = got == EXPECTED
    print(f"[{'OK' if ok else 'FAIL'}] rvim runtime completion: {got}")
    if len(sys.argv) > 2 and Path(sys.argv[2]).exists():
        want = run(sys.argv[2])
        same = want == EXPECTED
        print(f"[{'OK' if same else 'FAIL'}] nvim oracle matches the expectation" + ("" if same else f": {want}"))
        ok = ok and same
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
