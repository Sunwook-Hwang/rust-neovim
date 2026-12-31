#!/usr/bin/env python3
"""Registration and removal leave vim.tbl_count to explicit vim.on_key() queries."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

PROBE = r"""
local api = vim.api
local original_count = vim.tbl_count
local calls, keys = 0, 0
vim.tbl_count = function(t)
  calls = calls + 1
  return original_count(t)
end
local ns = api.nvim_create_namespace('on-key-registration-parity')
local registered = vim.on_key(function(key)
  if key == 'j' then
    keys = keys + 1
  end
end, ns)
local after_register = calls
api.nvim_feedkeys('j', 'xt', false)
local removed = vim.on_key(nil, ns)
local after_remove = calls
api.nvim_feedkeys('j', 'xt', false)
local remaining = vim.on_key()
local after_query = calls

vim.tbl_count = function() error('unexpected count') end
local added_ok = pcall(vim.on_key, function() end, ns)
local removed_ok = pcall(vim.on_key, nil, ns)
local invalid_ok, invalid_err = pcall(vim.on_key, false, ns)
vim.tbl_count = original_count

-- vim._on_key is looked up at each key: one of a plugin is called, also when the runtime's has no callback.
local seen = {}
local function press(name)
  seen[#seen + 1] = name
  api.nvim_feedkeys('j', 'xt', false)
end
local stock = vim._on_key
press('stock')
vim._on_key = function(...)
  seen[#seen + 1] = 'plugin'
  return stock(...)
end
press('plugin set')
vim.on_key(function() seen[#seen + 1] = 'callback' end, ns)
press('both')
vim._on_key = stock
press('stock again')
vim.on_key(nil, ns)
collectgarbage()
press('no callback')
vim.on_key(function() seen[#seen + 1] = 'late' return '' end, ns)
press('last')
vim.on_key(nil, ns)
io.stdout:write(vim.json.encode({
  registered == ns, removed == ns, after_register, after_remove, keys,
  remaining, after_query, added_ok, removed_ok,
  not invalid_ok and invalid_err:find('fn: expected callable', 1, true) ~= nil, table.concat(seen, ','),
}))
"""

EXPECTED = [True, True, 0, 0, 1, 0, 1, True, True, True,
            "stock,plugin set,plugin,both,plugin,callback,stock again,callback,no callback,last,late"]


def check(binary: str, *, oracle: bool = False) -> None:
    env = editor_env(binary)
    if oracle:
        env.pop("VIMRUNTIME", None)
    with tempfile.TemporaryDirectory(prefix="on-key-registration-") as tmp:
        probe = Path(tmp, "probe.lua")
        probe.write_text(PROBE)
        run = subprocess.run(
            [binary, "--headless", "--clean", "-i", "NONE", "-n", "-l", str(probe)],
            env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
        )
    if run.returncode:
        raise SystemExit(f"{binary} exited {run.returncode}: {run.stderr}")
    got = json.loads(run.stdout)
    if got != EXPECTED:
        raise SystemExit(f"{binary}: expected {EXPECTED}, got {got}")
    print(f"[OK] {binary}: vim.on_key registration, removal, and explicit count")


if __name__ == "__main__":
    check(os.path.abspath(sys.argv[1]))
    if len(sys.argv) > 2:
        check(os.path.abspath(sys.argv[2]), oracle=True)
