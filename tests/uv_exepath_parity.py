#!/usr/bin/env python3
"""Check uv.exepath's exact returned bytes and one-result Lua calling convention."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
LUA = r"""
local uv = vim.uv
local expected = assert(uv.fs_realpath(arg[1]))
assert(select('#', uv.exepath()) == 1)
assert(uv.exepath() == expected)
assert(select('#', uv.exepath(nil, {}, 'ignored')) == 1)
assert(uv.exepath(nil, {}, 'ignored') == expected)
assert(uv.chdir(arg[2]))
for _ = 1, 64 do
  local path = uv.exepath()
  assert(#path == #expected and path == expected)
  assert(not path:find('\0', 1, true))
end
io.stdout:write(vim.json.encode({ absolute = expected:sub(1, 1) == '/', exact = true }))
"""


def check(binary, tmp, runtime=None):
    link = tmp / ("linked-" + binary.name)
    link.symlink_to(binary)
    case = tmp / "probe.lua"
    case.write_text(LUA, encoding="utf-8")
    other = tmp / "cwd"
    other.mkdir()
    env = editor_env(binary)
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    results = []
    for invocation in (binary, link):
        out = subprocess.run(
            [str(invocation), "--clean", "--headless", "-i", "NONE", "-l",
             str(case), str(binary), str(other)],
            cwd=tmp, env=env, stdin=subprocess.DEVNULL, capture_output=True,
            text=True, timeout=15,
        )
        assert out.returncode == 0, (invocation, out.stderr)
        results.append(json.loads(out.stdout))
    return results


def main():
    binary = Path(sys.argv[1]).resolve()
    explicit = os.environ.get("NVIM_0126")
    oracle = Path(explicit or Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")
    expected = [{"absolute": True, "exact": True}] * 2
    with tempfile.TemporaryDirectory(prefix="uv-exepath-") as directory:
        root = Path(directory)
        for name in ("oracle", "rvim"):
            (root / name).mkdir()
        if explicit or oracle.is_file():
            version = subprocess.check_output([str(oracle), "--version"], text=True).splitlines()[0]
            assert version == "NVIM v0.12.6", (oracle, version)
            assert check(oracle.resolve(), root / "oracle") == expected
        assert check(binary, root / "rvim", ROOT / "runtime") == expected
    print("PASS uv.exepath path bytes, return arity, symlink and cwd independence")


if __name__ == "__main__":
    main()
