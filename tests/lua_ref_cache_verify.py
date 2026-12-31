#!/usr/bin/env python3
"""Verify cached Lua registry refs for TS metatables, debug.traceback, and vim._on_key."""
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
NVIM_BIN = ROOT / "build/reovim/bin/nvim"
RUNTIME_DIR = ROOT / "runtime"

LUA_CHECK = r"""
-- 1. Tree-sitter metatables: push & check paths for parser, tree, node, query, cursor, match.
local parser = vim.treesitter.get_string_parser('local x = 1\nlocal y = x + 2\n', 'lua')
local trees = parser:parse()
assert(#trees == 1)
local root = trees[1]:root()
assert(root:type() == 'chunk', root:type())
local query = vim.treesitter.query.parse('lua', '(identifier) @id')
local ids = {}
for id, node, _meta in query:iter_captures(root, 'local x = 1\nlocal y = x + 2\n') do
  assert(query.captures[id] == 'id')
  ids[#ids + 1] = node:type()
end
assert(#ids == 3, 'expected 3 identifiers, got ' .. tostring(#ids))

-- Verify error message parity when passing wrong type, foreign full userdata, or vim.NIL.
local ok_node, err_node = pcall(function() return root.type('not_a_node') end)
assert(not ok_node and tostring(err_node):find('treesitter_node expected', 1, true), tostring(err_node))
local ok_foreign, err_foreign = pcall(function() return root.type(trees[1]) end)
assert(not ok_foreign and tostring(err_foreign):find('treesitter_node expected', 1, true), tostring(err_foreign))
local ok_nil_ud, err_nil_ud = pcall(function() return root.type(vim.NIL) end)
assert(not ok_nil_ud and tostring(err_nil_ud):find('treesitter_node expected', 1, true), tostring(err_nil_ud))
local ok_tree, err_tree = pcall(function() return trees[1].root('not_a_tree') end)
assert(not ok_tree and tostring(err_tree):find('treesitter_tree expected', 1, true), tostring(err_tree))

-- 2. debug.traceback override still works (not stale-cached).
local orig_tb = debug.traceback
local saw_custom_tb = false
debug.traceback = function(msg, level)
  saw_custom_tb = true
  return orig_tb(msg, level)
end
vim.api.nvim_create_autocmd('User', {
  pattern = 'RefCacheTestErr',
  callback = function()
    error('ref_cache_boom')
  end,
})
vim.api.nvim_exec_autocmds('User', { pattern = 'RefCacheTestErr' })
debug.traceback = orig_tb
assert(saw_custom_tb, 'expected overridden debug.traceback to be invoked')

-- 3. vim.on_key callback invoked via cached vim table + interned key ref, and respects reassignment.
local keys = {}
local ns = vim.on_key(function(k)
  keys[#keys + 1] = k
end)
vim.api.nvim_feedkeys('abc', 'tx', false)
assert(#keys >= 3, 'expected >= 3 on_key events, got ' .. tostring(#keys))

local orig_on_key = vim._on_key
local wrapped_calls = 0
vim._on_key = function(buf, typed)
  wrapped_calls = wrapped_calls + 1
  return orig_on_key(buf, typed)
end
vim.api.nvim_feedkeys('xy', 'tx', false)
vim._on_key = orig_on_key
vim.on_key(nil, ns)
assert(wrapped_calls >= 2, 'expected reassigned vim._on_key to be invoked, got ' .. tostring(wrapped_calls))

print('lua_ref_cache_ok')
"""


def main() -> None:
    if not NVIM_BIN.is_file() or not RUNTIME_DIR.is_dir():
        print("lua_ref_cache_verify: skipped (no build/reovim/bin/nvim)")
        return

    proc = subprocess.run(
        [str(NVIM_BIN), "--clean", "--headless", "-c", f"lua {LUA_CHECK}", "-c", "qa!"],
        env=editor_env(NVIM_BIN, VIMRUNTIME=str(RUNTIME_DIR)),
        capture_output=True,
        text=True,
        timeout=20,
    )
    combined = proc.stdout + proc.stderr
    if (
        proc.returncode != 0
        or "lua_ref_cache_ok" not in combined
        or "ref_cache_boom" not in proc.stderr
        or "stack traceback:" not in proc.stderr
    ):
        sys.stderr.write(f"rc={proc.returncode}\nstdout={proc.stdout}\nstderr={proc.stderr}\n")
        raise SystemExit("lua_ref_cache_verify failed")
    print("lua_ref_cache_verify: ok")


if __name__ == "__main__":
    main()
