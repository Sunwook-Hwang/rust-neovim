#!/usr/bin/env python3
"""A warm taglist lookup must see an atomic replacement with the same size and mtime."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
PROBE = r"""
local u, f = vim.uv, vim.fn
vim.o.tags = './tags'
local function write(path, name)
  assert(f.writefile({'item\t' .. name .. '\t1'}, path) == 0)
  assert(u.fs_utime(path, 1730000000, 1730000000))
end
local function targets()
  return vim.tbl_map(function(t) return t.filename end, f.taglist('^item$'))
end
write('tags', 'one.txt')
local first = targets()
write('tags.new', 'two.txt')
local old, replacement = assert(u.fs_stat('tags')), assert(u.fs_stat('tags.new'))
assert(old.size == replacement.size and vim.deep_equal(old.mtime, replacement.mtime))
assert(u.fs_rename('tags.new', 'tags'))
io.write(vim.json.encode({first, targets(), targets()}) .. '\n')
"""


def run(binary: Path, cwd: Path, runtime: Path | None) -> list:
    script = cwd / "probe.lua"
    script.write_text(PROBE, encoding="utf-8")
    for name in ("probe.txt", "one.txt", "two.txt"):
        (cwd / name).write_text("fixture\n", encoding="utf-8")
    env = editor_env(str(binary.resolve()))
    if runtime:
        env["VIMRUNTIME"] = str(runtime)
    result = subprocess.run(
        [str(binary.resolve()), "--headless", "--clean", "-i", "NONE", "-n", "-l", str(script), "probe.txt"],
        cwd=cwd, env=env, capture_output=True, text=True, timeout=30,
    )
    assert result.returncode == 0, f"{binary}: {result.stdout}\n{result.stderr}"
    return json.loads(result.stdout)


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim")
    expected = [["one.txt"], ["two.txt"], ["two.txt"]]
    with TemporaryDirectory(prefix="tagfile-replacement-") as tmp:
        cwd = Path(tmp)
        if ORACLE.is_file():
            assert run(ORACLE, cwd, None) == expected
        got = run(binary, cwd, ROOT / "runtime")
        assert got == expected, f"taglist returned {got!r}, expected {expected!r}"
    print("tagfile_replacement_parity: taglist sees replaced file")


if __name__ == "__main__":
    main()
