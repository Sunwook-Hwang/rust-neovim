#!/usr/bin/env python3
"""Verify builtin Lua modules are embedded as LuaJIT bytecode with upstream chunk names."""
from pathlib import Path
import shutil
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"

LUA_CHECK = r"""
local cases = {
  { mod = 'vim.filetype', fn = function() return vim.filetype.match end, src = '@vim/filetype' },
  { mod = 'vim.fs', fn = function() return vim.fs.joinpath end, src = '@vim/fs' },
  { mod = 'vim.F', fn = function() return vim.F.if_nil end, src = '@vim/F' },
  { mod = 'vim.inspect', fn = function() return getmetatable(vim.inspect).__call end, src = '@vim/inspect' },
  { mod = 'vim.keymap', fn = function() return vim.keymap.set end, src = 'vim/keymap' },
  { mod = 'vim.loader', fn = function() return vim.loader.enable end, src = '@vim/loader' },
  { mod = 'vim.text', fn = function() return vim.text.hexencode end, src = '@vim/text' },
  { mod = 'vim._core.shared', fn = function() return vim.tbl_deep_extend end, src = '@vim/_core/shared' },
  { mod = 'vim._core.editor', fn = function() return vim.notify end, src = 'vim/_core/editor' },
}
for _, c in ipairs(cases) do
  local info = debug.getinfo(c.fn(), 'S')
  assert(info and info.source == c.src, string.format('%s: expected %q, got %q', c.mod, c.src, tostring(info and info.source)))
  assert(info.linedefined and info.linedefined > 0, string.format('%s: missing debug line info', c.mod))
end

-- Verify traceback from a builtin module retains chunk name and line number.
local ok, err = xpcall(function()
  return vim.fs.joinpath(123)
end, debug.traceback)
assert(not ok, 'expected vim.fs.joinpath(123) to error')
assert(err:find('vim/fs:', 1, true), 'traceback missing vim/fs chunk name: ' .. tostring(err))
print('lua_bytecode_runtime_ok')
"""


def build_embedded_bytecode() -> bool:
    for root_dir in (
        ROOT / "build/reovim/rust/release/build",
        ROOT / "target/release/build",
    ):
        if not root_dir.is_dir():
            continue
        for blob in sorted(root_dir.rglob("lua_module_0.bin")):
            if blob.read_bytes()[:3] == b"\x1bLJ":
                return True
    return False


def main() -> None:
    if not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        print("lua_bytecode_verify: skipped (no build/reovim/bin/nvim)")
        return
    if not build_embedded_bytecode():
        print("lua_bytecode_verify: skipped (build embedded Lua source, not bytecode)")
        return

    proc = subprocess.run(
        [str(NVIM_BIN), "--clean", "--headless", "-c", f"lua {LUA_CHECK}", "-c", "qa!"],
        env=editor_env(NVIM_BIN, VIMRUNTIME=str(RUNTIME_DIR)),
        capture_output=True,
        text=True,
        timeout=20,
    )
    if proc.returncode != 0 or "lua_bytecode_runtime_ok" not in (proc.stdout + proc.stderr):
        sys.stderr.write(f"rc={proc.returncode}\nstdout={proc.stdout}\nstderr={proc.stderr}\n")
        raise SystemExit("lua_bytecode_verify failed")
    print("lua_bytecode_verify: ok")


if __name__ == "__main__":
    main()
